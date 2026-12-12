// Offline recovery only. Never overwrite an index or publish orphan files automatically.
import fs from "node:fs";
import path from "node:path";
import { inspectReplay } from "./replay-sanitize.js";
import type { ReplayRecord } from "./replays.js";

const dir = process.argv[2];
if (!dir) throw new Error("Usage: node dist/recover-index.js REPLAYS_DIR");
const replays: ReplayRecord[] = [];
for (const file of fs.readdirSync(dir)) {
	if (!/^[a-f0-9]{16,64}\.saito$/.test(file)) continue;
	const target = path.join(dir, file);
	const stat = fs.lstatSync(target);
	if (!stat.isFile()) continue;
	const info = inspectReplay(fs.readFileSync(target));
	if (!info) {
		console.warn("Unreadable replay skipped:", file);
		continue;
	}
	const { ruleset, ...fields } = info;
	replays.push({ ...fields, id: file.slice(0, -6), size: stat.size, uploaded_at: Math.floor(stat.mtimeMs / 1000),
		score: [0, 0], result: "unfinished" });
}
if (!replays.length) throw new Error("No recoverable recordings");
fs.writeFileSync(path.join(dir, "index.recovered.json"), JSON.stringify({ replays }, null, 2), { flag: "wx" });
