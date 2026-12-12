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
