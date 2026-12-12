// This module runs only on the storage worker. One row commits the public metadata
// and its exact bytes together. Signaling and live tick delivery never wait on disk.
import { DatabaseSync } from "node:sqlite";
import fs from "node:fs";
import path from "node:path";
import { parentPort, workerData } from "node:worker_threads";
import type { ReplayRecord } from "./replays.js";

export type Request =
	| { op: "list"; game?: string; limit: number }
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
		metadata TEXT NOT NULL, data BLOB NOT NULL
	);
	CREATE INDEX IF NOT EXISTS recent ON replays(uploaded DESC);
`);
const insert = db.prepare("INSERT INTO replays VALUES (?, ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING");
function write(record: ReplayRecord, data: Uint8Array) {
	return insert.run(record.id, record.game, record.uploaded_at, JSON.stringify(record), data).changes === 1;
}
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

// Only a complete migration is marked done. Never infer ownership of unindexed
// files, nor delete the original files on a failed read, a retry or a downgrade.
function migrate() {
	const version = db.prepare("PRAGMA user_version").get()?.user_version;
	if (version === 1) return;
	if (version !== 0) throw new Error("unsupported replay database version");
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
			if (!write({ ...r, size: data.length }, data)) throw new Error("duplicate legacy replay id");
		}
	} else if (files.some(f => f.endsWith(".saito"))) {
		throw new Error("missing legacy replay index, restore index.json before migrating");
	}
	db.exec("PRAGMA user_version=1");
}

function prune() {
	const cutoff = Math.floor(Date.now() / 1000) - maxAgeDays * 86400;
	db.prepare("DELETE FROM replays WHERE uploaded < ?").run(cutoff);
	db.prepare("DELETE FROM replays WHERE rowid IN (SELECT rowid FROM replays ORDER BY uploaded DESC, rowid DESC LIMIT -1 OFFSET ?)").run(maxCount);
}

transaction(migrate);
transaction(prune);

function run(req: Request) {
	switch (req.op) {
		case "has":
			return !!db.prepare("SELECT 1 FROM replays WHERE id=?").get(req.id);
		case "list":
			return db.prepare("SELECT metadata FROM replays WHERE (? IS NULL OR game=?) ORDER BY uploaded DESC, rowid DESC LIMIT ?")
				.all(req.game ?? null, req.game ?? null, req.limit).map(row => JSON.parse(String(row.metadata)));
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
