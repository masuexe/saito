import test from "node:test";
import assert from "node:assert/strict";
import { Timeline } from "../dist/timeline.js";

test("multiple queued rematches respect the original delay even when a later set has zero delay", () => {
	const timeline = new Timeline();
	const seen = [];
	const send = payload => { const msg = JSON.parse(payload); seen.push([msg.type, msg.set_id]) };
	for (const id of [1, 2, 3]) {
		timeline.start(id, "YQ==", id === 1 ? 5000 : 0, id, send);
		timeline.append(0, 1, "AA==", id, send);
		timeline.finish("finished", id, send);
	}
	timeline.flush(4999, send);
	assert.deepEqual(seen, []);
	assert.equal(timeline.snapshot(), undefined);
	timeline.flush(6000, send);
	assert.deepEqual(seen, [1, 2, 3].flatMap(id => [["set_start", id], ["ticks", id], ["set_end", id]]));
	assert.equal(timeline.history(3).chunks.length, 1);
	timeline.flush(700000, send);
	assert.equal(timeline.history(3), undefined);
});

test("room and global limits reject growth and release the budget on cleanup", () => {
	const send = () => {};
	const rooms = [];
	const chunk = "A".repeat(32768);
	for (let i = 0; i < 40; i++) {
		const timeline = new Timeline();
		rooms.push(timeline);
		if (!timeline.start(1, chunk, 5000, 0, send)) break;
		let n = 0;
		while (n < 100 && timeline.append(n, 1, chunk, 0, send)) n++;
		assert.ok(n < 100);
	}
	assert.ok(rooms.length > 1 && rooms.length < 40);
	for (const room of rooms) room.clear();
	assert.ok(rooms[0].start(2, chunk, 5000, 0, send));
	rooms[0].clear();
});
