import http from "node:http";
import { NameModerator } from "./moderation.js";
import { NameRegistry } from "./name-registry.js";
import { ReplayStore } from "./replays.js";
import { STUN_URLS, TURN_URLS } from "./ice.js";
import { joinRoom } from "./rooms.js";
import { handleSpectateListUpgrade, handleSpectateHostUpgrade, handleSpectateWatchUpgrade, publicRoomsList } from "./spectate.js";
import { clientIp, refuseUpgrade, rejectHttp } from "./transport.js";

/**
 * Standalone saito signaling server (v1), protocol-compatible with
 * signaling/src/index.ts (Cloudflare Worker).
 */

const VERSION = "1";
const PEER = /^[A-Za-z0-9_-]{1,64}$/;
const PORT = Number(process.env.PORT ?? "8787");
const HOST = process.env.HOST ?? "0.0.0.0";
const REPLAYS_DIR = process.env.REPLAYS_DIR ?? "/data/replays";
const REPLAYS_MAX_AGE_DAYS = Number(process.env.REPLAYS_MAX_AGE_DAYS ?? "7");
const REPLAYS_MAX_COUNT = Number(process.env.REPLAYS_MAX_COUNT ?? "200");
const REPLAYS_MAX_BYTES = Number(process.env.REPLAYS_MAX_BYTES ?? String(512 * 1024));
const REPLAYS_UPLOAD_LIMIT_PER_MINUTE = Number(process.env.REPLAYS_UPLOAD_LIMIT_PER_MINUTE ?? "10");

const moderator = NameModerator.fromEnv();
const nameRegistry = NameRegistry.fromEnv(moderator);

const replayStore = new ReplayStore({
	dir: REPLAYS_DIR,
	maxAgeDays: REPLAYS_MAX_AGE_DAYS,
	maxCount: REPLAYS_MAX_COUNT,
	maxBytes: REPLAYS_MAX_BYTES,
	uploadLimitPerMinute: REPLAYS_UPLOAD_LIMIT_PER_MINUTE,
	moderateName: (raw, ip) => moderator.moderatePublicName(raw, ip),
	moderateRules: (raw, ip) => moderator.moderatePublicRules(raw, ip),
});

function geoCountry(req: http.IncomingMessage): string {
	const raw = req.headers["cf-ipcountry"];
	const val = (Array.isArray(raw) ? raw[0] : raw ?? "").trim().toUpperCase();
	if (!val || val === "XX" || !/^[A-Z0-9]{2}$/.test(val)) {
		return "";
	}
	return val;
}

function requestUrl(req: http.IncomingMessage) {
	try {
		return new URL(req.url ?? "/", "http://localhost");
	} catch {
		return undefined;
	}
}

const ROOM = /^\/(rooms|reconnect)(?:\/([^/]*))?\/?$/;
const SPECTATE = /^\/spectate\/(host|watch|list)(?:\/([^/]*))?\/?$/;

async function route(req: http.IncomingMessage, res: http.ServerResponse) {
	const url = requestUrl(req);
	if (!url) {
		res.writeHead(400).end();
		return;
	}
	if (url.pathname === "/health") {
		res.writeHead(200, { "Content-Type": "text/plain" });
		res.end("ok\n");
		return;
	}
	if (url.pathname === "/geo" && (req.method === "GET" || req.method === "HEAD")) {
		const country = geoCountry(req);
		const headers = {
			"Content-Type": "application/json; charset=utf-8",
			"Access-Control-Allow-Origin": "*",
			"Cache-Control": "no-store",
		};
		if (!country) {
			res.writeHead(503, headers);
			res.end(req.method === "HEAD" ? undefined : JSON.stringify({ error: "geolocation unavailable" }));
			return;
		}
		const body = JSON.stringify({ country, mainland: country === "CN" });
		res.writeHead(200, headers);
		res.end(req.method === "HEAD" ? undefined : body);
		return;
	}
	if (url.pathname === "/spectate/rooms" && (req.method === "GET" || req.method === "HEAD")) {
		const body = JSON.stringify({ rooms: publicRoomsList() });
		res.writeHead(200, {
			"Content-Type": "application/json; charset=utf-8",
			"Access-Control-Allow-Origin": "*",
			"Cache-Control": "no-store",
		});
		res.end(req.method === "HEAD" ? undefined : body);
		return;
	}
	if (await nameRegistry.handleHttp(req, res, url, clientIp(req))) {
		return;
	}
	if (await moderator.handleHttp(req, res, url, clientIp(req))) {
		return;
	}
	if (await replayStore.handleHttp(req, res, url, clientIp(req))) {
		return;
	}
	if (!ROOM.test(url.pathname) && !SPECTATE.test(url.pathname)) {
		res.writeHead(404, { "Content-Type": "text/plain" });
		res.end("a new room is /rooms?peer=ID&v=1, a room /rooms/CODE?peer=ID&v=1, a reconnect room /reconnect/CODE?peer=ID&v=1\n");
		return;
	}
	res.writeHead(426, { "Content-Type": "text/plain" });
	res.end("a room is a WebSocket\n");
}

const server = http.createServer((req, res) => {
	void route(req, res).catch(err => {
		console.error("HTTP request failed", err);
		if (!res.headersSent) res.writeHead(500);
		res.end();
	});
});

server.on("upgrade", (req, socket, head) => {
	const url = requestUrl(req);
	if (!url) return rejectHttp(socket, 400, "bad request\n");
	const spectate = url.pathname.match(SPECTATE);
	const room = url.pathname.match(ROOM);
	if (!room && !spectate) return rejectHttp(socket, 404, "not found\n");
	if (url.searchParams.get("v") !== VERSION) {
		refuseUpgrade(req, socket, head, "version", `this server speaks version ${VERSION} of the signaling protocol`);
		return;
	}
	if (spectate?.[1] === "list") return handleSpectateListUpgrade(req, socket, head);
	const peer = url.searchParams.get("peer") ?? "";
	if (!PEER.test(peer)) {
		refuseUpgrade(req, socket, head, "bad-request", "a peer's ID is 1 to 64 letters, digits, _ and -");
		return;
	}

	if (spectate) {
		const code = spectate[2] ?? "";
		if (spectate[1] === "host") return handleSpectateHostUpgrade(moderator, req, socket, head, code, peer);
		return handleSpectateWatchUpgrade(req, socket, head, code, peer, url);
	}
	if (room) joinRoom(req, socket, head, peer, room[1] === "rooms" ? "rooms" : "reconnect", room[2] ?? "");
});

server.listen(PORT, HOST, () => {
	const address = server.address();
	console.log(
		`saito-signal listening on ${HOST}:${typeof address === "object" && address ? address.port : PORT} (STUN=${STUN_URLS.join(",")}, TURN=${TURN_URLS.join(",") || "disabled"}, REPLAYS=${replayStore.isEnabled() ? REPLAYS_DIR : "disabled"}, NAMES=${nameRegistry.isEnabled() ? "enabled" : "disabled"})`,
	);
});
