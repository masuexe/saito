import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
	ROOM_CODE_ALPHABET,
	ROOM_CODE_DIGITS,
	ROOM_CODE_LENGTH,
	ROOM_CODE_LETTERS,
	generateRoomCode,
	type RandomBytesSource,
} from "../src/room-code.ts";

const TEST_DIR = path.dirname(fileURLToPath(import.meta.url));
const PROTOCOL_CODE_RE = /^[A-HJKMNP-Z2-9]{6}$/;

function makeChunkedSource(chunks: number[][]): { source: RandomBytesSource; calls: () => number } {
	let idx = 0;
	const source: RandomBytesSource = (size) => {
		assert.ok(size > 0, "requested byte chunk size must be positive");
		const next = chunks[idx++];
		assert.ok(next, `unexpected randomBytes call #${idx}`);
		return Uint8Array.from(next);
	};
	return { source, calls: () => idx };
}

test("worker and standalone room-code.ts copies are byte-for-byte identical", () => {
	const workerCopy = fs.readFileSync(path.resolve(TEST_DIR, "../src/room-code.ts"));
	const standaloneCopy = fs.readFileSync(path.resolve(TEST_DIR, "../standalone/src/room-code.ts"));
	assert.equal(Buffer.compare(workerCopy, standaloneCopy), 0);
});

test("room code alphabet constants satisfy subset, disjointness, and exclusion invariants", () => {
	assert.equal(ROOM_CODE_LENGTH, 6);
	assert.equal(ROOM_CODE_ALPHABET.length, 31);
	assert.equal(new Set(ROOM_CODE_ALPHABET).size, 31);
	assert.equal(ROOM_CODE_LETTERS.length, 18);
	assert.equal(new Set(ROOM_CODE_LETTERS).size, 18);
	assert.equal(ROOM_CODE_DIGITS.length, 4);
	assert.equal(new Set(ROOM_CODE_DIGITS).size, 4);

	const alphabetSet = new Set(ROOM_CODE_ALPHABET);
	const letterSet = new Set(ROOM_CODE_LETTERS);
	const digitSet = new Set(ROOM_CODE_DIGITS);

	for (const ch of letterSet) {
		assert.ok(alphabetSet.has(ch), `letter ${ch} must be in ROOM_CODE_ALPHABET`);
		assert.ok(!digitSet.has(ch), `letter ${ch} must not overlap ROOM_CODE_DIGITS`);
	}
	for (const ch of digitSet) {
		assert.ok(alphabetSet.has(ch), `digit ${ch} must be in ROOM_CODE_ALPHABET`);
		assert.ok(!letterSet.has(ch), `digit ${ch} must not overlap ROOM_CODE_LETTERS`);
	}

	const excluded = ["A", "E", "I", "L", "O", "U", "Y", "B", "0", "1", "3", "4", "5", "8"];
	for (const ch of excluded) {
		assert.ok(!letterSet.has(ch), `excluded char ${ch} must not appear in ROOM_CODE_LETTERS`);
		assert.ok(!digitSet.has(ch), `excluded char ${ch} must not appear in ROOM_CODE_DIGITS`);
	}
});

test("50,000 generated codes preserve structural invariants and strict alternation", () => {
	const letterSet = new Set(ROOM_CODE_LETTERS);
	const digitSet = new Set(ROOM_CODE_DIGITS);

	for (let i = 0; i < 50_000; i++) {
		const code = generateRoomCode();
		assert.equal(code.length, ROOM_CODE_LENGTH);
		assert.match(code, PROTOCOL_CODE_RE);

		let prevIsLetter: boolean | undefined;
		for (const ch of code) {
			const isLetter = letterSet.has(ch);
			const isDigit = digitSet.has(ch);
			assert.ok(isLetter !== isDigit, `char ${ch} in ${code} must be in either safe letters or safe digits`);
			if (prevIsLetter !== undefined) {
				assert.notEqual(isLetter, prevIsLetter, `code ${code} must strictly alternate letter and digit`);
			}
			prevIsLetter = isLetter;
		}
	}
});

test("50,000 generated codes have balanced layout, letter, and digit distributions", () => {
	const samples = 50_000;
	const letterSet = new Set(ROOM_CODE_LETTERS);
	const letterCounts = new Map<string, number>(Array.from(ROOM_CODE_LETTERS, (ch) => [ch, 0]));
	const digitCounts = new Map<string, number>(Array.from(ROOM_CODE_DIGITS, (ch) => [ch, 0]));
	let startsWithLetter = 0;
	let startsWithDigit = 0;

	for (let i = 0; i < samples; i++) {
		const code = generateRoomCode();
		if (letterSet.has(code[0])) {
			startsWithLetter++;
		} else {
			startsWithDigit++;
		}
		for (const ch of code) {
			if (letterCounts.has(ch)) {
				letterCounts.set(ch, letterCounts.get(ch)! + 1);
			} else {
				digitCounts.set(ch, digitCounts.get(ch)! + 1);
			}
		}
	}

	const letterStartShare = startsWithLetter / samples;
	const digitStartShare = startsWithDigit / samples;
	assert.ok(letterStartShare >= 0.47 && letterStartShare <= 0.53, `LDLDLD share out of range: ${letterStartShare}`);
	assert.ok(digitStartShare >= 0.47 && digitStartShare <= 0.53, `DLDLDL share out of range: ${digitStartShare}`);

	const totalLetters = samples * 3;
	const expectedLetterShare = 1 / ROOM_CODE_LETTERS.length;
	for (const [ch, count] of letterCounts) {
		const share = count / totalLetters;
		assert.ok(
			Math.abs(share - expectedLetterShare) <= expectedLetterShare * 0.1,
			`letter ${ch} share ${share} deviated from ${expectedLetterShare}`,
		);
	}

	const totalDigits = samples * 3;
	const expectedDigitShare = 1 / ROOM_CODE_DIGITS.length;
	for (const [ch, count] of digitCounts) {
		const share = count / totalDigits;
		assert.ok(
			Math.abs(share - expectedDigitShare) <= expectedDigitShare * 0.05,
			`digit ${ch} share ${share} deviated from ${expectedDigitShare}`,
		);
	}
});

test("deterministic rejection sampling and multi-chunk buffer refills work without bias", () => {
	const ldldld = makeChunkedSource([
		[0, 252, 253, 254, 255, 0, 255, 17, 0, 18, 1],
	]);
	assert.equal(generateRoomCode(ldldld.source), "C9Z2C6");
	assert.equal(ldldld.calls(), 1);

	const dldldl = makeChunkedSource([
		[1, 2, 251, 3, 252, 255, 1, 0, 19],
	]);
	assert.equal(generateRoomCode(dldldl.source), "7Z9D2D");
	assert.equal(dldldl.calls(), 1);

	const refill = makeChunkedSource([
		[0, 252, 253],
		[254, 255, 3],
		[1, 254, 4, 2, 255, 5, 0],
	]);
	assert.equal(generateRoomCode(refill.source), "G6H7J2");
	assert.equal(refill.calls(), 3);
});
