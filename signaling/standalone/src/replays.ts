import crypto from "node:crypto";
import { ReplayRepository } from "./replay-repository.js";
import type http from "node:http";
import { inspectReplay, rewriteReplayInfoText } from "./replay-sanitize.js";

export type ReplayResult = "p1" | "p2" | "draw" | "unfinished";
export type ReplayChannel = "stable" | "canary";

export function replayChannel(engine: string): ReplayChannel {
	const dash = engine.indexOf("-");
	if (dash < 0) return "stable";
	const firstTag = engine.slice(dash + 1).split(".")[0];
	return firstTag.toLowerCase() === "canary" ? "canary" : "stable";
}

export interface ReplayRecord {
	id: string;
	game: string;
	engine: string;
	content_hash: string;
	played_at: number;
	uploaded_at: number;
	names: [string, string];
	score: [number, number];
	rounds: number;
	ticks: number;
	result: ReplayResult;
	size: number;
}

export interface ReplayStoreConfig {
	dir: string;
	maxAgeDays: number;
	maxCount: number;
	maxBytes: number;
	uploadLimitPerMinute: number;
	moderateName?: (raw: string, client: string) => Promise<string>;
	moderateRules?: (raw: string, client: string) => Promise<string>;
}

const REPLAY_ID = /^[0-9a-f]{16,64}$/;
const REPLAY_MAGIC = Buffer.from([0x53, 0x54, 0x52, 0x50, 0x53]); // "STRP" + layout 0x53
const UPLOAD_WINDOW_MS = 60 * 1000;
const PRUNE_INTERVAL_MS = 30 * 60 * 1000;

const CORS_HEADERS: Record<string, string> = {
	"Access-Control-Allow-Origin": "*",
	"Access-Control-Allow-Methods": "GET, POST, OPTIONS",
	"Access-Control-Allow-Headers": "Content-Type",
};

function sendJson(res: http.ServerResponse, status: number, body: unknown): void {
	const text = JSON.stringify(body);
	res.writeHead(status, {
		...CORS_HEADERS,
		"Content-Type": "application/json; charset=utf-8",
		"Cache-Control": "no-store",
	});
	res.end(text);
}

function readBody(req: http.IncomingMessage, maxLen: number): Promise<Buffer> {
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
			resolve(Buffer.concat(chunks));
		});
		req.on("error", (err) => {
			if (done) return;
			done = true;
			reject(err);
		});
	});
}

function clampInt(raw: unknown, min: number, max: number, fallback: number): number {
	if (typeof raw !== "number" || !Number.isFinite(raw)) return fallback;
	return Math.max(min, Math.min(max, Math.floor(raw)));
}

function cleanStr(raw: unknown, maxLen: number): string {
	if (typeof raw !== "string") return "";
	return raw.replace(/[\u0000-\u001f\u007f]/g, "").trim().slice(0, maxLen);
}

function cleanResult(raw: unknown): ReplayResult {
	if (raw === "p1" || raw === "p2" || raw === "draw" || raw === "unfinished") {
		return raw;
	}
	return "unfinished";
}

export class ReplayStore {
	private readonly config: ReplayStoreConfig;
	private readonly db?: ReplayRepository;
	private uploadBuckets = new Map<string, number[]>();
	private pruneTimer?: NodeJS.Timeout;

	constructor(config: ReplayStoreConfig) {
		this.config = config;
		const dir = config.dir.trim();
		if (!dir || dir.toLowerCase() === "off") return;
		this.db = new ReplayRepository(config);
		this.pruneTimer = setInterval(() => {
			this.pruneBuckets();
			void this.db!.query({ op: "prune" }).catch(err => console.error("Replay retention failed:", err));
		}, PRUNE_INTERVAL_MS);
		this.pruneTimer.unref();
	}

	isEnabled(): boolean {
		return !!this.db;
	}

	async close() {
		clearInterval(this.pruneTimer);
		await this.db?.close();
	}

	private pruneBuckets() {
		const rateCutoff = Date.now() - UPLOAD_WINDOW_MS;
		for (const [k, times] of this.uploadBuckets) {
			const kept = times.filter((t) => t > rateCutoff);
			if (kept.length === 0) {
				this.uploadBuckets.delete(k);
			} else {
				this.uploadBuckets.set(k, kept);
			}
		}

	}

	private allowUpload(client: string): boolean {
		if (this.config.uploadLimitPerMinute <= 0) return true;
		const now = Date.now();
		const cutoff = now - UPLOAD_WINDOW_MS;
		const list = (this.uploadBuckets.get(client) ?? []).filter((t) => t > cutoff);
		if (list.length >= this.config.uploadLimitPerMinute) {
			this.uploadBuckets.set(client, list);
			return false;
		}
		list.push(now);
		this.uploadBuckets.set(client, list);
		return true;
	}

	async handleHttp(
		req: http.IncomingMessage,
		res: http.ServerResponse,
		url: URL,
		client: string,
	): Promise<boolean> {
		const isCollection = url.pathname === "/replays" || url.pathname === "/replays/";
		const itemMatch = url.pathname.match(/^\/replays\/([^/]+)\/?$/);
		if (!isCollection && !itemMatch) {
			return false;
		}

		if (req.method === "OPTIONS") {
			res.writeHead(204, CORS_HEADERS);
			res.end();
			return true;
		}

		if (!this.db) {
			sendJson(res, 503, { error: "replay storage is disabled on this server" });
			return true;
		}

		try {
			return await this.serve(this.db, req, res, url, client, isCollection, itemMatch);
		} catch (err) {
			console.error("Replay request failed:", err);
			sendJson(res, 503, { error: "replay storage unavailable" });
			return true;
		}
	}

	private async serve(db: ReplayRepository, req: http.IncomingMessage, res: http.ServerResponse,
		url: URL, client: string, isCollection: boolean, itemMatch: RegExpMatchArray | null): Promise<boolean> {
		if (isCollection && (req.method === "GET" || req.method === "HEAD")) {
			const game = url.searchParams.get("game") ?? undefined;
			const rawChannel = url.searchParams.get("channel")?.trim().toLowerCase();
			let channel: ReplayChannel | undefined;
			if (!rawChannel) {
				// Default omitted channel to stable so older Stable clients stop seeing Canary replays.
				channel = "stable";
			} else if (rawChannel === "stable" || rawChannel === "canary") {
				channel = rawChannel;
			} else if (rawChannel === "all") {
				channel = undefined;
			} else {
				sendJson(res, 400, { error: "invalid channel" });
				return true;
			}
			const rawLimit = Number(url.searchParams.get("limit") ?? "50");
			const limit = Number.isFinite(rawLimit) && rawLimit > 0 ? rawLimit : 50;
			const replays = await db.query<ReplayRecord[]>({
				op: "list", game: game && cleanStr(game, 32) || undefined, channel,
				limit: Math.min(this.config.maxCount, Math.max(1, Math.floor(limit))),
			});
			const body = JSON.stringify({ replays });
			res.writeHead(200, {
				...CORS_HEADERS,
				"Content-Type": "application/json; charset=utf-8",
				"Cache-Control": "no-store",
			});
			res.end(req.method === "HEAD" ? undefined : body);
			return true;
		}

		if (isCollection && req.method === "POST") {
			if (!this.allowUpload(client)) {
				sendJson(res, 429, { error: "upload rate limit reached" });
				return true;
			}
			const maxJsonLen = Math.ceil(this.config.maxBytes * 1.4) + 16_384;
			let raw: Buffer;
			try {
				raw = await readBody(req, maxJsonLen);
			} catch (err) {
				const msg = err instanceof Error ? err.message : "bad request";
				sendJson(res, msg === "payload too large" ? 413 : 400, { error: msg });
				return true;
			}
			let payload: Record<string, unknown>;
			try {
				const parsed = JSON.parse(raw.toString("utf8"));
				if (!parsed || typeof parsed !== "object") {
					throw new Error("expected JSON object");
				}
				payload = parsed as Record<string, unknown>;
			} catch {
				sendJson(res, 400, { error: "invalid JSON body" });
				return true;
			}

			const dataB64 = typeof payload.data_b64 === "string" ? payload.data_b64 : "";
			if (!dataB64) {
				sendJson(res, 400, { error: "missing data_b64" });
				return true;
			}
			let bytes = Buffer.from(dataB64, "base64");
			if (bytes.length < REPLAY_MAGIC.length + 12 || bytes.length > this.config.maxBytes) {
				sendJson(res, bytes.length > this.config.maxBytes ? 413 : 400, {
					error: `replay size out of bounds (${bytes.length} bytes)`,
				});
				return true;
			}
			if (!bytes.subarray(0, REPLAY_MAGIC.length).equals(REPLAY_MAGIC)) {
				sendJson(res, 400, { error: "invalid replay file header" });
				return true;
			}

			const info = inspectReplay(bytes);
			if (!info) {
				sendJson(res, 400, { error: "invalid replay recording" });
				return true;
			}

			const game = cleanStr(payload.game, 32);
			const engine = cleanStr(payload.engine, 32);
			if (game !== info.game || engine !== info.engine) {
				sendJson(res, 400, { error: "game or engine mismatch" });
				return true;
			}

			const rawKey = typeof payload.dedup_key === "string" ? payload.dedup_key.toLowerCase() : "";
			const id = REPLAY_ID.test(rawKey)
				? rawKey.slice(0, 32)
				: crypto.createHash("sha256").update(bytes).digest("hex").slice(0, 32);

			if (await db.query<boolean>({ op: "has", id })) {
				sendJson(res, 200, { ok: true, id, duplicate: true });
				return true;
			}

			const nowSec = Math.floor(Date.now() / 1000);
			const rawNames: [string, string] =
				Array.isArray(payload.names) && payload.names.length === 2
					? [cleanStr(payload.names[0], 48), cleanStr(payload.names[1], 48)]
					: ["", ""];
			const effectiveNames: [string, string] = [
				rawNames[0] || cleanStr(info.names[0], 48),
				rawNames[1] || cleanStr(info.names[1], 48),
			];
			const names: [string, string] = this.config.moderateName
				? [
						await this.config.moderateName(effectiveNames[0], client),
						await this.config.moderateName(effectiveNames[1], client),
					]
				: effectiveNames;
			const moderatedRuleset =
				info.ruleset && this.config.moderateRules
					? await this.config.moderateRules(info.ruleset, client)
					: undefined;
			bytes = Buffer.from(
				rewriteReplayInfoText(bytes, {
					names,
					...(moderatedRuleset !== undefined ? { ruleset: moderatedRuleset } : {}),
				}),
			);
			if (bytes.length > this.config.maxBytes) {
				sendJson(res, 413, {
					error: `replay size out of bounds (${bytes.length} bytes)`,
				});
				return true;
			}
			const score: [number, number] =
				Array.isArray(payload.score) && payload.score.length === 2
					? [clampInt(payload.score[0], 0, 99, 0), clampInt(payload.score[1], 0, 99, 0)]
					: [0, 0];
			const record: Omit<ReplayRecord, "uploaded_at"> = {
				id,
				game,
				engine,
				content_hash: info.content_hash,
				played_at: clampInt(payload.played_at, 0, nowSec + 3600, nowSec),
				names,
				score,
				rounds: info.rounds,
				ticks: info.ticks,
				result: cleanResult(payload.result),
				size: bytes.length,
			};

			const created = await db.query<boolean>({ op: "insert", record, data: bytes });
			sendJson(res, created ? 201 : 200, { ok: true, id, duplicate: !created });
			return true;
		}

		if (itemMatch && (req.method === "GET" || req.method === "HEAD")) {
			const id = itemMatch[1].toLowerCase();
			const data = REPLAY_ID.test(id) ? await db.query<Uint8Array | undefined>({ op: "get", id }) : undefined;
			if (!data) {
				sendJson(res, 404, { error: "replay not found" });
				return true;
			}
			res.writeHead(200, {
				...CORS_HEADERS,
				"Content-Type": "application/octet-stream",
				"Content-Length": String(data.length),
				"Cache-Control": "public, max-age=3600",
			});
			res.end(req.method === "HEAD" ? undefined : data);
			return true;
		}

		sendJson(res, 405, { error: "method not allowed" });
		return true;
	}
}
