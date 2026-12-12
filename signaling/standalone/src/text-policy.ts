export const DEFAULT_PLAYER_NAME = "Player";
export const MAX_NAME_LEN = 16;
export const MAX_ENTITY_NAME_LEN = 32;

export const BUILTIN_CUSTOM_WORDS = ["weenie", "nettai", "bigfarts"];

const INVISIBLE_RE = /[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g;
const COMBINING_RE = /\p{Mn}/gu;
const SEPARATOR_RE = /[\s\-_.,:;!?/\\|~`'"^*+=()[\]{}<>·•・。，、！？：；（）【】《》]+/g;

const LEET_MAP: Record<string, string> = {
	"0": "o",
	"1": "i",
	"3": "e",
	"4": "a",
	"5": "s",
	"7": "t",
	"@": "a",
	"$": "s",
};

/** Strip control / zero-width / BiDi chars, trim, and clamp to `maxLen` Unicode scalar values. */
export function cleanDisplayText(raw: string, maxLen = MAX_NAME_LEN): string {
	const cleaned = raw.replace(INVISIBLE_RE, "").trim();
	const chars = Array.from(cleaned);
	return chars.slice(0, maxLen).join("").trim();
}

/** Normalize text into a compact ASCII/Unicode-folded string for custom blocklist matching. */
export function normalizeCompact(raw: string): string {
	const nfkc = raw
		.normalize("NFKC")
		.replace(INVISIBLE_RE, "")
		.replace(COMBINING_RE, "")
		.toLowerCase();
	const stripped = nfkc.replace(SEPARATOR_RE, "");
	let out = "";
	for (const ch of stripped) {
		out += LEET_MAP[ch] ?? ch;
	}
	return out;
}
