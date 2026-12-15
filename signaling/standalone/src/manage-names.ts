import { DatabaseSync } from "node:sqlite";
import { normalizeNameKey } from "./name-registry.ts";

/**
 * Maintainer CLI for inspecting and manually releasing player names in `names.sqlite`.
 *
 * Usage:
 *   node dist/manage-names.js list [dbPath]
 *   node dist/manage-names.js lookup <name> [dbPath]
 *   node dist/manage-names.js release <name> [dbPath]
 *   node dist/manage-names.js prune [ttlDays] [dbPath]
 */

const [, , cmd, arg1, arg2] = process.argv;
const defaultDb = process.env.NAMES_DB_PATH ?? "/data/names.sqlite";

function openDb(dbPath: string): DatabaseSync {
	const db = new DatabaseSync(dbPath);
	db.exec("PRAGMA busy_timeout=3000;");
	return db;
}

function fmtTime(sec: number): string {
	return new Date(sec * 1000).toISOString();
}

switch (cmd) {
	case "list": {
		const db = openDb(arg1 ?? defaultDb);
		const rows = db
			.prepare("SELECT display_name, name_key, owner_hash, claimed_at, last_seen_at FROM player_names ORDER BY last_seen_at DESC")
			.all() as { display_name: string; name_key: string; owner_hash: string; claimed_at: number; last_seen_at: number }[];
		console.log(`Total: ${rows.length}`);
		for (const r of rows) {
			console.log(
				`${r.display_name} (key=${r.name_key}, owner=${r.owner_hash.slice(0, 12)}, claimed=${fmtTime(r.claimed_at)}, seen=${fmtTime(r.last_seen_at)})`,
			);
		}
		db.close();
		break;
	}
	case "lookup": {
		if (!arg1) {
			console.error("Usage: manage-names.js lookup <name> [dbPath]");
			process.exit(1);
		}
		const key = normalizeNameKey(arg1);
		const db = openDb(arg2 ?? defaultDb);
		const row = db
			.prepare("SELECT display_name, name_key, owner_hash, claimed_at, last_seen_at FROM player_names WHERE name_key = ?")
			.get(key) as { display_name: string; name_key: string; owner_hash: string; claimed_at: number; last_seen_at: number } | undefined;
		if (!row) {
			console.log(`Not found: ${arg1} (key=${key})`);
		} else {
			console.log(
				JSON.stringify(
					{
						display_name: row.display_name,
						name_key: row.name_key,
						owner_hash_prefix: row.owner_hash.slice(0, 12),
						claimed_at: fmtTime(row.claimed_at),
						last_seen_at: fmtTime(row.last_seen_at),
					},
					null,
					2,
				),
			);
		}
		db.close();
		break;
	}
	case "release": {
		if (!arg1) {
			console.error("Usage: manage-names.js release <name> [dbPath]");
			process.exit(1);
		}
		const key = normalizeNameKey(arg1);
		const db = openDb(arg2 ?? defaultDb);
		const res = db.prepare("DELETE FROM player_names WHERE name_key = ?").run(key);
		console.log(Number(res.changes) > 0 ? `Released: ${arg1} (key=${key})` : `Not found: ${arg1} (key=${key})`);
		db.close();
		break;
	}
	case "prune": {
		const ttlDays = Math.max(1, Number(arg1 ?? process.env.NAMES_TTL_DAYS ?? "90"));
		const db = openDb(arg2 ?? defaultDb);
		const cutoff = Math.floor(Date.now() / 1000) - ttlDays * 86400;
		const res = db.prepare("DELETE FROM player_names WHERE last_seen_at < ?").run(cutoff);
		console.log(`Pruned ${res.changes} expired entries (ttl=${ttlDays}d).`);
		db.close();
		break;
	}
	default:
		console.error("Usage: manage-names.js <list|lookup|release|prune> ...");
		process.exit(1);
}
