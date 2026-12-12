/**
 * Pure binary parser and rewriter for the `SINF` metadata section of `.saitorep` files.
 *
 * Matches the layout written by `crates/saito-replay/src/lib.rs`:
 *   Header: "STRP" (4 bytes) + layout byte (0x53)
 *   Section 1: "SHED" + u32le length + body
 *   Section 2: "SINF" + u32le length + body:
 *     - Fixed 11-byte prefix: when (u64le), side (u8), kind (u8), open_setups (u8)
 *     - names[0] (LEB128 length + UTF-8)
 *     - names[1] (LEB128 length + UTF-8)
 *     - optional presentation (LEB128 length + UTF-8)
 *     - optional ruleset (LEB128 length + UTF-8)
 *     - any trailing bytes preserved verbatim
 *   Remaining sections ("SMTC", "STCK", ...) preserved verbatim.
 */

const MAGIC = new Uint8Array([0x53, 0x54, 0x52, 0x50]); // "STRP"
const LAYOUT = 0x53;
const TAG_HEAD = new Uint8Array([0x53, 0x48, 0x45, 0x44]); // "SHED"
const TAG_INFO = new Uint8Array([0x53, 0x49, 0x4e, 0x46]); // "SINF"
const SINF_FIXED_PREFIX_LEN = 11;
const MAX_U32 = 0xffffffff;

const utf8Encoder = new TextEncoder();
const utf8Decoder = new TextDecoder("utf-8", { fatal: true });

export interface ReplayInfoText {
	names: [string, string];
	ruleset: string;
}

interface ParsedSinf {
	sinfOffset: number;
	sinfEnd: number;
	prefix: Uint8Array;
	names: [string, string];
	hasPresentation: boolean;
	presentation: string;
	hasRuleset: boolean;
	ruleset: string;
	trailing: Uint8Array;
}

function matchTag(bytes: Uint8Array, offset: number, tag: Uint8Array): boolean {
	if (offset + tag.length > bytes.length) return false;
	for (let i = 0; i < tag.length; i++) {
		if (bytes[offset + i] !== tag[i]) return false;
	}
	return true;
}

function readU32LE(bytes: Uint8Array, offset: number): number {
	return (
		(bytes[offset] |
			(bytes[offset + 1] << 8) |
			(bytes[offset + 2] << 16) |
			(bytes[offset + 3] << 24)) >>>
		0
	);
}

function writeU32LE(target: Uint8Array, offset: number, value: number): void {
	target[offset] = value & 0xff;
	target[offset + 1] = (value >>> 8) & 0xff;
	target[offset + 2] = (value >>> 16) & 0xff;
	target[offset + 3] = (value >>> 24) & 0xff;
}

function decodeLeb128(bytes: Uint8Array, offset: number, end: number): { value: number; next: number } | null {
	let value = 0;
	let shift = 0;
	let pos = offset;
	while (true) {
		if (pos >= end || shift > 28) return null;
		const b = bytes[pos++];
		value += (b & 0x7f) * 2 ** shift;
		if ((b & 0x80) === 0) {
			return { value, next: pos };
		}
		shift += 7;
	}
}

function encodeLeb128(n: number): Uint8Array {
	if (!Number.isInteger(n) || n < 0 || n > MAX_U32) {
		throw new Error(`LEB128 length out of bounds: ${n}`);
	}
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

function decodeString(bytes: Uint8Array, offset: number, end: number): { value: string; next: number } | null {
	const lenRes = decodeLeb128(bytes, offset, end);
	if (!lenRes) return null;
	const strStart = lenRes.next;
	const strEnd = strStart + lenRes.value;
	if (strEnd > end) return null;
	try {
		const value = utf8Decoder.decode(bytes.subarray(strStart, strEnd));
		return { value, next: strEnd };
	} catch {
		return null;
	}
}

function encodeString(s: string): Uint8Array {
	const utf8 = utf8Encoder.encode(s);
	const lenBytes = encodeLeb128(utf8.length);
	const out = new Uint8Array(lenBytes.length + utf8.length);
	out.set(lenBytes, 0);
	out.set(utf8, lenBytes.length);
	return out;
}

function parseSinf(bytes: Uint8Array): { parsed: ParsedSinf } | { error: string } {
	if (bytes.length < MAGIC.length + 1) {
		return { error: "replay truncated before magic/layout header" };
	}
	if (!matchTag(bytes, 0, MAGIC)) {
		return { error: "invalid replay magic (expected STRP)" };
	}
	if (bytes[4] !== LAYOUT) {
		return { error: `unsupported replay layout 0x${bytes[4].toString(16)}` };
	}

	const shedOffset = 5;
	if (shedOffset + 8 > bytes.length || !matchTag(bytes, shedOffset, TAG_HEAD)) {
		return { error: "missing or truncated SHED section header" };
	}
	const shedLen = readU32LE(bytes, shedOffset + 4);
	const sinfOffset = shedOffset + 8 + shedLen;
	if (sinfOffset > bytes.length) {
		return { error: "SHED section extends past end of replay" };
	}

	if (sinfOffset + 8 > bytes.length || !matchTag(bytes, sinfOffset, TAG_INFO)) {
		return { error: "missing or truncated SINF section header" };
	}
	const sinfLen = readU32LE(bytes, sinfOffset + 4);
	const sinfBodyStart = sinfOffset + 8;
	const sinfEnd = sinfBodyStart + sinfLen;
	if (sinfEnd > bytes.length) {
		return { error: "SINF section extends past end of replay" };
	}
	if (sinfLen < SINF_FIXED_PREFIX_LEN) {
		return { error: "SINF section shorter than fixed 11-byte prefix" };
	}

	const prefixEnd = sinfBodyStart + SINF_FIXED_PREFIX_LEN;
	const name0 = decodeString(bytes, prefixEnd, sinfEnd);
	if (!name0) {
		return { error: "invalid or truncated SINF player 0 name" };
	}
	const name1 = decodeString(bytes, name0.next, sinfEnd);
	if (!name1) {
		return { error: "invalid or truncated SINF player 1 name" };
	}

	let cursor = name1.next;
	let hasPresentation = false;
	let presentation = "";
	if (cursor < sinfEnd) {
		const pres = decodeString(bytes, cursor, sinfEnd);
		if (!pres) {
			return { error: "invalid or truncated SINF presentation field" };
		}
		hasPresentation = true;
		presentation = pres.value;
		cursor = pres.next;
	}

	let hasRuleset = false;
	let ruleset = "";
	if (cursor < sinfEnd) {
		const rs = decodeString(bytes, cursor, sinfEnd);
		if (!rs) {
			return { error: "invalid or truncated SINF ruleset field" };
		}
		hasRuleset = true;
		ruleset = rs.value;
		cursor = rs.next;
	}

	return {
		parsed: {
			sinfOffset,
			sinfEnd,
			prefix: bytes.subarray(sinfBodyStart, prefixEnd),
			names: [name0.value, name1.value],
			hasPresentation,
			presentation,
			hasRuleset,
			ruleset,
			trailing: bytes.subarray(cursor, sinfEnd),
		},
	};
}

export function extractReplayInfoText(bytes: Uint8Array): ReplayInfoText | null {
	const res = parseSinf(bytes);
	if ("error" in res) return null;
	return {
		names: res.parsed.names,
		ruleset: res.parsed.ruleset,
	};
}

export function rewriteReplayInfoText(
	bytes: Uint8Array,
	next: { names: [string, string]; ruleset?: string },
): Uint8Array {
	const res = parseSinf(bytes);
	if ("error" in res) {
		throw new Error(`Cannot rewrite replay SINF: ${res.error}`);
	}
	const { parsed } = res;

	const shouldWriteRuleset =
		parsed.hasRuleset || (next.ruleset !== undefined && next.ruleset.length > 0);
	const shouldWritePresentation = parsed.hasPresentation || shouldWriteRuleset;

	const sinfParts: Uint8Array[] = [
		parsed.prefix,
		encodeString(next.names[0]),
		encodeString(next.names[1]),
	];
	if (shouldWritePresentation) {
		sinfParts.push(encodeString(parsed.presentation));
	}
	if (shouldWriteRuleset) {
		const rulesetValue = next.ruleset !== undefined ? next.ruleset : parsed.ruleset;
		sinfParts.push(encodeString(rulesetValue));
	}
	if (parsed.trailing.length > 0) {
		sinfParts.push(parsed.trailing);
	}

	let newSinfBodyLen = 0;
	for (const part of sinfParts) {
		newSinfBodyLen += part.length;
	}
	if (newSinfBodyLen > MAX_U32) {
		throw new Error(`Rewritten SINF section exceeds u32 max length (${newSinfBodyLen})`);
	}

	const beforeSinf = bytes.subarray(0, parsed.sinfOffset);
	const afterSinf = bytes.subarray(parsed.sinfEnd);
	const totalLen = beforeSinf.length + 8 + newSinfBodyLen + afterSinf.length;
	const out = new Uint8Array(totalLen);

	let offset = 0;
	out.set(beforeSinf, offset);
	offset += beforeSinf.length;

	out.set(TAG_INFO, offset);
	writeU32LE(out, offset + 4, newSinfBodyLen);
	offset += 8;

	for (const part of sinfParts) {
		out.set(part, offset);
		offset += part.length;
	}

	out.set(afterSinf, offset);
	return out;
}

// Validate the same container boundaries as saito-replay. A readable SINF
// alone does not imply that the recording has a match or playable inputs.
export function inspectReplay(bytes: Buffer) {
	const res = parseSinf(bytes);
	if ("error" in res) return null;
	const { sinfOffset, sinfEnd, prefix, trailing, names, ruleset } = res.parsed;
	if (prefix[8] > 1 || prefix[9] > 1 || prefix[10] > 1 || trailing.length > 1 || trailing[0] > 3) return null;
	const engine = decodeString(bytes, 13, sinfOffset);
	const game = engine && decodeString(bytes, engine.next, sinfOffset);
	if (!engine?.value || !game?.value || game.next + 16 !== sinfOffset) return null;
	if (sinfEnd + 8 > bytes.length || bytes.toString("latin1", sinfEnd, sinfEnd + 4) !== "SMTC") return null;
	const len = readU32LE(bytes, sinfEnd + 4);
	let pos = sinfEnd + 8 + len;
	if (!len || bytes.toString("latin1", pos, pos + 4) !== "STCK") return null;
	pos += 4;
	let ticks = 0;
	let rounds = 1;
	while (pos < bytes.length) {
		const flags = bytes[pos++];
		if (flags & 128 || ((flags & 8) && !(flags & 4)) || ((flags & 16) && !(flags & 8))) return null;
		for (const bit of [1, 2]) {
			if (!(flags & bit)) continue;
			const input = decodeLeb128(bytes, pos, bytes.length);
			if (!input || input.value > MAX_U32) return null;
			pos = input.next;
		}
		if (flags & 32) pos++;
		if (flags & 64) pos++;
		if (flags & 4) pos += 8;
		if (pos > bytes.length || ((flags & 16) && pos !== bytes.length)) return null;
		if ((flags & 8) && pos < bytes.length) rounds++;
		ticks++;
	}
	if (!ticks) return null;
	return {
		names, ruleset, ticks, rounds, game: game.value, engine: engine.value,
		content_hash: bytes.readBigUInt64LE(game.next).toString(16).padStart(16, "0"),
		played_at: Number(bytes.readBigUInt64LE(sinfOffset + 8)),
	};
}
