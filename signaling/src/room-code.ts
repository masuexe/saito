/** Protocol validation alphabet (31 chars, excluding 0, O, 1, I, L). */
export const ROOM_CODE_ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";

export const ROOM_CODE_LENGTH = 6;

/** Safe consonant subset for newly generated codes (18 chars). */
export const ROOM_CODE_LETTERS = "CDFGHJKMNPQRSTVWXZ";

/** Safe digit subset for newly generated codes (4 chars). */
export const ROOM_CODE_DIGITS = "2679";

export type RandomBytesSource = (size: number) => Uint8Array;

const LETTER_LIMIT = 252;
const RANDOM_CHUNK_BYTES = 16;

const defaultRandomBytes: RandomBytesSource = (size) =>
	globalThis.crypto.getRandomValues(new Uint8Array(size));

/**
 * Generate a 6-character invite room code alternating between safe consonants
 * and safe digits (`LDLDLD` or `DLDLDL`, chosen uniformly at random).
 */
export function generateRoomCode(randomBytes: RandomBytesSource = defaultRandomBytes): string {
	let buf: Uint8Array = new Uint8Array(0);
	let pos = 0;
	const nextByte = (): number => {
		if (pos >= buf.length) {
			buf = randomBytes(RANDOM_CHUNK_BYTES);
			if (buf.length === 0) {
				throw new Error("randomBytes returned an empty buffer");
			}
			pos = 0;
		}
		return buf[pos++];
	};

	const startsWithDigit = (nextByte() & 1) === 1;
	let code = "";
	for (let i = 0; i < ROOM_CODE_LENGTH; i++) {
		const pickDigit = startsWithDigit ? i % 2 === 0 : i % 2 === 1;
		if (pickDigit) {
			code += ROOM_CODE_DIGITS[nextByte() & 3];
		} else {
			let b = nextByte();
			while (b >= LETTER_LIMIT) {
				b = nextByte();
			}
			code += ROOM_CODE_LETTERS[b % ROOM_CODE_LETTERS.length];
		}
	}
	return code;
}
