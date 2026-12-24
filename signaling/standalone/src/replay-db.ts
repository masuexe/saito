// This module runs only on the storage worker. One row commits the public metadata
// and its exact bytes together. Signaling and live tick delivery never wait on disk.
import { DatabaseSync } from "node:sqlite";
import fs from "node:fs";
import path from "node:path";
import { parentPort, workerData } from "node:worker_threads";
import { replayChannel, type ReplayChannel, type ReplayRecord } from "./replays.js";

export type Request =
	| { op: "list"; game?: string; channel?: ReplayChannel; limit: number }
	| { op: "get"; id: string }
	| { op: "has"; id: string }
	| { op: "insert"; record: Omit<ReplayRecord, "uploaded_at">; data: Uint8Array }
	| { op: "prune" }
	| { op: "close" };

const { dir, maxCount, maxAgeDays } = workerData;
fs.mkdirSync(dir, { recursive: true });
const db = new DatabaseSync(path.join(dir, "replays.sqlite"));
db.exec(`
	PRAGMA busy_timeout=3000;
	CREATE TABLE IF NOT EXISTS replays (
		id TEXT PRIMARY KEY, game TEXT NOT NULL, uploaded INTEGER NOT NULL,
		metadata TEXT NOT NULL, data BLOB NOT NULL, channel TEXT NOT NULL DEFAULT 'stable'
	);
	CREATE INDEX IF NOT EXISTS recent ON replays(uploaded DESC);
`);
function transaction<T>(fn: () => T): T {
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

function ensureChannelColumn() {
	const cols = db.prepare("PRAGMA table_info(replays)").all();
	if (!cols.some(col => col.name === "channel")) {
		db.exec("ALTER TABLE replays ADD COLUMN channel TEXT NOT NULL DEFAULT 'stable'");
	}
}

// Only a complete migration is marked done. Never infer ownership of unindexed
// files, nor delete the original files on a failed read, a retry or a downgrade.
function migrate() {
	const version = db.prepare("PRAGMA user_version").get()?.user_version;
	if (version === 2) {
		db.exec("CREATE INDEX IF NOT EXISTS recent_channel ON replays(channel, uploaded DESC)");
		return;
	}
	if (version === 1) {
		ensureChannelColumn();
		const updateChannel = db.prepare("UPDATE replays SET channel=? WHERE id=?");
		for (const row of db.prepare("SELECT id, metadata FROM replays").all()) {
			let engine = "";
			try {
				const parsed = JSON.parse(String(row.metadata));
				if (typeof parsed?.engine === "string") engine = parsed.engine;
			} catch {
				// Leave unreadable metadata as default 'stable'.
			}
			const ch = replayChannel(engine);
			if (ch !== "stable") updateChannel.run(ch, String(row.id));
		}
		db.exec("CREATE INDEX IF NOT EXISTS recent_channel ON replays(channel, uploaded DESC)");
		db.exec("PRAGMA user_version=2");
		return;
	}
	if (version !== 0) throw new Error("unsupported replay database version");
	ensureChannelColumn();
	const legacyInsert = db.prepare(
		"INSERT INTO replays (id, game, uploaded, metadata, data, channel) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING",
	);
	const index = path.join(dir, "index.json");
	const files = fs.readdirSync(dir);
	if (files.includes("index.json")) {
		const records = JSON.parse(fs.readFileSync(index, "utf8")).replays;
		if (!Array.isArray(records)) throw new Error("invalid legacy replay index");
		for (const r of records) {
			if (typeof r?.id !== "string" || !/^[0-9a-f]{16,64}$/.test(r.id) ||
				typeof r.game !== "string" || !Number.isSafeInteger(r.uploaded_at)) {
				throw new Error("invalid legacy replay entry");
			}
			const data = fs.readFileSync(path.join(dir, r.id + ".saito"));
			const record = { ...r, size: data.length };
			const ch = replayChannel(typeof r.engine === "string" ? r.engine : "");
			if (legacyInsert.run(record.id, record.game, record.uploaded_at, JSON.stringify(record), data, ch).changes !== 1) {
				throw new Error("duplicate legacy replay id");
			}
		}
	} else if (files.some(f => f.endsWith(".saito"))) {
		throw new Error("missing legacy replay index, restore index.json before migrating");
	}
	db.exec("CREATE INDEX IF NOT EXISTS recent_channel ON replays(channel, uploaded DESC)");
	db.exec("PRAGMA user_version=2");
}

function prune() {
	const cutoff = Math.floor(Date.now() / 1000) - maxAgeDays * 86400;
	db.prepare("DELETE FROM replays WHERE uploaded < ?").run(cutoff);
	const trimChannel = db.prepare(
		"DELETE FROM replays WHERE rowid IN (SELECT rowid FROM replays WHERE channel=? ORDER BY uploaded DESC, rowid DESC LIMIT -1 OFFSET ?)",
	);
	trimChannel.run("stable", maxCount);
	trimChannel.run("canary", maxCount);
}

transaction(migrate);
const insert = db.prepare(
	"INSERT INTO replays (id, game, uploaded, metadata, data, channel) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING",
);
function write(record: ReplayRecord, data: Uint8Array) {
	return insert.run(
		record.id, record.game, record.uploaded_at, JSON.stringify(record), data, replayChannel(record.engine),
	).changes === 1;
}
transaction(prune);

function run(req: Request) {
	switch (req.op) {
		case "has":
			return !!db.prepare("SELECT 1 FROM replays WHERE id=?").get(req.id);
		case "list":
			return db.prepare(
				"SELECT metadata FROM replays WHERE (? IS NULL OR game=?) AND (? IS NULL OR channel=?) ORDER BY uploaded DESC, rowid DESC LIMIT ?",
			)
				.all(req.game ?? null, req.game ?? null, req.channel ?? null, req.channel ?? null, req.limit)
				.map(row => JSON.parse(String(row.metadata)));
		case "get":
			return db.prepare("SELECT data FROM replays WHERE id=?").get(req.id)?.data;
		case "insert":
			return transaction(() => {
				// The unique constraint decides concurrent uploads after asynchronous moderation.
				// Order retention by completed uploads. A slow moderation request
				// can otherwise evict its own recording before the HTTP 201.
				const created = write({ ...req.record, uploaded_at: Math.floor(Date.now() / 1000) }, req.data);
				if (created) prune();
				return created;
			});
		case "prune":
			return transaction(prune);
		case "close":
			db.close();
	}
}
parentPort!.on("message", ({ seq, req }: { seq: number; req: Request }) => {
	try {
		parentPort!.postMessage({ seq, value: run(req) });
		if (req.op === "close") parentPort!.close();
	} catch (err) {
		parentPort!.postMessage({ seq, error: String(err) });
	}
});
