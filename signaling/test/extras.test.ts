import assert from "node:assert/strict";
import test from "node:test";
import { extras } from "../src/extras.ts";

test("worker handles all client name gates, including CORS and the local blocklist", async () => {
	const url = new URL("https://worker.example/api/check-name");
	const post = body => extras(new Request(url, { method: "POST", body: JSON.stringify(body) }), url);
	for (const kind of ["name", "build", "ruleset"]) {
		assert.deepEqual(await (await post({ name: "  彩斗  ", kind })).json(), { allowed: true, name: "彩斗" });
		assert.equal((await (await post({ name: "w.e.e.n.i.e", kind })).json()).allowed, false);
	}
	assert.equal((await post({})).status, 400);
	assert.equal((await post({ name: "a".repeat(1025) })).status, 400);
	assert.equal((await extras(new Request(url, { method: "OPTIONS" }), url)).status, 204);
});

test("relay routes preserve upgrades, paths and request bodies, leaving peer signaling local", async () => {
	const origin = "https://relay.example";
	for (const path of ["/api/check-name", "/api/name/claim", "/api/name/verify", "/api/name/release", "/api/name/restore", "/api/name/rotate", "/replays", "/replays/abc", "/spectate/watch/ABC234?v=1&peer=test"]) {
		const url = new URL("https://worker.example" + path);
		const ws = path.startsWith("/spectate/");
		const req = new Request(url, ws ? { headers: { Upgrade: "websocket" } } : { method: "POST", body: "body" });
		const res = await extras(req, url, origin, async upstream => {
			assert.equal(upstream.url, origin + path);
			if (ws) assert.equal(upstream.headers.get("upgrade"), "websocket");
			else assert.equal(await upstream.text(), "body");
			return new Response("forwarded");
		});
		assert.equal(await res.text(), "forwarded");
	}
	const nameNoOrigin = new URL("https://worker.example/api/name/claim");
	assert.equal((await extras(new Request(nameNoOrigin, { method: "POST", body: "{}" }), nameNoOrigin)).status, 501);
	const url = new URL("https://worker.example/rooms");
	assert.equal(extras(new Request(url), url, origin), undefined);
});
