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
