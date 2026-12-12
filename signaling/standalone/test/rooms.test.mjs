import test from "node:test";
import assert from "node:assert/strict";
import { start } from "./server.mjs";

test("moderated build can open an invite, exchange signaling and release a slot", async t => {
	const { connect, base } = await start(t);
	const r = await fetch(base + "/api/check-name", { method: "POST", body: JSON.stringify({ name: "Test", kind: "build" }) });
	assert.equal((await r.json()).allowed, true);
	const host = connect("/rooms?peer=a&v=1");
	const { role, code } = await host.next("welcome");
	assert.equal(role, "host");
	const join = peer => connect("/rooms/" + code + "?v=1&peer=" + peer);
	const player = join("b");
	assert.equal((await player.next("welcome")).role, "join");
	assert.equal((await host.next("peer")).present, true);
	assert.equal((await join("c").next("error")).reason, "full");
	player.send({ type: "signal", data: "hello" });
	assert.equal((await host.next("signal")).data, "hello");
	player.send({ type: "leave" });
	assert.equal((await host.next("peer")).present, false);
	assert.equal((await join("d").next("welcome")).role, "join");
});

test("reconnect preserves signaling after a socket replacement and supplies both ICE configurations", async t => {
	const { connect } = await start(t, { TURN_URLS: "turn:localhost:3478", TURN_SECRET: "integration-test" });
	const route = "/reconnect/" + "a".repeat(32) + "?v=1&peer=";
	const first = connect(route + "x");
	assert.equal((await first.next("welcome")).peer, false);
	const second = connect(route + "y");
	const joined = await second.next("welcome");
	const present = await first.next("peer");
	assert.equal(joined.peer, true);
	assert.equal(present.present, true);
	for (const message of [present, joined]) {
		assert.deepEqual(message.iceServers.at(-1).urls, ["turn:localhost:3478"]);
		assert.ok(message.iceServers.at(-1).credential);
	}
	const replacement = connect(route + "x");
	assert.equal((await replacement.next("welcome")).peer, true);
	assert.equal((await second.next("peer")).present, true);
	second.send({ type: "signal", data: "after reconnect" });
	assert.equal((await replacement.next("signal")).data, "after reconnect");
	await second.sync();
	assert.ok(!second.queue.some(m => m.type === "peer" && !m.present));
});
