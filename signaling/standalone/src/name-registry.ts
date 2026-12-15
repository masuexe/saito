import crypto from "node:crypto";
import fs from "node:fs";
import type http from "node:http";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { cleanDisplayText, DEFAULT_PLAYER_NAME, MAX_NAME_LEN } from "./text-policy.ts";
import type { ModerationOutcome, NameModerator } from "./moderation.ts";

/**
 * Account-free global player ID registry backed by SQLite (`node:sqlite`).
 *
 * Ownership is proved by a client-generated 2FA-style recovery code
 * (`SAITO-XXXX-XXXX-XXXX-XXXX`, 16 unambiguous Base32 chars = 80 bits).
 * Only `SHA-256("saito-name-v1:" + canonicalCode)` is stored server-side.
 *
 * Uniqueness policy:
 *   - Display preserves user casing; uniqueness key is NFKC + combining-stripped + collapsed spaces + lowercase
 *     (strictly case-insensitive to prevent lookalike impersonation).
 *   - Default name `"Player"` (case-insensitive) is never reserved.
 *   - Each `owner_hash` holds at most one name; claiming a new name atomically releases the previous one.
 *   - Inactive names expire after `ttlDays` (default 90 days) without `claim`/`verify`/`restore`/`rotate`.
 */

const RECOVERY_BODY_RE = /^[23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{16}$/;
const TOKEN_HASH_PREFIX = "saito-name-v1:";
const MUTATION_WINDOW_MS = 60 * 60 * 1000;
const RESTORE_WINDOW_MS = 60 * 1000;
const PRUNE_INTERVAL_MS = 60 * 60 * 1000;
const MAX_BODY_BYTES = 1024;

export interface NameRegistryConfig {
	dbPath: string;
	ttlDays: number;
	claimLimitPerHour: number;
	restoreLimitPerMinute: number;
	now?: () => number;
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

/**
 * Normalize a player display name into its strict case-insensitive uniqueness key.
 * Prevents lookalike spoofing via ASCII case, fullwidth variants, extra whitespace, or combining marks.
 */
export function normalizeNameKey(raw: string): string {
	const cleaned = cleanDisplayText(raw, MAX_NAME_LEN);
	if (!cleaned) return "";
	return cleaned
		.normalize("NFKC")
		.replace(/\p{Mn}/gu, "")
		.replace(/\s+/g, " ")
		.trim()
		.toLowerCase();
}

/** True when a normalized key is empty or the reserved unowned default `"player"`. */
export function isDefaultNameKey(key: string): boolean {
	return key === "" || key === DEFAULT_PLAYER_NAME.toLowerCase();
}

/**
 * Validate and canonicalize a 2FA-style recovery code into `SAITO-XXXX-XXXX-XXXX-XXXX`.
 * Accepts optional `SAITO-` prefix, case-insensitive letters, and arbitrary spaces/hyphens.
 */
export function canonicalizeRecoveryCode(raw: unknown): string | undefined {
	if (typeof raw !== "string") return undefined;
	const compact = raw.trim().toUpperCase().replace(/[\s-]+/g, "");
	const body = compact.startsWith("SAITO") && compact.length === 21 ? compact.slice(5) : compact;
	if (!RECOVERY_BODY_RE.test(body)) {
		return undefined;
	}
	return `SAITO-${body.slice(0, 4)}-${body.slice(4, 8)}-${body.slice(8, 12)}-${body.slice(12, 16)}`;
}

/** Compute the server-side owner hash for a canonical recovery code. */
export function hashRecoveryCode(canonicalCode: string): string {
	return crypto.createHash("sha256").update(TOKEN_HASH_PREFIX + canonicalCode, "utf8").digest("hex");
}

function hashOfRawToken(raw: unknown): string | undefined {
	const canonical = canonicalizeRecoveryCode(raw);
	return canonical ? hashRecoveryCode(canonical) : undefined;
}

export class NameRegistry {
	private readonly config: NameRegistryConfig;
	private readonly moderator: NameModerator;
	private readonly explicitlyDisabled: boolean;
	private readonly db?: DatabaseSync;
	private readonly nowFn: () => number;
	private readonly claimBuckets = new Map<string, number[]>();
	private readonly restoreBuckets = new Map<string, number[]>();
	private pruneTimer?: NodeJS.Timeout;

	constructor(config: NameRegistryConfig, moderator: NameModerator) {
		this.config = config;
		this.moderator = moderator;
		this.nowFn = config.now ?? (() => Date.now());
		const dbPath = config.dbPath.trim();
		if (!dbPath || dbPath.toLowerCase() === "off") {
			this.explicitlyDisabled = true;
			return;
		}
		this.explicitlyDisabled = false;
		try {
			fs.mkdirSync(path.dirname(dbPath), { recursive: true });
			this.db = new DatabaseSync(dbPath);
			this.db.exec(`
				PRAGMA journal_mode=WAL;
				PRAGMA busy_timeout=3000;
				CREATE TABLE IF NOT EXISTS player_names (
					owner_hash   TEXT PRIMARY KEY,
					name_key     TEXT NOT NULL UNIQUE,
					display_name TEXT NOT NULL,
					claimed_at   INTEGER NOT NULL,
					last_seen_at INTEGER NOT NULL
				);
				CREATE INDEX IF NOT EXISTS idx_player_names_last_seen ON player_names(last_seen_at);
			`);
			this.pruneExpired();
			this.pruneTimer = setInterval(() => {
				try {
					this.pruneExpired();
					this.pruneRateBuckets();
				} catch (err) {
					console.error("[name-registry] periodic prune failed:", err);
				}
			}, PRUNE_INTERVAL_MS);
			this.pruneTimer.unref();
		} catch (err) {
			console.error(`[name-registry] failed to initialize database at ${dbPath}:`, err);
			try {
				this.db?.close();
			} catch {
				// ignore
			}
			this.db = undefined;
		}
	}

	static fromEnv(moderator: NameModerator): NameRegistry {
		const replaysDir = (process.env.REPLAYS_DIR ?? "/data/replays").trim();
		const defaultPath =
			replaysDir && replaysDir.toLowerCase() !== "off"
				? path.join(path.dirname(replaysDir), "names.sqlite")
				: "off";
		return new NameRegistry(
			{
				dbPath: process.env.NAMES_DB_PATH ?? defaultPath,
				ttlDays: Math.max(1, Number(process.env.NAMES_TTL_DAYS ?? "90")),
				claimLimitPerHour: Math.max(1, Number(process.env.NAMES_CLAIM_LIMIT_PER_HOUR ?? "30")),
				restoreLimitPerMinute: Math.max(1, Number(process.env.NAMES_RESTORE_LIMIT_PER_MINUTE ?? "15")),
			},
			moderator,
		);
	}

	isEnabled(): boolean {
		return Boolean(this.db);
	}

	close(): void {
		if (this.pruneTimer) {
			clearInterval(this.pruneTimer);
			this.pruneTimer = undefined;
		}
		this.db?.close();
	}

	private nowSec(): number {
		return Math.floor(this.nowFn() / 1000);
	}

	private expiryCutoffSec(): number {
		return this.nowSec() - this.config.ttlDays * 86400;
	}

	private transaction<T>(fn: () => T): T {
		const db = this.db!;
		db.exec("BEGIN IMMEDIATE");
		try {
			const result = fn();
			db.exec("COMMIT");
			return result;
		} catch (err) {
			db.exec("ROLLBACK");
			throw err;
		}
	}

	/** Remove all expired entries older than `ttlDays`. Returns deleted row count. */
	pruneExpired(): number {
		if (!this.db) return 0;
		const cutoff = this.expiryCutoffSec();
		const res = this.db.prepare("DELETE FROM player_names WHERE last_seen_at < ?").run(cutoff);
		return Number(res.changes);
	}

	private lazyExpire(ownerHash?: string, nameKey?: string): void {
		const db = this.db!;
		const cutoff = this.expiryCutoffSec();
		if (ownerHash) {
			db.prepare("DELETE FROM player_names WHERE owner_hash = ? AND last_seen_at < ?").run(ownerHash, cutoff);
		}
		if (nameKey) {
			db.prepare("DELETE FROM player_names WHERE name_key = ? AND last_seen_at < ?").run(nameKey, cutoff);
		}
	}

	private allowBucket(buckets: Map<string, number[]>, ip: string, limit: number, windowMs: number): boolean {
		const now = this.nowFn();
		const cutoff = now - windowMs;
		const recent = (buckets.get(ip) ?? []).filter((t) => t > cutoff);
		if (recent.length >= limit) {
			buckets.set(ip, recent);
			return false;
		}
		recent.push(now);
		buckets.set(ip, recent);
		if (buckets.size > 4096) {
			for (const [k, v] of buckets) {
				if (v.length === 0 || v[v.length - 1] <= cutoff) {
					buckets.delete(k);
				}
			}
		}
		return true;
	}

	private pruneRateBuckets(): void {
		const now = this.nowFn();
		for (const [buckets, windowMs] of [
			[this.claimBuckets, MUTATION_WINDOW_MS],
			[this.restoreBuckets, RESTORE_WINDOW_MS],
		] as const) {
			const cutoff = now - windowMs;
			for (const [k, v] of buckets) {
				const kept = v.filter((t) => t > cutoff);
				if (kept.length === 0) buckets.delete(k);
				else buckets.set(k, kept);
			}
		}
	}

	private sendModerationFailure(res: http.ServerResponse, outcome: Exclude<ModerationOutcome, { status: "allowed" }>): void {
		switch (outcome.status) {
			case "blocked":
				sendJson(res, 200, { ok: false, allowed: false, reason: outcome.reason, fallback: outcome.fallback });
				break;
			case "rate-limited":
				sendJson(res, 429, { ok: false, allowed: false, reason: outcome.reason });
				break;
			case "unavailable":
				sendJson(res, 503, { ok: false, allowed: false, reason: outcome.reason });
				break;
		}
	}

	private async handleClaimOrVerify(
		res: http.ServerResponse,
		parsed: Record<string, unknown>,
		ip: string,
		mode: "claim" | "verify",
	): Promise<void> {
		if (typeof parsed.name !== "string") {
			sendJson(res, 400, { ok: false, allowed: false, reason: "bad-request" });
			return;
		}
		const ownerHash = hashOfRawToken(parsed.token);
		if (!ownerHash) {
			sendJson(res, 400, { ok: false, allowed: false, reason: "invalid-token" });
			return;
		}
		const cleaned = cleanDisplayText(parsed.name, MAX_NAME_LEN);
		const initialKey = normalizeNameKey(cleaned);

		if (isDefaultNameKey(initialKey)) {
			if (mode === "claim") {
				const released = this.transaction(() => {
					const r = this.db!.prepare("DELETE FROM player_names WHERE owner_hash = ?").run(ownerHash);
					return Number(r.changes) > 0;
				});
				sendJson(res, 200, { ok: true, allowed: true, name: DEFAULT_PLAYER_NAME, released });
			} else {
				sendJson(res, 200, { ok: true, allowed: true, name: DEFAULT_PLAYER_NAME });
			}
			return;
		}

		// Check whether this request mutates the registry before charging the mutation rate limit.
		const cutoff = this.expiryCutoffSec();
		const preExisting = this.db!
			.prepare("SELECT owner_hash, last_seen_at FROM player_names WHERE name_key = ?")
			.get(initialKey) as { owner_hash: string; last_seen_at: number } | undefined;
		const preMine = this.db!
			.prepare("SELECT name_key, last_seen_at FROM player_names WHERE owner_hash = ?")
			.get(ownerHash) as { name_key: string; last_seen_at: number } | undefined;
		const alreadyOwns =
			(preExisting !== undefined && preExisting.owner_hash === ownerHash && preExisting.last_seen_at >= cutoff) ||
			(mode === "verify" && preMine !== undefined && preMine.last_seen_at >= cutoff);

		if (!alreadyOwns && !this.allowBucket(this.claimBuckets, ip, this.config.claimLimitPerHour, MUTATION_WINDOW_MS)) {
			sendJson(res, 429, { ok: false, allowed: false, reason: "rate-limited" });
			return;
		}

		const mod = await this.moderator.checkText(cleaned, ip, { maxLen: MAX_NAME_LEN, kind: "name" });
		if (mod.status !== "allowed") {
			this.sendModerationFailure(res, mod);
			return;
		}

		const finalName = mod.name;
		const nameKey = normalizeNameKey(finalName);
		if (isDefaultNameKey(nameKey)) {
			sendJson(res, 200, { ok: true, allowed: true, name: DEFAULT_PLAYER_NAME });
			return;
		}

		const now = this.nowSec();
		const result = this.transaction(
			(): { status: "ok"; name: string; claimed: boolean; synced: boolean } | { status: "taken" } => {
				this.lazyExpire(ownerHash, nameKey);
				const mine = this.db!
					.prepare("SELECT name_key, display_name FROM player_names WHERE owner_hash = ?")
					.get(ownerHash) as { name_key: string; display_name: string } | undefined;

				// On verify, never let a stale second device silently overwrite an existing active registration:
				// synchronize it back to the owner's authoritative registered name instead.
				if (mode === "verify" && mine && mine.name_key !== nameKey) {
					this.db!.prepare("UPDATE player_names SET last_seen_at = ? WHERE owner_hash = ?").run(now, ownerHash);
					return { status: "ok", name: mine.display_name, claimed: false, synced: true };
				}

				const existing = this.db!
					.prepare("SELECT owner_hash FROM player_names WHERE name_key = ?")
					.get(nameKey) as { owner_hash: string } | undefined;

				if (existing && existing.owner_hash !== ownerHash) {
					return { status: "taken" };
				}

				if (existing && existing.owner_hash === ownerHash) {
					this.db!
						.prepare("UPDATE player_names SET display_name = ?, last_seen_at = ? WHERE owner_hash = ?")
						.run(finalName, now, ownerHash);
					return { status: "ok", name: finalName, claimed: false, synced: false };
				}

				// Either a fresh claim (or legacy auto-claim on verify when owner has no registration yet)
				// or an explicit rename replacing this owner's previous name atomically.
				if (mine) {
					this.db!
						.prepare("UPDATE player_names SET name_key = ?, display_name = ?, last_seen_at = ? WHERE owner_hash = ?")
						.run(nameKey, finalName, now, ownerHash);
				} else {
					this.db!
						.prepare(
							"INSERT INTO player_names (owner_hash, name_key, display_name, claimed_at, last_seen_at) VALUES (?, ?, ?, ?, ?)",
						)
						.run(ownerHash, nameKey, finalName, now, now);
				}
				return { status: "ok", name: finalName, claimed: true, synced: false };
			},
		);

		if (result.status === "taken") {
			sendJson(res, 200, { ok: false, allowed: false, reason: "taken" });
			return;
		}
		sendJson(res, 200, { ok: true, allowed: true, name: result.name, claimed: result.claimed, synced: result.synced });
	}

	private handleRelease(res: http.ServerResponse, parsed: Record<string, unknown>): void {
		const ownerHash = hashOfRawToken(parsed.token);
		if (!ownerHash) {
			sendJson(res, 400, { ok: false, reason: "invalid-token" });
			return;
		}
		const expectedName = typeof parsed.name === "string" ? parsed.name : undefined;
		const expectedKey = expectedName !== undefined ? normalizeNameKey(expectedName) : undefined;
		const released = this.transaction(() => {
			if (expectedKey && !isDefaultNameKey(expectedKey)) {
				const r = this.db!
					.prepare("DELETE FROM player_names WHERE owner_hash = ? AND name_key = ?")
					.run(ownerHash, expectedKey);
				return Number(r.changes) > 0;
			}
			const r = this.db!.prepare("DELETE FROM player_names WHERE owner_hash = ?").run(ownerHash);
			return Number(r.changes) > 0;
		});
		sendJson(res, 200, { ok: true, released });
	}

	private handleRestore(res: http.ServerResponse, parsed: Record<string, unknown>, ip: string): void {
		const ownerHash = hashOfRawToken(parsed.token);
		if (!ownerHash) {
			sendJson(res, 400, { ok: false, reason: "invalid-token" });
			return;
		}
		if (!this.allowBucket(this.restoreBuckets, ip, this.config.restoreLimitPerMinute, RESTORE_WINDOW_MS)) {
			sendJson(res, 429, { ok: false, reason: "rate-limited" });
			return;
		}
		const now = this.nowSec();
		const row = this.transaction(() => {
			this.lazyExpire(ownerHash);
			const found = this.db!
				.prepare("SELECT display_name FROM player_names WHERE owner_hash = ?")
				.get(ownerHash) as { display_name: string } | undefined;
			if (!found) return undefined;
			this.db!.prepare("UPDATE player_names SET last_seen_at = ? WHERE owner_hash = ?").run(now, ownerHash);
			return found;
		});
		if (!row) {
			sendJson(res, 200, { ok: false, reason: "not-found" });
			return;
		}
		sendJson(res, 200, { ok: true, name: row.display_name });
	}

	private handleRotate(res: http.ServerResponse, parsed: Record<string, unknown>, ip: string): void {
		const oldHash = hashOfRawToken(parsed.oldToken);
		const newHash = hashOfRawToken(parsed.newToken);
		if (!oldHash || !newHash || oldHash === newHash) {
			sendJson(res, 400, { ok: false, reason: "invalid-token" });
			return;
		}
		if (!this.allowBucket(this.restoreBuckets, ip, this.config.restoreLimitPerMinute, RESTORE_WINDOW_MS)) {
			sendJson(res, 429, { ok: false, reason: "rate-limited" });
			return;
		}
		const now = this.nowSec();
		const outcome = this.transaction((): { status: "ok"; name: string } | { status: "not-found" } | { status: "conflict" } => {
			this.lazyExpire(oldHash);
			this.lazyExpire(newHash);
			const existingOld = this.db!
				.prepare("SELECT display_name FROM player_names WHERE owner_hash = ?")
				.get(oldHash) as { display_name: string } | undefined;
			if (!existingOld) {
				return { status: "not-found" };
			}
			const existingNew = this.db!
				.prepare("SELECT 1 FROM player_names WHERE owner_hash = ?")
				.get(newHash);
			if (existingNew) {
				return { status: "conflict" };
			}
			this.db!
				.prepare("UPDATE player_names SET owner_hash = ?, last_seen_at = ? WHERE owner_hash = ?")
				.run(newHash, now, oldHash);
			return { status: "ok", name: existingOld.display_name };
		});
		if (outcome.status === "not-found") {
			sendJson(res, 200, { ok: false, reason: "not-found" });
			return;
		}
		if (outcome.status === "conflict") {
			sendJson(res, 409, { ok: false, reason: "conflict" });
			return;
		}
		sendJson(res, 200, { ok: true, name: outcome.name });
	}

	/** Handle `/api/name/{claim,verify,release,restore,rotate}` (and CORS `OPTIONS`). Returns true if handled. */
	async handleHttp(req: http.IncomingMessage, res: http.ServerResponse, url: URL, ip: string): Promise<boolean> {
		const match = url.pathname.match(/^\/api\/name\/(claim|verify|release|restore|rotate)$/);
		if (!match) {
			return false;
		}
		if (req.method === "OPTIONS") {
			res.writeHead(204, CORS_HEADERS);
			res.end();
			return true;
		}
		if (req.method !== "POST") {
			sendJson(res, 405, { ok: false, allowed: false, reason: "method-not-allowed" });
			return true;
		}
		if (!this.db) {
			if (this.explicitlyDisabled) {
				sendJson(res, 501, { ok: false, allowed: false, reason: "unsupported" });
			} else {
				sendJson(res, 503, { ok: false, allowed: false, reason: "unavailable" });
			}
			return true;
		}
		let parsed: unknown;
		try {
			parsed = await readJsonBody(req, MAX_BODY_BYTES);
		} catch {
			sendJson(res, 400, { ok: false, allowed: false, reason: "bad-request" });
			return true;
		}
		if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
			sendJson(res, 400, { ok: false, allowed: false, reason: "bad-request" });
			return true;
		}
		const body = parsed as Record<string, unknown>;
		const action = match[1];
		switch (action) {
			case "claim":
				await this.handleClaimOrVerify(res, body, ip, "claim");
				break;
			case "verify":
				await this.handleClaimOrVerify(res, body, ip, "verify");
				break;
			case "release":
				this.handleRelease(res, body);
				break;
			case "restore":
				this.handleRestore(res, body, ip);
				break;
			case "rotate":
				this.handleRotate(res, body, ip);
				break;
		}
		return true;
	}
}
