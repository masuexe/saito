import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { NameModerator, type ModerationConfig } from "../standalone/src/moderation.ts";
import { extractReplayInfoText, rewriteReplayInfoText } from "../standalone/src/replay-sanitize.ts";

function makeConfig(overrides: Partial<ModerationConfig> = {}): ModerationConfig {
	return {
		extraWords: ["forbidden"],
		rateLimitPerMinute: 15,
		tmsRegion: "ap-guangzhou",
		tmsDailyLimit: 2000,
		tmsFailClosed: true,
		requireCloud: false,
		...overrides,
	};
}

function encodeLeb128(n: number): Uint8Array {
	const out: number[] = [];
	let v = n >>> 0;
	do {
		let byte = v & 0x7f;
		v >>>= 7;
		if (v !== 0) byte |= 0x80;
		out.push(byte);
	} while (v !== 0);
	return Uint8Array.from(out);
}

function encodeStr(s: string): Uint8Array {
	const utf8 = Buffer.from(s, "utf8");
	return Buffer.concat([encodeLeb128(utf8.length), utf8]);
}

function encodeSection(tag: string, body: Uint8Array): Buffer {
	const header = Buffer.alloc(8);
	header.write(tag, 0, 4, "ascii");
	header.writeUInt32LE(body.length, 4);
	return Buffer.concat([header, body]);
}

interface ReplayFixtureOpts {
	shedBody?: Buffer;
	prefix?: Buffer;
	names: [string, string];
	presentation?: string;
	ruleset?: string;
	sinfTrailing?: Buffer;
	smtcBody?: Buffer;
	stckTail?: Buffer;
}

function buildReplayBuffer(opts: ReplayFixtureOpts): {
	bytes: Buffer;
	shedSection: Buffer;
	prefix: Buffer;
	afterSinf: Buffer;
} {
	const magicAndLayout = Buffer.from([0x53, 0x54, 0x52, 0x50, 0x53]);
	const shedBody =
		opts.shedBody ??
		Buffer.concat([
			encodeStr("0.4.0"),
			encodeStr("exe6"),
			Buffer.from([1, 2, 3, 4, 5, 6, 7, 8]),
			Buffer.from([9, 10, 11, 12, 13, 14, 15, 16]),
		]);
	const shedSection = encodeSection("SHED", shedBody);

	const prefix = opts.prefix ?? Buffer.from([0x78, 0x56, 0x34, 0x12, 0, 0, 0, 0, 0, 1, 1]);
	assert.equal(prefix.length, 11);

	const sinfParts: Uint8Array[] = [prefix, encodeStr(opts.names[0]), encodeStr(opts.names[1])];
	if (opts.presentation !== undefined || opts.ruleset !== undefined) {
		sinfParts.push(encodeStr(opts.presentation ?? ""));
	}
	if (opts.ruleset !== undefined) {
		sinfParts.push(encodeStr(opts.ruleset));
	}
	if (opts.sinfTrailing) {
		sinfParts.push(opts.sinfTrailing);
	}
	const sinfSection = encodeSection("SINF", Buffer.concat(sinfParts));

	const smtcSection = encodeSection("SMTC", opts.smtcBody ?? Buffer.from([0xde, 0xad, 0xbe, 0xef, 0x01, 0x02]));
	const stckTail = opts.stckTail ?? Buffer.from([0x53, 0x54, 0x43, 0x4b, 0x01, 0x05, 0x00]);
	const afterSinf = Buffer.concat([smtcSection, stckTail]);

	return {
		bytes: Buffer.concat([magicAndLayout, shedSection, sinfSection, afterSinf]),
		shedSection,
		prefix,
		afterSinf,
	};
}

async function withMockFetch(
	handler: (url: string | URL | Request, init?: RequestInit) => Promise<Response>,
	fn: () => Promise<void>,
): Promise<void> {
	const original = globalThis.fetch;
	globalThis.fetch = handler as typeof globalThis.fetch;
	try {
		await fn();
	} finally {
		globalThis.fetch = original;
	}
}

test("sanitizeSync masks uncached text when cloud is enabled or required and passes cached/default/allowlisted text", async () => {
	const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "saito-mod-test-"));
	const blocklistPath = path.join(tmpDir, "blocklist.txt");
	fs.writeFileSync(blocklistPath, "forbidden\nallow:allowed\n", "utf8");

	try {
		const cloudMod = new NameModerator(
			makeConfig({
				blocklistFile: blocklistPath,
				tmsSecretId: "test-id",
				tmsSecretKey: "test-key",
			}),
		);

		// Uncached non-default text is masked until cloud verification approves it.
		assert.equal(cloudMod.sanitizeSync("Alice"), "Player");
		assert.equal(cloudMod.sanitizeSync("MyRules", 64, "Custom"), "Custom");

		// Empty, default "Player", and allowlisted words pass immediately.
		assert.equal(cloudMod.sanitizeSync(""), "");
		assert.equal(cloudMod.sanitizeSync("Player"), "Player");
		assert.equal(cloudMod.sanitizeSync("player"), "player");
		assert.equal(cloudMod.sanitizeSync("allowed"), "allowed");

		// Locally blocked words (including leet/separator variants) are masked immediately.
		assert.equal(cloudMod.sanitizeSync("forbidden"), "Player");
		assert.equal(cloudMod.sanitizeSync("f0rb-1dd3n"), "Player");

		// After async cloud verification caches verdicts, sanitizeSync reflects them immediately.
		let fetchCalls = 0;
		await withMockFetch(
			async (_url, init) => {
				fetchCalls++;
				const body = JSON.parse(String(init?.body ?? "{}")) as { Content?: string };
				const decoded = Buffer.from(body.Content ?? "", "base64").toString("utf8");
				const suggestion = decoded === "Bob" ? "Block" : "Pass";
				return new Response(JSON.stringify({ Response: { Suggestion: suggestion, Label: "Normal" } }), {
					status: 200,
					headers: { "Content-Type": "application/json" },
				});
			},
			async () => {
				assert.equal(await cloudMod.moderatePublicName("Alice", "127.0.0.1"), "Alice");
				assert.equal(await cloudMod.moderatePublicName("Bob", "127.0.0.1"), "Player");
				assert.equal(await cloudMod.moderatePublicRules("MyRules", "127.0.0.1"), "MyRules");
			},
		);

		assert.equal(fetchCalls, 3);
		assert.equal(cloudMod.sanitizeSync("Alice"), "Alice");
		assert.equal(cloudMod.sanitizeSync("Bob"), "Player");
		assert.equal(cloudMod.sanitizeSync("MyRules", 64, "Custom"), "MyRules");

		// requireCloud without credentials also masks uncached text synchronously.
		const requireOnly = new NameModerator(makeConfig({ requireCloud: true }));
		assert.equal(requireOnly.sanitizeSync("Alice"), "Player");
		assert.equal(requireOnly.sanitizeSync("MyRules", 64, "Custom"), "Custom");
		assert.equal(requireOnly.sanitizeSync("Player"), "Player");
		assert.equal(requireOnly.sanitizeSync(""), "");

		// Local-only mode (no cloud credentials and requireCloud=false) passes non-blocked text.
		const localOnly = new NameModerator(makeConfig({ requireCloud: false }));
		assert.equal(localOnly.sanitizeSync("Alice"), "Alice");
		assert.equal(localOnly.sanitizeSync("forbidden"), "Player");
	} finally {
		fs.rmSync(tmpDir, { recursive: true, force: true });
	}
});

test("moderatePublicName and moderatePublicRules fail closed when requireCloud is true or TMS fails closed", async () => {
	const requireOnly = new NameModerator(makeConfig({ requireCloud: true }));
	assert.equal(await requireOnly.moderatePublicName("Alice", "127.0.0.1"), "Player");
	assert.equal(await requireOnly.moderatePublicRules("MyRules", "127.0.0.1"), "Custom");
	assert.equal(await requireOnly.moderatePublicName("", "127.0.0.1"), "");
	assert.equal(await requireOnly.moderatePublicRules("", "127.0.0.1"), "");

	// Cloud configured with tmsFailClosed=true fails closed on HTTP error and daily quota exhaustion.
	const failClosedMod = new NameModerator(
		makeConfig({
			tmsSecretId: "test-id",
			tmsSecretKey: "test-key",
			tmsFailClosed: true,
			tmsDailyLimit: 2,
		}),
	);

	await withMockFetch(
		async () => new Response("upstream error", { status: 500 }),
		async () => {
			assert.equal(await failClosedMod.moderatePublicName("Alice", "127.0.0.1"), "Player");
			assert.equal(await failClosedMod.moderatePublicRules("MyRules", "127.0.0.1"), "Custom");
			// Daily quota (2) is now exhausted; third call also fails closed.
			assert.equal(await failClosedMod.moderatePublicName("Charlie", "127.0.0.1"), "Player");
		},
	);

	// Cloud configured with tmsFailClosed=false and requireCloud=false falls back to local blocklist.
	const failOpenMod = new NameModerator(
		makeConfig({
			tmsSecretId: "test-id",
			tmsSecretKey: "test-key",
			tmsFailClosed: false,
			requireCloud: false,
		}),
	);

	await withMockFetch(
		async () => new Response("upstream error", { status: 500 }),
		async () => {
			assert.equal(await failOpenMod.moderatePublicName("Alice", "127.0.0.1"), "Alice");
			assert.equal(await failOpenMod.moderatePublicName("forbidden", "127.0.0.1"), "Player");
			assert.equal(await failOpenMod.moderatePublicRules("MyRules", "127.0.0.1"), "MyRules");
			assert.equal(await failOpenMod.moderatePublicRules("forbidden rules", "127.0.0.1"), "Custom");
		},
	);
});

test("extractReplayInfoText and rewriteReplayInfoText round-trip SINF without presentation/ruleset", () => {
	const fixture = buildReplayBuffer({
		names: ["Alice", "Bob"],
	});

	assert.deepEqual(extractReplayInfoText(fixture.bytes), {
		names: ["Alice", "Bob"],
		ruleset: "",
	});

	const rewritten = rewriteReplayInfoText(fixture.bytes, {
		names: ["Player", "Bob"],
	});

	assert.deepEqual(extractReplayInfoText(rewritten), {
		names: ["Player", "Bob"],
		ruleset: "",
	});

	// Verify header + SHED and everything after SINF are preserved verbatim, and SINF u32 length is exact.
	const sinfOffset = 5 + fixture.shedSection.length;
	assert.deepEqual(Buffer.from(rewritten.subarray(0, sinfOffset)), fixture.bytes.subarray(0, sinfOffset));
	const newSinfLen = Buffer.from(rewritten).readUInt32LE(sinfOffset + 4);
	const expectedSinfBody = Buffer.concat([fixture.prefix, encodeStr("Player"), encodeStr("Bob")]);
	assert.equal(newSinfLen, expectedSinfBody.length);
	assert.deepEqual(Buffer.from(rewritten.subarray(sinfOffset + 8, sinfOffset + 8 + newSinfLen)), expectedSinfBody);
	assert.deepEqual(Buffer.from(rewritten.subarray(sinfOffset + 8 + newSinfLen)), fixture.afterSinf);
});

test("extractReplayInfoText and rewriteReplayInfoText handle UTF-8, LEB128 lengths > 127, presentation, ruleset, and trailing bytes", () => {
	const longPresentation = "P".repeat(200);
	const longName = "星光玩家".repeat(12); // 144 UTF-8 bytes (> 127, 2-byte LEB128)
	const trailing = Buffer.from([0xaa, 0xbb, 0xcc]);
	const fixture = buildReplayBuffer({
		names: [longName, "対戦相手"],
		presentation: longPresentation,
		ruleset: "TourneyRules",
		sinfTrailing: trailing,
	});

	assert.deepEqual(extractReplayInfoText(fixture.bytes), {
		names: [longName, "対戦相手"],
		ruleset: "TourneyRules",
	});

	const rewritten = rewriteReplayInfoText(fixture.bytes, {
		names: ["Player", "新名前"],
		ruleset: "Custom",
	});

	assert.deepEqual(extractReplayInfoText(rewritten), {
		names: ["Player", "新名前"],
		ruleset: "Custom",
	});

	const sinfOffset = 5 + fixture.shedSection.length;
	const newSinfLen = Buffer.from(rewritten).readUInt32LE(sinfOffset + 4);
	const expectedSinfBody = Buffer.concat([
		fixture.prefix,
		encodeStr("Player"),
		encodeStr("新名前"),
		encodeStr(longPresentation),
		encodeStr("Custom"),
		trailing,
	]);
	assert.equal(newSinfLen, expectedSinfBody.length);
	assert.deepEqual(Buffer.from(rewritten.subarray(sinfOffset + 8, sinfOffset + 8 + newSinfLen)), expectedSinfBody);
	assert.deepEqual(Buffer.from(rewritten.subarray(sinfOffset + 8 + newSinfLen)), fixture.afterSinf);

	// Adding a ruleset to a replay that only had presentation preserves presentation and appends ruleset.
	const presOnly = buildReplayBuffer({
		names: ["Alice", "Bob"],
		presentation: "layer-v1",
	});
	const withRules = rewriteReplayInfoText(presOnly.bytes, {
		names: ["Alice", "Bob"],
		ruleset: "MyRules",
	});
	assert.deepEqual(extractReplayInfoText(withRules), {
		names: ["Alice", "Bob"],
		ruleset: "MyRules",
	});
	const presSinfOffset = 5 + presOnly.shedSection.length;
	const presSinfLen = Buffer.from(withRules).readUInt32LE(presSinfOffset + 4);
	assert.deepEqual(
		Buffer.from(withRules.subarray(presSinfOffset + 8, presSinfOffset + 8 + presSinfLen)),
		Buffer.concat([presOnly.prefix, encodeStr("Alice"), encodeStr("Bob"), encodeStr("layer-v1"), encodeStr("MyRules")]),
	);
});

test("extractReplayInfoText returns null and rewriteReplayInfoText throws on malformed or truncated buffers", () => {
	const valid = buildReplayBuffer({ names: ["Alice", "Bob"], presentation: "", ruleset: "MyRules" }).bytes;

	const badMagic = Buffer.from(valid);
	badMagic.write("XXXX", 0, 4, "ascii");

	const badLayout = Buffer.from(valid);
	badLayout[4] = 0x54;

	const truncatedHeader = valid.subarray(0, 4);
	const truncatedShed = valid.subarray(0, 12);

	const wrongSecondTag = Buffer.concat([
		Buffer.from([0x53, 0x54, 0x52, 0x50, 0x53]),
		encodeSection("SHED", Buffer.from([1, 2])),
		encodeSection("SMTC", Buffer.from([3, 4])),
	]);

	const shortSinf = Buffer.concat([
		Buffer.from([0x53, 0x54, 0x52, 0x50, 0x53]),
		encodeSection("SHED", Buffer.from([1, 2])),
		encodeSection("SINF", Buffer.from([1, 2, 3, 4, 5])),
	]);

	const truncatedStringInSinf = Buffer.concat([
		Buffer.from([0x53, 0x54, 0x52, 0x50, 0x53]),
		encodeSection("SHED", Buffer.from([1, 2])),
		encodeSection("SINF", Buffer.concat([Buffer.alloc(11), Buffer.from([0x0a, 0x41, 0x42])])),
	]);

	const invalidUtf8InSinf = Buffer.concat([
		Buffer.from([0x53, 0x54, 0x52, 0x50, 0x53]),
		encodeSection("SHED", Buffer.from([1, 2])),
		encodeSection("SINF", Buffer.concat([Buffer.alloc(11), Buffer.from([0x02, 0xff, 0xfe, 0x00])])),
	]);

	for (const bad of [
		badMagic,
		badLayout,
		truncatedHeader,
		truncatedShed,
		wrongSecondTag,
		shortSinf,
		truncatedStringInSinf,
		invalidUtf8InSinf,
	]) {
		assert.equal(extractReplayInfoText(bad), null);
		assert.throws(() => rewriteReplayInfoText(bad, { names: ["Player", "Player"] }), Error);
	}
});
