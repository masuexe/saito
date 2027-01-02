import test from "node:test";
import assert from "node:assert/strict";
import { start } from "./server.mjs";

const config = (visibility, delay_secs = 0) => ({ type: "config", meta: { visibility, delay_secs } });
const begin = set_id => ({ type: "set_start", set_id, header_b64: "YQ==" });
const tick = (set_id, from_tick = 0) => ({ type: "ticks", set_id, from_tick, count: 1, data_b64: "AA==" });
const end = set_id => ({ type: "set_end", set_id, reason: "finished" });
const history = set_id => ({ type: "request_history", set_id });

async function room(t, delay = 0, options) {
	const { connect } = await start(t, options);
	const host = connect("/spectate/host/ABC234?v=1&peer=h");
	await host.next("welcome");
	host.send(config("public", delay));
	await host.sync();
	const watch = id => connect("/spectate/watch/ABC234?v=1&peer=" + id);
	const viewer = watch("w");
	await viewer.next("snapshot");
	await viewer.next("spectators");
	return { host, viewer, watch };
}

test("turning off clears previous and pending history, private sets stay private after re-enable", async t => {
	const { host, viewer, watch } = await room(t);
	for (const msg of [begin(1), tick(1), end(1), begin(2), tick(2), config("off")]) host.send(msg);
	assert.equal((await viewer.next("closed")).reason, "disabled");
	assert.equal((await watch("blocked").next("error")).reason, "disabled");
	for (const msg of [begin(3), tick(3), end(3), config("public")]) host.send(msg);
	await host.sync();
	const fresh = watch("new");
	assert.equal((await fresh.next("snapshot")).set, undefined);
	for (const id of [1, 2, 3]) fresh.send(history(id));
	await fresh.sync();
	assert.ok(!fresh.queue.some(m => m.type === "set_history"));
	host.send(begin(4));
	assert.equal((await fresh.next("set_start")).set_id, 4);
});

test("delayed rematch drains every tick before set_end and retains the full previous set", async t => {
	const { host, viewer, watch } = await room(t, 1);
	host.send(begin(1));
	assert.equal((await viewer.next()).type, "set_start");
	for (const msg of [tick(1), end(1), begin(2), tick(2)]) host.send(msg);
	await host.sync();
	const late = watch("late");
	assert.equal((await late.next("snapshot")).set.set_id, 1);
	const messages = [];
	for (let i = 0; i < 4; i++) {
		const m = await viewer.next();
		if (m.type === "spectators") { i--; continue; }
		messages.push([m.type, m.set_id]);
	}
	assert.deepEqual(messages, [["ticks", 1], ["set_end", 1], ["set_start", 2], ["ticks", 2]]);
	viewer.send(history(1));
	assert.equal((await viewer.next("set_history")).chunks[0].from_tick, 0);
});

test("resync requests the missing chunk and a reconnect receives only the suffix", async t => {
	const { host, watch } = await room(t);
	host.send(begin(1));
	host.send(tick(1, 1));
	assert.equal((await host.next("resync")).from_tick, 0);
	for (const msg of [tick(1), tick(1), tick(1, 1)]) host.send(msg);
	await host.sync();
	const resumed = watch("resume&set=1&after=1");
	const { set } = await resumed.next("snapshot");
	assert.deepEqual(set.chunks.map(c => c.from_tick), [1]);
});

test("directory matches HTTP listings and immediately removes a code-only room", async t => {
	const { connect, base } = await start(t);
	const directory = connect("/spectate/list?v=1");
	assert.deepEqual((await directory.next("rooms")).rooms, []);
	const host = connect("/spectate/host/ABC234?v=1&peer=h");
	await host.next("welcome");
	host.send(config("public"));
	const listing = await directory.next("rooms");
	assert.equal(listing.rooms[0].code, "ABC234");
	const rooms = async () => (await (await fetch(base + "/spectate/rooms")).json()).rooms;
	assert.deepEqual(await rooms(), listing.rooms);
	host.send(config("code-only"));
	assert.deepEqual((await directory.next("rooms")).rooms, []);
	assert.deepEqual(await rooms(), []);
	const viewer = connect("/spectate/watch/ABC234?v=1&peer=viewer");
	assert.equal((await viewer.next("snapshot")).room.code, "ABC234");
});

test("host departure unlists a room while delayed viewers receive the final set in order", async t => {
	const { host, viewer, watch } = await room(t, 1);
	for (const msg of [begin(1), tick(1), end(1), { type: "close" }]) host.send(msg);
	await new Promise(resolve => host.ws.once("close", resolve));
	assert.equal((await watch("late").next("error")).reason, "not-found");
	await viewer.next("closed");
	assert.deepEqual(viewer.queue.filter(m => m.set_id === 1).map(m => m.type), ["set_start", "ticks", "set_end"]);
});

test("moderated display names cannot transfer a released card to a different player", async t => {
	const { connect, base } = await start(t);
	const host = connect("/spectate/host/ABC234?v=1&peer=h");
	await host.next("welcome");
	const configure = (guest, stage) => host.send({
		type: "config", meta: { visibility: "public", names: ["Lan", guest], stage, delay_secs: 1 },
	});
	configure("nettai", "playing");
	await host.sync();
	const viewer = connect("/spectate/watch/ABC234?v=1&peer=w");
	await viewer.next("snapshot");
	host.send(begin(1));
	const card = { hp: [500, 123] };
	host.send({ ...tick(1), card });
	await viewer.next("ticks");
	const listed = async guest => {
		configure(guest, "lobby");
		await host.sync();
		const [room] = (await (await fetch(base + "/spectate/rooms")).json()).rooms;
		assert.deepEqual(room.names, ["Lan", "Player"]);
		return room;
	};
	const same = await listed(" nettai ");
	assert.equal(same.stage, "playing");
	assert.deepEqual(same.card, card);
	assert.equal((await listed("weenie")).card, undefined);
});

test("legacy score cannot bypass the delay, cards only reach the directory after ticks", async t => {
	const { connect, base } = await start(t);
	const listing = async () => (await (await fetch(base + "/spectate/rooms")).json()).rooms;
	const host = connect("/spectate/host/ABC234?v=1&peer=h");
	await host.next("welcome");
	const meta = { visibility: "public", stage: "playing", names: ["A", "B"], delay_secs: 1, score: [2, 1] };
	host.send({ type: "config", meta });
	await host.sync();
	const directory = connect("/spectate/list?v=1");
	const initial = (await directory.next("rooms")).rooms[0];
	assert.deepEqual(initial.score, [0, 0]);
	assert.equal(initial.card, undefined);
	const face = { navi: 1, form: 2, emotion: 3, variant: 0, palette: 0 };
	const card = { hp: [500, 123], round: 2, score: [1, 0], faces: [face, face] };
	host.send(begin(1));
	host.send({ ...tick(1), card: { ...card, extra: "ignored", faces: [{ ...face, extra: 42 }, face] } });
	host.send({ ...tick(1, 1), card: { hp: [-1, 1] } });
	await host.sync();
	assert.equal((await listing())[0].card, undefined);
	let released;
	do {
		released = (await directory.next("rooms")).rooms[0].card;
	} while (!released);
	assert.deepEqual(released, card);
	const viewer = connect("/spectate/watch/ABC234?v=1&peer=w");
	const snap = await viewer.next("snapshot");
	assert.equal(snap.room.card, undefined);
	const chunks = [...snap.set.chunks];
	if (chunks.length === 1) chunks.push(await viewer.next("ticks"));
	assert.equal(chunks.length, 2);
	assert.ok(chunks.every(chunk => !("card" in chunk)));
	host.send({ type: "config", meta: { ...meta, delay_secs: 0 } });
	await host.sync();
	const delayed = (await listing())[0];
	assert.deepEqual(delayed.score, [0, 0]);
	assert.equal(delayed.delay_secs, 1);
	host.send({ type: "config", meta: { ...meta, names: ["A", "C"] } });
	await host.sync();
	assert.equal((await listing())[0].card, undefined);
	host.send(config("off"));
	await host.sync();
	assert.deepEqual(await listing(), []);
});
