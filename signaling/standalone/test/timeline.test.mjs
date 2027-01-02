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

test("cards follow the released batch across paced stalls, rematches and room reuse", () => {
	const timeline = new Timeline();
	const messages = [];
	const send = payload => messages.push(JSON.parse(payload));
	const first = { hp: [500, 120], round: 2, score: [1, 0] };
	const final = { hp: [400, 0], round: 2, score: [2, 0] };
	const next = { hp: [600, 600], round: 1, score: [0, 0] };
	timeline.start(1, "YQ==", 5000, 0, send, "A");
	timeline.append(0, 1, "AA==", 0, send, first);
	timeline.flush(5000, send);
	assert.equal(timeline.card("A"), undefined);
	timeline.flush(5020, send);
	assert.deepEqual(timeline.card("A"), first);
	timeline.append(1, 1, "AQ==", 6000, send, final);
	timeline.start(2, "Yg==", 5000, 6100, send, "A");
	timeline.append(0, 1, "AA==", 6100, send, next);
	timeline.flush(8999, send);
	assert.deepEqual(timeline.card("A"), first);
	timeline.flush(9000, send);
	assert.deepEqual(timeline.card("A"), final);
	assert.equal(timeline.card("B"), undefined);
	assert.equal(messages.at(-1).type, "ticks");
	assert.ok(!messages.some(m => m.card));
	assert.ok(!timeline.snapshot().chunks.some(c => c.card));
	timeline.flush(11100, send);
	assert.equal(timeline.card("A"), undefined);
	timeline.flush(11120, send);
	assert.deepEqual(timeline.card("A"), next);
	timeline.clear();
	assert.equal(timeline.card("A"), undefined);
});

test("frequent HP changes do not consume replay history space after release", () => {
	const timeline = new Timeline();
	const send = () => {};
	timeline.start(1, "YQ==", 0, 0, send);
	for (let i = 0; i < 10000; i++) {
		assert.ok(timeline.append(i, 1, "AA==", i, send, { hp: [10000 - i, 500] }));
	}
	assert.deepEqual(timeline.card(""), { hp: [1, 500] });
	timeline.clear();
});
