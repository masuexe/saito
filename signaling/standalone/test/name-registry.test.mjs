import assert from "node:assert/strict";
import test from "node:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import http from "node:http";
import { once } from "node:events";
import { execFileSync } from "node:child_process";
import { NameModerator } from "../dist/moderation.js";
import { canonicalizeRecoveryCode, NameRegistry, normalizeNameKey } from "../dist/name-registry.js";

const TOKEN_A = "SAITO-2345-6789-ABCD-EFGH";
const TOKEN_B = "SAITO-JKLM-NPQR-STUV-WXYZ";
const TOKEN_C = "SAITO-9999-AAAA-BBBB-CCCC";

function makeTempDb(t) {
	const dir = fs.mkdtempSync(path.join(os.tmpdir(), "saito-names-"));
	t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
	return path.join(dir, "names.sqlite");
}

async function start(t, options = {}) {
	let clockMs = options.startMs ?? Date.UTC(2026, 11, 15, 0, 0, 0);
	const dbPath = options.dbPath ?? makeTempDb(t);
	const moderator = new NameModerator({
		rateLimitPerMinute: 100,
		tmsRegion: "ap-guangzhou",
		tmsDailyLimit: 0,
		tmsFailClosed: false,
		requireCloud: false,
	});
	const registry = new NameRegistry(
		{
			dbPath,
			ttlDays: options.ttlDays ?? 90,
			claimLimitPerHour: options.claimLimitPerHour ?? 30,
			restoreLimitPerMinute: options.restoreLimitPerMinute ?? 15,
			now: () => clockMs,
		},
		moderator,
	);
	const server = http.createServer((req, res) => {
		void registry.handleHttp(req, res, new URL(req.url, "http://localhost"), "127.0.0.1");
	});
	server.listen(0, "127.0.0.1");
	await once(server, "listening");
	const base = `http://127.0.0.1:${server.address().port}`;
	const close = () => {
		if (server.listening) server.close();
		registry.close();
	};
	t.after(close);
	const post = async (endpoint, body) => {
		const res = await fetch(`${base}/api/name/${endpoint}`, {
			method: "POST",
			headers: { "Content-Type": "application/json" },
			body: JSON.stringify(body),
		});
		return { status: res.status, json: await res.json() };
	};
	return {
		dbPath,
		registry,
		post,
		advanceDays: (days) => {
			clockMs += days * 86400 * 1000;
		},
		close,
	};
}

test("canonicalization & strict case-insensitive normalization prevent lookalikes", () => {
	assert.equal(canonicalizeRecoveryCode("saito 2345-6789 abcd efgh"), TOKEN_A);
	assert.equal(canonicalizeRecoveryCode("23456789abcdefgh"), TOKEN_A);
	assert.equal(canonicalizeRecoveryCode("SAITO-0000-1111-IIII-OOOO"), undefined);
	assert.equal(canonicalizeRecoveryCode("short"), undefined);

	assert.equal(normalizeNameKey("OrigamiK"), "origamik");
	assert.equal(normalizeNameKey("origamiK"), "origamik");
	assert.equal(normalizeNameKey("ＦＭＥ-514"), "fme-514");
	assert.equal(normalizeNameKey("FME-514"), "fme-514");
	assert.equal(normalizeNameKey("FME   514"), "fme 514");
	assert.equal(normalizeNameKey("OrigamiK\u0336"), "origamik");
	assert.equal(normalizeNameKey("ガッツマン"), "ガッツマン");
	assert.notEqual(normalizeNameKey("ガッツマン"), normalizeNameKey("カッツマン"));
});

test("claim enforces strict case-insensitive uniqueness and atomically releases old name on rename", async (t) => {
	const s = await start(t);

	// A claims FME-514.
	let r = await s.post("claim", { name: "FME-514", token: TOKEN_A });
	assert.equal(r.status, 200);
	assert.deepEqual(r.json, { ok: true, allowed: true, name: "FME-514", claimed: true, synced: false });

	// B cannot claim exact or case/fullwidth variant.
	for (const spoof of ["FME-514", "fme-514", "Fme-514", "ＦＭＥ-514"]) {
		r = await s.post("claim", { name: spoof, token: TOKEN_B });
		assert.equal(r.status, 200);
		assert.equal(r.json.allowed, false);
		assert.equal(r.json.reason, "taken", `expected taken for ${spoof}`);
	}

	// A CAN change their own casing.
	r = await s.post("claim", { name: "fme-514", token: TOKEN_A });
	assert.equal(r.status, 200);
	assert.deepEqual(r.json, { ok: true, allowed: true, name: "fme-514", claimed: false, synced: false });

	// A renames to FME-114 -> FME-514 is atomically freed for B.
	r = await s.post("claim", { name: "FME-114", token: TOKEN_A });
	assert.equal(r.status, 200);
	assert.equal(r.json.allowed, true);

	r = await s.post("claim", { name: "FME-514", token: TOKEN_B });
	assert.equal(r.status, 200);
	assert.deepEqual(r.json, { ok: true, allowed: true, name: "FME-514", claimed: true, synced: false });

	// Switching back to default Player releases A's name and Player is never reserved.
	r = await s.post("claim", { name: "Player", token: TOKEN_A });
	assert.equal(r.status, 200);
	assert.equal(r.json.name, "Player");
	assert.equal(r.json.released, true);

	// C can now claim FME-114, and anyone can use Player.
	r = await s.post("claim", { name: "FME-114", token: TOKEN_C });
	assert.equal(r.json.allowed, true);
	r = await s.post("verify", { name: "Player", token: TOKEN_A });
	assert.equal(r.json.allowed, true);
});

test("verify auto-claims unclaimed legacy names, refreshes TTL, and blocks impersonation", async (t) => {
	const s = await start(t);

	// First verify auto-claims.
	let r = await s.post("verify", { name: "OrigamiK", token: TOKEN_A });
	assert.equal(r.json.allowed, true);
	assert.equal(r.json.claimed, true);

	// B trying to play with OrigamiK (e.g. edited settings.toml) is blocked.
	r = await s.post("verify", { name: "origamiK", token: TOKEN_B });
	assert.equal(r.json.allowed, false);
	assert.equal(r.json.reason, "taken");

	// Advance 60 days and verify -> refreshes TTL so it survives past day 90.
	s.advanceDays(60);
	r = await s.post("verify", { name: "OrigamiK", token: TOKEN_A });
	assert.equal(r.json.allowed, true);
	assert.equal(r.json.claimed, false);

	s.advanceDays(60); // 120 days since claim, only 60 since last_seen -> still A's!
	r = await s.post("claim", { name: "OrigamiK", token: TOKEN_B });
	assert.equal(r.json.allowed, false);
	assert.equal(r.json.reason, "taken");

	// Advance 31 more days -> 91 days inactive -> expires and B can claim it.
	s.advanceDays(31);
	r = await s.post("claim", { name: "OrigamiK", token: TOKEN_B });
	assert.equal(r.json.allowed, true);
	assert.equal(r.json.claimed, true);
});

test("restore and rotate support multi-device recovery and leaked-code revocation", async (t) => {
	const s = await start(t);

	await s.post("claim", { name: "MegaMan", token: TOKEN_A });

	// Restore on another device returns exact display_name.
	let r = await s.post("restore", { token: TOKEN_A.toLowerCase() });
	assert.equal(r.status, 200);
	assert.deepEqual(r.json, { ok: true, name: "MegaMan" });

	// Unknown token returns not-found.
	r = await s.post("restore", { token: TOKEN_B });
	assert.equal(r.json.ok, false);
	assert.equal(r.json.reason, "not-found");

	// Rotate TOKEN_A -> TOKEN_C.
	r = await s.post("rotate", { oldToken: TOKEN_A, newToken: TOKEN_C });
	assert.equal(r.status, 200);
	assert.deepEqual(r.json, { ok: true, name: "MegaMan" });

	// Old token is immediately invalidated.
	r = await s.post("restore", { token: TOKEN_A });
	assert.equal(r.json.ok, false);
	r = await s.post("verify", { name: "MegaMan", token: TOKEN_A });
	assert.equal(r.json.allowed, false);
	assert.equal(r.json.reason, "taken");

	// New token owns MegaMan and can rename or release.
	r = await s.post("restore", { token: TOKEN_C });
	assert.deepEqual(r.json, { ok: true, name: "MegaMan" });
	r = await s.post("release", { token: TOKEN_C });
	assert.deepEqual(r.json, { ok: true, released: true });
	r = await s.post("restore", { token: TOKEN_C });
	assert.equal(r.json.ok, false);
});

test("moderation blocklist still runs before claiming and admin CLI can release", async (t) => {
	const s = await start(t);
	let r = await s.post("claim", { name: "nettai", token: TOKEN_A });
	assert.equal(r.json.allowed, false);
	assert.equal(r.json.reason, "blocked");

	r = await s.post("claim", { name: "LanHikari", token: TOKEN_A });
	assert.equal(r.json.allowed, true);

	const out = execFileSync(process.execPath, ["dist/manage-names.js", "release", "lanhikari", s.dbPath], { encoding: "utf8" });
	assert.match(out, /Released/);

	r = await s.post("claim", { name: "LanHikari", token: TOKEN_B });
	assert.equal(r.json.allowed, true);
});

test("stale second device verify syncs to current registered name instead of renaming, and conditional release ignores stale name", async (t) => {
	const s = await start(t);

	// Device 1 claims FME-514 then renames to FME-114.
	await s.post("claim", { name: "FME-514", token: TOKEN_A });
	await s.post("claim", { name: "FME-114", token: TOKEN_A });

	// Stale Device 2 still has FME-514 locally and calls verify: must NOT clobber FME-114 back to FME-514!
	let r = await s.post("verify", { name: "FME-514", token: TOKEN_A });
	assert.equal(r.status, 200);
	assert.deepEqual(r.json, { ok: true, allowed: true, name: "FME-114", claimed: false, synced: true });

	// FME-114 is still owned by A, and FME-514 stays free for B.
	r = await s.post("claim", { name: "FME-114", token: TOKEN_B });
	assert.equal(r.json.reason, "taken");
	r = await s.post("claim", { name: "FME-514", token: TOKEN_B });
	assert.equal(r.json.allowed, true);

	// Conditional release with stale name must NOT delete A's FME-114.
	r = await s.post("release", { token: TOKEN_A, name: "FME-514" });
	assert.deepEqual(r.json, { ok: true, released: false });
	r = await s.post("restore", { token: TOKEN_A });
	assert.deepEqual(r.json, { ok: true, name: "FME-114" });

	// Conditional release with matching name deletes it cleanly.
	r = await s.post("release", { token: TOKEN_A, name: "fme-114" });
	assert.deepEqual(r.json, { ok: true, released: true });
	r = await s.post("restore", { token: TOKEN_A });
	assert.equal(r.json.ok, false);
});

test("disabled registry returns 501 and failed DB init isolates error with 503", async (t) => {
	const disabled = await start(t, { dbPath: "off" });
	assert.equal(disabled.registry.isEnabled(), false);
	let r = await disabled.post("claim", { name: "TestUser", token: TOKEN_A });
	assert.equal(r.status, 501);
	assert.equal(r.json.reason, "unsupported");

	// Point dbPath inside a regular file so mkdirSync fails: constructor must not throw, and requests fail closed with 503.
	const blocker = path.join(path.dirname(makeTempDb(t)), "not-a-dir");
	fs.writeFileSync(blocker, "x");
	const broken = await start(t, { dbPath: path.join(blocker, "names.sqlite") });
	assert.equal(broken.registry.isEnabled(), false);
	r = await broken.post("claim", { name: "TestUser", token: TOKEN_A });
	assert.equal(r.status, 503);
	assert.equal(r.json.reason, "unavailable");
});
