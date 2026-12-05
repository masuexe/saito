import crypto from "node:crypto";
import fs from "node:fs";
import type http from "node:http";

/**
 * Player-name & public-metadata moderation for the standalone signaling server.
 *
 * Layered pipeline:
 *   1. Unicode normalization (NFKC, strip control/zero-width/BiDi/combining marks, leet folding).
 *   2. Custom blocklist (built-in + optional hot-reloaded file via MODERATION_BLOCKLIST_FILE).
 *   3. In-memory LRU cache (keyed by normalized form) + per-IP sliding-window rate limit.
 *   4. Optional Tencent Cloud TMS (TextModeration v2020-12-29) via native TC3-HMAC-SHA256 signing.
 *
 * Rejected input text is never logged in plaintext — only a short SHA-256 digest is recorded.
 */

export const DEFAULT_PLAYER_NAME = "Player";
const MAX_NAME_LEN = 16;
const MAX_ENTITY_NAME_LEN = 32;
const MAX_RULES_LEN = 64;
const CACHE_MAX_ENTRIES = 4096;
const CACHE_TTL_MS = 24 * 60 * 60 * 1000;
const RELOAD_CHECK_INTERVAL_MS = 5000;
const RATE_WINDOW_MS = 60 * 1000;
const TMS_TIMEOUT_MS = 4000;

const BUILTIN_CUSTOM_WORDS = ["weenie", "nettai", "bigfarts"];

/** Substrings avoided when randomly generating 6-char invite room codes. */
const AVOIDED_ROOM_CODE_SUBSTRINGS = [
	"8964",
	"6489",
	"4698",
	"FUCK",
	"CUNT",
	"COCK",
	"DICK",
	"PORN",
	"NAZI",
	"RAPE",
	"CNM",
	"TMD",
	"SB",
	"2B",
];

/** True if a randomly generated room code avoids sensitive number/letter combinations. */
export function isRoomCodeSafe(code: string): boolean {
	const upper = code.toUpperCase();
	for (const bad of AVOIDED_ROOM_CODE_SUBSTRINGS) {
		if (upper.includes(bad)) {
			return false;
		}
	}
	return true;
}

const INVISIBLE_RE = /[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g;
const COMBINING_RE = /\p{Mn}/gu;
const SEPARATOR_RE = /[\s\-_.,:;!?/\\|~`'"^*+=()[\]{}<>·•・。，、！？：；（）【】《》]+/g;

const LEET_MAP: Record<string, string> = {
	"0": "o",
	"1": "i",
	"3": "e",
	"4": "a",
	"5": "s",
	"7": "t",
	"@": "a",
	"$": "s",
};

export interface ModerationConfig {
	blocklistFile?: string;
	extraWords?: string[];
	rateLimitPerMinute: number;
	tmsSecretId?: string;
	tmsSecretKey?: string;
	tmsRegion: string;
	tmsBizType?: string;
	tmsDailyLimit: number;
	tmsFailClosed: boolean;
	requireCloud: boolean;
}

export type ModerationOutcome =
	| { status: "allowed"; name: string }
	| { status: "blocked"; reason: "blocked"; fallback: string }
	| { status: "rate-limited"; reason: "rate-limited" }
	| { status: "unavailable"; reason: "unavailable" };

interface CacheEntry {
	allowed: boolean;
	expiresAt: number;
}

interface CompiledRules {
	blockCompact: string[];
	allowCompact: Set<string>;
}

const CORS_HEADERS: Record<string, string> = {
	"Access-Control-Allow-Origin": "*",
	"Access-Control-Allow-Methods": "POST, OPTIONS",
	"Access-Control-Allow-Headers": "Content-Type",
};

function sendJson(res: http.ServerResponse, status: number, body: unknown): void {
	res.writeHead(status, {
		...CORS_HEADERS,
		"Content-Type": "application/json; charset=utf-8",
		"Cache-Control": "no-store",
	});
	res.end(JSON.stringify(body));
}

function readJsonBody(req: http.IncomingMessage, maxLen: number): Promise<unknown> {
	return new Promise((resolve, reject) => {
		const chunks: Buffer[] = [];
		let total = 0;
		let done = false;
		req.on("data", (chunk: Buffer) => {
			if (done) return;
			total += chunk.length;
			if (total > maxLen) {
				done = true;
				reject(new Error("payload too large"));
				return;
			}
			chunks.push(chunk);
		});
		req.on("end", () => {
			if (done) return;
			done = true;
			try {
				resolve(JSON.parse(Buffer.concat(chunks).toString("utf8")));
			} catch {
				reject(new Error("invalid json"));
			}
		});
		req.on("error", (err) => {
			if (done) return;
			done = true;
			reject(err);
		});
	});
}

function shortHash(text: string): string {
	return crypto.createHash("sha256").update(text, "utf8").digest("hex").slice(0, 10);
}

/** Strip control / zero-width / BiDi chars, trim, and clamp to `maxLen` Unicode scalar values. */
export function cleanDisplayText(raw: string, maxLen = MAX_NAME_LEN): string {
	const cleaned = raw.replace(INVISIBLE_RE, "").trim();
	const chars = Array.from(cleaned);
	return chars.slice(0, maxLen).join("").trim();
}

/** Normalize text into a compact ASCII/Unicode-folded string for custom blocklist matching. */
export function normalizeCompact(raw: string): string {
	const nfkc = raw
		.normalize("NFKC")
		.replace(INVISIBLE_RE, "")
		.replace(COMBINING_RE, "")
		.toLowerCase();
	const stripped = nfkc.replace(SEPARATOR_RE, "");
	let out = "";
	for (const ch of stripped) {
		out += LEET_MAP[ch] ?? ch;
	}
	return out;
}

function sha256Hex(data: string): string {
	return crypto.createHash("sha256").update(data, "utf8").digest("hex");
}

function hmacSha256(key: string | Buffer, data: string): Buffer {
	return crypto.createHmac("sha256", key).update(data, "utf8").digest();
}

async function callTencentTms(
	secretId: string,
	secretKey: string,
	region: string,
	bizType: string | undefined,
	text: string,
): Promise<{ verdict: "pass" | "block"; label: string }> {
	const host = "tms.tencentcloudapi.com";
	const service = "tms";
	const action = "TextModeration";
	const version = "2020-12-29";
	const timestamp = Math.floor(Date.now() / 1000);
	const date = new Date(timestamp * 1000).toISOString().slice(0, 10);

	const payloadObj: Record<string, string> = {
		Content: Buffer.from(text, "utf8").toString("base64"),
	};
	if (bizType) {
		payloadObj.BizType = bizType;
	}
	const payload = JSON.stringify(payloadObj);

	const canonicalHeaders = `content-type:application/json; charset=utf-8\nhost:${host}\nx-tc-action:${action.toLowerCase()}\n`;
	const signedHeaders = "content-type;host;x-tc-action";
	const canonicalRequest = [
		"POST",
		"/",
		"",
		canonicalHeaders,
		signedHeaders,
		sha256Hex(payload),
	].join("\n");

	const credentialScope = `${date}/${service}/tc3_request`;
	const stringToSign = [
		"TC3-HMAC-SHA256",
		String(timestamp),
		credentialScope,
		sha256Hex(canonicalRequest),
	].join("\n");

	const secretDate = hmacSha256(`TC3${secretKey}`, date);
	const secretService = hmacSha256(secretDate, service);
	const secretSigning = hmacSha256(secretService, "tc3_request");
	const signature = crypto.createHmac("sha256", secretSigning).update(stringToSign, "utf8").digest("hex");

	const authorization = `TC3-HMAC-SHA256 Credential=${secretId}/${credentialScope}, SignedHeaders=${signedHeaders}, Signature=${signature}`;

	const resp = await fetch(`https://${host}/`, {
		method: "POST",
		headers: {
			Authorization: authorization,
			"Content-Type": "application/json; charset=utf-8",
			Host: host,
			"X-TC-Action": action,
			"X-TC-Timestamp": String(timestamp),
			"X-TC-Version": version,
			"X-TC-Region": region,
		},
		body: payload,
		signal: AbortSignal.timeout(TMS_TIMEOUT_MS),
	});

	if (!resp.ok) {
		throw new Error(`TMS HTTP ${resp.status}`);
	}

	const json = (await resp.json()) as {
		Response?: {
			Suggestion?: string;
			Label?: string;
			Error?: { Code?: string; Message?: string };
		};
	};
	if (json.Response?.Error) {
		throw new Error(`TMS error ${json.Response.Error.Code}: ${json.Response.Error.Message}`);
	}
	const suggestion = json.Response?.Suggestion;
	const label = json.Response?.Label ?? "Unknown";
	if (suggestion === "Pass") {
		return { verdict: "pass", label };
	}
	if (suggestion === "Block" || suggestion === "Review") {
		return { verdict: "block", label };
	}
	throw new Error(`TMS unexpected suggestion: ${String(suggestion)}`);
}

export class NameModerator {
	private readonly config: ModerationConfig;
	private rules: CompiledRules = { blockCompact: [], allowCompact: new Set() };
	private lastReloadCheckAt = 0;
	private lastFileMtimeMs = -1;
	private readonly cache = new Map<string, CacheEntry>();
	private readonly rateBuckets = new Map<string, number[]>();
	private tmsDayKey = "";
	private tmsDailyCount = 0;

	constructor(config: ModerationConfig) {
		this.config = config;
		this.reloadRules(true);
	}

	static fromEnv(): NameModerator {
		const extraRaw = process.env.MODERATION_CUSTOM_WORDS ?? "";
		const extraWords = extraRaw
			.split(/[\s,]+/)
			.map((s) => s.trim())
			.filter(Boolean);
		return new NameModerator({
			blocklistFile: process.env.MODERATION_BLOCKLIST_FILE?.trim() || undefined,
			extraWords,
			rateLimitPerMinute: Math.max(1, Number(process.env.MODERATION_LIMIT_PER_MINUTE ?? "15")),
			tmsSecretId: process.env.TENCENT_SECRET_ID?.trim() || undefined,
			tmsSecretKey: process.env.TENCENT_SECRET_KEY?.trim() || undefined,
			tmsRegion: process.env.TENCENT_TMS_REGION?.trim() || "ap-guangzhou",
			tmsBizType: process.env.TENCENT_TMS_BIZ_TYPE?.trim() || undefined,
			tmsDailyLimit: Math.max(0, Number(process.env.TENCENT_TMS_DAILY_LIMIT ?? "2000")),
			tmsFailClosed: process.env.TENCENT_TMS_FAIL_CLOSED !== "false",
			requireCloud: process.env.MODERATION_REQUIRE_CLOUD === "true",
		});
	}

	hasCloudProvider(): boolean {
		return Boolean(this.config.tmsSecretId && this.config.tmsSecretKey);
	}

	private reloadRules(force: boolean): void {
		const now = Date.now();
		if (!force && now - this.lastReloadCheckAt < RELOAD_CHECK_INTERVAL_MS) {
			return;
		}
		this.lastReloadCheckAt = now;

		const blockSet = new Set<string>();
		const allowSet = new Set<string>();

		for (const w of BUILTIN_CUSTOM_WORDS) {
			const c = normalizeCompact(w);
			if (c) blockSet.add(c);
		}
		for (const w of this.config.extraWords ?? []) {
			const c = normalizeCompact(w);
			if (c) blockSet.add(c);
		}

		const filePath = this.config.blocklistFile;
		if (filePath) {
			try {
				const stat = fs.statSync(filePath);
				if (!force && stat.mtimeMs === this.lastFileMtimeMs) {
					return;
				}
				const content = fs.readFileSync(filePath, "utf8");
				for (const rawLine of content.split(/\r?\n/)) {
					const line = rawLine.trim();
					if (!line || line.startsWith("#")) continue;
					if (line.toLowerCase().startsWith("allow:")) {
						const c = normalizeCompact(line.slice(6));
						if (c) allowSet.add(c);
					} else {
						const c = normalizeCompact(line);
						if (c) blockSet.add(c);
					}
				}
				this.lastFileMtimeMs = stat.mtimeMs;
				this.cache.clear();
				console.log(`[moderation] loaded blocklist file (${blockSet.size} blocked, ${allowSet.size} allowed)`);
			} catch (err) {
				if (force) {
					console.error(`[moderation] failed to load blocklist file ${filePath}:`, err);
				}
			}
		} else if (!force) {
			return;
		}

		this.rules = {
			blockCompact: Array.from(blockSet),
			allowCompact: allowSet,
		};
	}

	/** Synchronous check against the custom blocklist (used for immediate pre-filtering). */
	isLocallyBlocked(raw: string): boolean {
		this.reloadRules(false);
		const compact = normalizeCompact(raw);
		if (!compact || compact === "player") return false;
		if (this.rules.allowCompact.has(compact)) return false;
		for (const word of this.rules.blockCompact) {
			if (compact.includes(word)) {
				return true;
			}
		}
		return false;
	}

	/** Immediate synchronous sanitization for metadata before async cloud verification finishes. */
	sanitizeSync(raw: string, maxLen = MAX_NAME_LEN, fallback = DEFAULT_PLAYER_NAME): string {
		const cleaned = cleanDisplayText(raw, maxLen);
		if (!cleaned) return "";
		if (this.isLocallyBlocked(cleaned)) return fallback;
		const cached = this.getCached(normalizeCompact(cleaned));
		if (cached && !cached.allowed) return fallback;
		return cleaned;
	}

	private getCached(key: string): CacheEntry | undefined {
		const entry = this.cache.get(key);
		if (!entry) return undefined;
		if (Date.now() > entry.expiresAt) {
			this.cache.delete(key);
			return undefined;
		}
		// Refresh LRU position.
		this.cache.delete(key);
		this.cache.set(key, entry);
		return entry;
	}

	private setCached(key: string, allowed: boolean): void {
		if (this.cache.size >= CACHE_MAX_ENTRIES) {
			const oldest = this.cache.keys().next().value;
			if (oldest !== undefined) this.cache.delete(oldest);
		}
		this.cache.set(key, { allowed, expiresAt: Date.now() + CACHE_TTL_MS });
	}

	private allowRate(ip: string): boolean {
		const now = Date.now();
		const cutoff = now - RATE_WINDOW_MS;
		const recent = (this.rateBuckets.get(ip) ?? []).filter((t) => t > cutoff);
		if (recent.length >= this.config.rateLimitPerMinute) {
			this.rateBuckets.set(ip, recent);
			return false;
		}
		recent.push(now);
		this.rateBuckets.set(ip, recent);
		if (this.rateBuckets.size > 4096) {
			for (const [k, v] of this.rateBuckets) {
				if (v.length === 0 || v[v.length - 1] <= cutoff) {
					this.rateBuckets.delete(k);
				}
			}
		}
		return true;
	}

	private consumeDailyTmsQuota(): boolean {
		if (this.config.tmsDailyLimit <= 0) return true;
		const today = new Date().toISOString().slice(0, 10);
		if (this.tmsDayKey !== today) {
			this.tmsDayKey = today;
			this.tmsDailyCount = 0;
		}
		if (this.tmsDailyCount >= this.config.tmsDailyLimit) {
			return false;
		}
		this.tmsDailyCount += 1;
		return true;
	}

	/** Full moderation check (custom blocklist + LRU cache + optional Tencent TMS). */
	async checkText(
		raw: string,
		ip: string,
		options?: { maxLen?: number; bypassRateLimit?: boolean; allowEmpty?: boolean; kind?: string },
	): Promise<ModerationOutcome> {
		const maxLen = options?.maxLen ?? MAX_NAME_LEN;
		const kind = options?.kind ?? "name";
		const cleaned = cleanDisplayText(raw, maxLen);

		if (!cleaned) {
			return options?.allowEmpty
				? { status: "allowed", name: "" }
				: { status: "allowed", name: DEFAULT_PLAYER_NAME };
		}

		const compact = normalizeCompact(cleaned);
		if (!compact || compact === "player") {
			return { status: "allowed", name: cleaned };
		}

		// 1. Custom blocklist & allowlist (0 cost, 0 latency).
		this.reloadRules(false);
		if (this.rules.allowCompact.has(compact)) {
			return { status: "allowed", name: cleaned };
		}
		for (const word of this.rules.blockCompact) {
			if (compact.includes(word)) {
				console.log(`[moderation] blocked ip=${ip} kind=${kind} source=custom label=Custom hash=${shortHash(compact)}`);
				return { status: "blocked", reason: "blocked", fallback: DEFAULT_PLAYER_NAME };
			}
		}

		// 2. LRU cache lookup (0 cost).
		const cached = this.getCached(compact);
		if (cached) {
			if (!cached.allowed) {
				console.log(`[moderation] blocked ip=${ip} kind=${kind} source=cache hash=${shortHash(compact)}`);
			}
			return cached.allowed
				? { status: "allowed", name: cleaned }
				: { status: "blocked", reason: "blocked", fallback: DEFAULT_PLAYER_NAME };
		}

		// 3. Per-IP rate limit before hitting external cloud API.
		if (!options?.bypassRateLimit && !this.allowRate(ip)) {
			return { status: "rate-limited", reason: "rate-limited" };
		}

		// 4. Tencent Cloud TMS (if configured).
		if (this.config.tmsSecretId && this.config.tmsSecretKey) {
			if (!this.consumeDailyTmsQuota()) {
				console.error("[moderation] Tencent TMS daily quota reached");
				return this.config.tmsFailClosed
					? { status: "unavailable", reason: "unavailable" }
					: { status: "allowed", name: cleaned };
			}
			try {
				const { verdict, label } = await callTencentTms(
					this.config.tmsSecretId,
					this.config.tmsSecretKey,
					this.config.tmsRegion,
					this.config.tmsBizType,
					cleaned,
				);
				const allowed = verdict === "pass";
				this.setCached(compact, allowed);
				if (!allowed) {
					console.log(`[moderation] blocked ip=${ip} kind=${kind} source=tms label=${label} hash=${shortHash(compact)}`);
					return { status: "blocked", reason: "blocked", fallback: DEFAULT_PLAYER_NAME };
				}
				return { status: "allowed", name: cleaned };
			} catch (err) {
				console.error(`[moderation] Tencent TMS error ip=${ip} kind=${kind} hash=${shortHash(compact)}:`, err);
				return this.config.tmsFailClosed
					? { status: "unavailable", reason: "unavailable" }
					: { status: "allowed", name: cleaned };
			}
		}

		if (this.config.requireCloud) {
			return { status: "unavailable", reason: "unavailable" };
		}

		this.setCached(compact, true);
		return { status: "allowed", name: cleaned };
	}

	/** Moderate a display name for public rooms/replays, returning `fallback` on block. */
	async moderatePublicName(raw: string, ip: string, fallback = DEFAULT_PLAYER_NAME): Promise<string> {
		const cleaned = cleanDisplayText(raw, MAX_NAME_LEN);
		if (!cleaned) return "";
		const outcome = await this.checkText(cleaned, ip, { maxLen: MAX_NAME_LEN, bypassRateLimit: true, allowEmpty: true });
		if (outcome.status === "allowed") return outcome.name;
		if (outcome.status === "blocked") return fallback;
		// If cloud is temporarily unavailable for background public list sanitization, still keep custom-filtered text.
		return this.isLocallyBlocked(cleaned) ? fallback : cleaned;
	}

	/** Moderate a public ruleset label (`RoomMeta.rules`), returning `"Custom"` on block. */
	async moderatePublicRules(raw: string, ip: string): Promise<string> {
		const cleaned = cleanDisplayText(raw, MAX_RULES_LEN);
		if (!cleaned) return "";
		const outcome = await this.checkText(cleaned, ip, { maxLen: MAX_RULES_LEN, bypassRateLimit: true, allowEmpty: true });
		if (outcome.status === "allowed") return outcome.name;
		if (outcome.status === "blocked") return "Custom";
		return this.isLocallyBlocked(cleaned) ? "Custom" : cleaned;
	}

	/** Handle `POST /api/check-name` (and CORS preflight `OPTIONS`). Returns true if handled. */
	async handleHttp(req: http.IncomingMessage, res: http.ServerResponse, url: URL, ip: string): Promise<boolean> {
		if (url.pathname !== "/api/check-name") {
			return false;
		}
		if (req.method === "OPTIONS") {
			res.writeHead(204, CORS_HEADERS);
			res.end();
			return true;
		}
		if (req.method !== "POST") {
			sendJson(res, 405, { allowed: false, reason: "method-not-allowed" });
			return true;
		}
		let parsed: unknown;
		try {
			parsed = await readJsonBody(req, 1024);
		} catch {
			sendJson(res, 400, { allowed: false, reason: "bad-request" });
			return true;
		}
		if (!parsed || typeof parsed !== "object" || typeof (parsed as Record<string, unknown>).name !== "string") {
			sendJson(res, 400, { allowed: false, reason: "bad-request" });
			return true;
		}
		const rawName = (parsed as { name: string }).name;
		const rawKind = (parsed as { kind?: unknown }).kind;
		const kind = rawKind === "build" || rawKind === "ruleset" ? rawKind : "name";
		const maxLen = kind === "name" ? MAX_NAME_LEN : MAX_ENTITY_NAME_LEN;
		const outcome = await this.checkText(rawName, ip, { maxLen, kind });
		switch (outcome.status) {
			case "allowed":
				sendJson(res, 200, { allowed: true, name: outcome.name });
				break;
			case "blocked":
				sendJson(res, 200, { allowed: false, reason: outcome.reason, fallback: outcome.fallback });
				break;
			case "rate-limited":
				sendJson(res, 429, { allowed: false, reason: outcome.reason });
				break;
			case "unavailable":
				sendJson(res, 503, { allowed: false, reason: outcome.reason });
				break;
		}
		return true;
	}
}
