import assert from "node:assert/strict";
import test from "node:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import http from "node:http";
import { once } from "node:events";
import { execFileSync } from "node:child_process";
import { DatabaseSync } from "node:sqlite";
import { ReplayStore } from "../dist/replays.js";

const id = "1234567890abcdef";
function section(name, data) {
	const len = Buffer.alloc(4);
	len.writeUInt32LE(data.length);
	return Buffer.concat([Buffer.from(name), len, data]);
}
const replay = makeReplay("dev", "exe6");
function makeReplay(engine, game = "exe6") {
	const enc = s => Buffer.concat([Buffer.from([s.length]), Buffer.from(s)]);
	return Buffer.concat([
		Buffer.from("STRPS"),
		section("SHED", Buffer.concat([enc(engine), enc(game), Buffer.alloc(16)])),
		section("SINF", Buffer.alloc(13)),
		section("SMTC", Buffer.from("match")),
		Buffer.from("STCK\0"),
	]);
}
function folder(t) {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), "saito-replays-"));
	t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
	return dir;
}
async function start(t, dir, options = {}) {
	const store = new ReplayStore({ dir, maxAgeDays: 7, maxCount: 2, maxBytes: 1024,
		uploadLimitPerMinute: 10, ...options });
	const server = http.createServer((req, res) => store.handleHttp(req, res, new URL(req.url, "http://localhost"), "test"));
	server.listen(0, "127.0.0.1");
	await once(server, "listening");
	const url = "http://127.0.0.1:" + server.address().port + "/replays";
	const close = async () => {
		if (!server.listening) return;
		server.close();
		await store.close();
	};
	t.after(close);
	return {
		close,
		get: (suffix = "") => fetch(url + suffix),
		save: (key = id, data = replay, name = "", engine = "dev", game = "exe6") => fetch(url, { method: "POST", body: JSON.stringify({
			game, engine, dedup_key: key, names: [name, ""], data_b64: data.toString("base64"),
		}) }),
	};
}

test("simultaneous uploads have one winner, even across moderation and restart", async t => {
	const dir = folder(t);
	let release;
	const wait = new Promise(resolve => { release = resolve });
	let arrived = 0;
	const db = await start(t, dir, { moderateName: async name => {
		if (++arrived === 2) release();
		await wait;
		return name;
	} });
	const uploads = await Promise.all(["A", "B"].map(name => db.save(id, replay, name)));
	assert.deepEqual(uploads.map(r => r.status).sort(), [200, 201]);
	const winner = uploads[0].status === 201 ? "A" : "B";
	await db.close();
	const next = await start(t, dir);
	const { replays } = await (await next.get()).json();
	assert.equal(replays.length, 1);
	assert.equal(replays[0].names[0], winner);
	assert.equal((await next.get("/" + id)).status, 200);
	assert.equal((await next.save()).status, 200);
});

test("migration is atomic and preserves legacy files when the index is missing or corrupt", async t => {
	const dir = folder(t);
	const file = path.join(dir, id + ".saito");
	fs.writeFileSync(file, replay);
	for (const bad of [undefined, "{", '{"replays":[null]}']) {
		if (bad) fs.writeFileSync(path.join(dir, "index.json"), bad);
		const db = await start(t, dir);
		assert.equal((await db.get()).status, 503);
		await db.close();
		assert.deepEqual(fs.readFileSync(file), replay);
	}
	execFileSync(process.execPath, ["dist/recover-index.js", dir]);
	fs.copyFileSync(path.join(dir, "index.recovered.json"), path.join(dir, "index.json"));
	const db = await start(t, dir);
	assert.deepEqual(Buffer.from(await (await db.get("/" + id)).arrayBuffer()), replay);
	await db.close();
});

test("failed transaction leaves no duplicate and no partial retention changes", async t => {
	const dir = folder(t);
	const db = await start(t, dir, { maxCount: 1 });
	assert.equal((await db.save()).status, 201);
	const external = new DatabaseSync(path.join(dir, "replays.sqlite"));
	t.after(() => external.close());
	external.exec("CREATE TRIGGER fail BEFORE DELETE ON replays BEGIN SELECT RAISE(ABORT, 'simulated failure'); END");
	assert.equal((await db.save(id + "1")).status, 503);
	assert.equal((await db.get("/" + id)).status, 200);
	assert.equal((await db.get("/" + id + "1")).status, 404);
	external.exec("DROP TRIGGER fail");
	assert.equal((await db.save(id + "1")).status, 201);
	assert.equal((await db.get("/" + id)).status, 404);
});

test("truncated recordings do not enter the public feed", async t => {
	const db = await start(t, folder(t));
	for (const n of [1, 5, 12]) assert.equal((await db.save(id, replay.subarray(0, -n))).status, 400);
	assert.equal((await db.save()).status, 201);
});

test("retention uses completion order when moderation reverses two uploads", async t => {
	let release, started;
	const waiting = new Promise(resolve => { started = resolve; });
	const gate = new Promise(resolve => { release = resolve; });
	const db = await start(t, folder(t), { maxCount: 1, moderateName: async name => {
		if (name === "slow") {
			started();
			await gate;
		}
		return name;
	} });
	const slow = db.save(id, replay, "slow");
	await waiting;
	// Upload timestamps are stored in whole seconds.
	await new Promise(resolve => setTimeout(resolve, 1050));
	try {
		assert.equal((await db.save(id + "1")).status, 201);
	} finally {
		release();
	}
	assert.equal((await slow).status, 201);
	assert.equal((await db.get("/" + id)).status, 200);
	assert.equal((await db.get("/" + id + "1")).status, 404);
});

test("channel filter and per-channel retention isolate stable and canary replays", async t => {
	const stable1 = makeReplay("0.19.0");
	const stable2 = makeReplay("0.19.1");
	const canary1 = makeReplay("0.19.0-canary.42");
	const canary2 = makeReplay("0.19.0-CANARY.43");
	const db = await start(t, folder(t), { maxCount: 1 });

	assert.equal((await db.save("0000000000000001", stable1, "S1", "0.19.0")).status, 201);
	assert.equal((await db.save("0000000000000002", canary1, "C1", "0.19.0-canary.42")).status, 201);

	const onlyStable = (await (await db.get("?game=exe6&channel=stable")).json()).replays;
	const defaultChannel = (await (await db.get("?game=exe6")).json()).replays;
	const onlyCanary = (await (await db.get("?game=exe6&channel=canary")).json()).replays;
	const all = (await (await db.get("?game=exe6&channel=all&limit=10")).json()).replays;
	assert.deepEqual(onlyStable.map(r => r.id), ["0000000000000001"]);
	assert.deepEqual(defaultChannel.map(r => r.id), ["0000000000000001"]);
	assert.deepEqual(onlyCanary.map(r => r.id), ["0000000000000002"]);
	assert.equal(all.length, 1); // capped by maxCount=1
	assert.equal((await db.get("?channel=bogus")).status, 400);

	// A second canary upload evicts only the older canary replay, leaving stable intact.
	assert.equal((await db.save("0000000000000003", canary2, "C2", "0.19.0-CANARY.43")).status, 201);
	assert.equal((await db.get("/0000000000000001")).status, 200);
	assert.equal((await db.get("/0000000000000002")).status, 404);
	assert.equal((await db.get("/0000000000000003")).status, 200);

	// A second stable upload evicts only the older stable replay, leaving canary intact.
	assert.equal((await db.save("0000000000000004", stable2, "S2", "0.19.1")).status, 201);
	assert.equal((await db.get("/0000000000000001")).status, 404);
	assert.equal((await db.get("/0000000000000004")).status, 200);
	assert.equal((await db.get("/0000000000000003")).status, 200);
});

test("v1 replay database upgrades cleanly and backfills channel from engine metadata", async t => {
	const dir = folder(t);
	const raw = new DatabaseSync(path.join(dir, "replays.sqlite"));
	const now = Math.floor(Date.now() / 1000);
	raw.exec(`
		CREATE TABLE replays (
			id TEXT PRIMARY KEY, game TEXT NOT NULL, uploaded INTEGER NOT NULL,
			metadata TEXT NOT NULL, data BLOB NOT NULL
		);
		PRAGMA user_version=1;
	`);
	const stableData = makeReplay("0.19.0");
	const canaryData = makeReplay("0.19.0-canary.7");
	const insert = raw.prepare("INSERT INTO replays VALUES (?, ?, ?, ?, ?)");
	insert.run(
		"aaaaaaaaaaaaaaaa", "exe6", now,
		JSON.stringify({ id: "aaaaaaaaaaaaaaaa", game: "exe6", engine: "0.19.0", uploaded_at: now }),
		stableData,
	);
	insert.run(
		"bbbbbbbbbbbbbbbb", "exe6", now,
		JSON.stringify({ id: "bbbbbbbbbbbbbbbb", game: "exe6", engine: "0.19.0-canary.7", uploaded_at: now }),
		canaryData,
	);
	raw.close();

	const db = await start(t, dir, { maxCount: 10 });
	const stableRows = (await (await db.get("?game=exe6&channel=stable")).json()).replays;
	const canaryRows = (await (await db.get("?game=exe6&channel=canary")).json()).replays;
	const allRows = (await (await db.get("?game=exe6&channel=all")).json()).replays;
	assert.deepEqual(stableRows.map(r => r.id), ["aaaaaaaaaaaaaaaa"]);
	assert.deepEqual(canaryRows.map(r => r.id), ["bbbbbbbbbbbbbbbb"]);
	assert.deepEqual(allRows.map(r => r.id).sort(), ["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"]);
});

test("aborted legacy 5-column v0 database recovers once index.json is restored", async t => {
	const dir = folder(t);
	const raw = new DatabaseSync(path.join(dir, "replays.sqlite"));
	raw.exec(`
		CREATE TABLE replays (
			id TEXT PRIMARY KEY, game TEXT NOT NULL, uploaded INTEGER NOT NULL,
			metadata TEXT NOT NULL, data BLOB NOT NULL
		);
		PRAGMA user_version=0;
	`);
	raw.close();

	const now = Math.floor(Date.now() / 1000);
	const canaryData = makeReplay("0.19.0-canary.9");
	fs.writeFileSync(path.join(dir, "cccccccccccccccc.saito"), canaryData);
	fs.writeFileSync(path.join(dir, "index.json"), JSON.stringify({
		replays: [{ id: "cccccccccccccccc", game: "exe6", engine: "0.19.0-canary.9", uploaded_at: now }],
	}));

	const db = await start(t, dir, { maxCount: 10 });
	const canaryRows = (await (await db.get("?game=exe6&channel=canary")).json()).replays;
	assert.deepEqual(canaryRows.map(r => r.id), ["cccccccccccccccc"]);
	assert.equal((await db.get("/cccccccccccccccc")).status, 200);
});
