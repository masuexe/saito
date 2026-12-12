import crypto from "node:crypto";

interface IceServer {
	urls: string[];
	username?: string;
	credential?: string;
}

export type Role = "host" | "join";

const TURN_TTL_SECONDS = 4 * 60 * 60;
const TURN_LIMIT_MAX = Number(process.env.TURN_LIMIT_PER_MINUTE ?? "10");
const TURN_LIMIT_WINDOW_MS = 60 * 1000;

export const STUN_URLS = (process.env.STUN_URLS ?? "stun:stun.miwifi.com:3478")
	.split(/[\s,]+/)
	.filter(Boolean);
export const TURN_URLS = (process.env.TURN_URLS ?? "")
	.split(/[\s,]+/)
	.filter(Boolean);
const TURN_SECRET = process.env.TURN_SECRET ?? "";
const rateBuckets = new Map<string, number[]>();

function allowTurn(client: string): boolean {
	if (TURN_LIMIT_MAX <= 0) return true;
	const now = Date.now();
	const cutoff = now - TURN_LIMIT_WINDOW_MS;
	const timestamps = (rateBuckets.get(client) ?? []).filter((t) => t > cutoff);
	if (timestamps.length >= TURN_LIMIT_MAX) {
		rateBuckets.set(client, timestamps);
		return false;
	}
	timestamps.push(now);
	rateBuckets.set(client, timestamps);
	return true;
}

// Periodically prune stale rate-limit entries
setInterval(() => {
	const cutoff = Date.now() - TURN_LIMIT_WINDOW_MS;
	for (const [k, list] of rateBuckets) {
		const kept = list.filter((t) => t > cutoff);
		if (kept.length === 0) {
			rateBuckets.delete(k);
		} else {
			rateBuckets.set(k, kept);
		}
	}
}, 5 * 60 * 1000).unref();

function matchTag(secret: string, roomKey: string): string {
	return crypto.createHmac("sha256", secret).update(roomKey).digest().subarray(0, 6).toString("hex");
}

export function buildIceServers(client: string, roomKey: string, role: Role): IceServer[] {
	const base: IceServer[] = STUN_URLS.length > 0 ? [{ urls: STUN_URLS }] : [];
	if (TURN_URLS.length === 0 || !TURN_SECRET) {
		return base;
	}
	if (!allowTurn(client)) {
		console.warn(`no TURN credentials: rate limit reached for ${client}`);
		return base;
	}
	const match = matchTag(TURN_SECRET, roomKey);
	const expiry = Math.floor(Date.now() / 1000) + TURN_TTL_SECONDS;
	const username = `${expiry}:${match}-${role}`;
	const credential = crypto.createHmac("sha1", TURN_SECRET).update(username).digest("base64");
	return [...base, { urls: TURN_URLS, username, credential }];
}
