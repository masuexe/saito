import type http from "node:http";
import type { Duplex } from "node:stream";
import { WebSocket, type RawData } from "ws";
import { accept, clientIp, CLOSE, CODE, refuseUpgrade, tell } from "./transport.js";
import { buildIceServers, type Role } from "./ice.js";
import { generateRoomCode } from "./room-code.js";

type Kind = "invite" | "reconnect";

interface PeerMeta {
	roomKey: string;
	role: Role;
	replaced: boolean;
}

interface RoomState {
	key: string;
	kind: Kind;
	code: string;
	places: Partial<Record<Role, string>>;
	sockets: Partial<Record<Role, WebSocket>>;
	forgetTimer?: NodeJS.Timeout;
	joinReleaseTimer?: NodeJS.Timeout;
}

const RECONNECT_CODE = /^[0-9a-f]{32}$/;
const FORGET_AFTER_MS: Record<Kind, number> = {
	invite: 10 * 60 * 1000,
	reconnect: 30 * 1000,
};
const JOIN_GRACE_MS = Math.max(0, Number(process.env.JOIN_GRACE_MS ?? String(10 * 1000)));
const CODE_TRIES = 8;

const rooms = new Map<string, RoomState>();
const metaBySocket = new WeakMap<WebSocket, PeerMeta>();

function other(role: Role): Role {
	return role === "host" ? "join" : "host";
}

function scheduleForget(room: RoomState): void {
	if (room.forgetTimer) {
		clearTimeout(room.forgetTimer);
	}
	room.forgetTimer = setTimeout(() => {
		const hostOpen = room.sockets.host?.readyState === WebSocket.OPEN;
		const joinOpen = room.sockets.join?.readyState === WebSocket.OPEN;
		if (!hostOpen && !joinOpen) {
			forgetRoom(room);
		}
	}, FORGET_AFTER_MS[room.kind]);
}

function cancelForget(room: RoomState): void {
	if (room.forgetTimer) {
		clearTimeout(room.forgetTimer);
		room.forgetTimer = undefined;
	}
}

function cancelJoinRelease(room: RoomState): void {
	if (room.joinReleaseTimer) {
		clearTimeout(room.joinReleaseTimer);
		room.joinReleaseTimer = undefined;
	}
}

function scheduleJoinRelease(room: RoomState, peer: string): void {
	if (room.kind !== "invite") return;
	cancelJoinRelease(room);
	room.joinReleaseTimer = setTimeout(() => {
		room.joinReleaseTimer = undefined;
		if (rooms.get(room.key) !== room) return;
		if (room.sockets.join?.readyState === WebSocket.OPEN) return;
		if (room.places.join !== peer) return;
		delete room.places.join;
		if (room.places.host === undefined && room.places.join === undefined) {
			forgetRoom(room);
		}
	}, JOIN_GRACE_MS);
}

function forgetRoom(room: RoomState): void {
	cancelForget(room);
	cancelJoinRelease(room);
	rooms.delete(room.key);
}

export function joinRoom(req: http.IncomingMessage, socket: Duplex, head: Buffer, peer: string, route: "rooms" | "reconnect", rawCode: string): void {
	let kind: Kind;
	let code: string;
	let roomKey: string;
	let creatingInvite = false;

	if (route === "reconnect") {
		kind = "reconnect";
		code = rawCode;
		if (!RECONNECT_CODE.test(code)) {
			refuseUpgrade(req, socket, head, "bad-request", "a reconnect code is 32 lowercase hex digits");
			return;
		}
		roomKey = `reconnect/${code}`;
	} else if (!rawCode) {
		kind = "invite";
		creatingInvite = true;
		let picked: string | undefined;
		for (let i = 0; i < CODE_TRIES; i++) {
			const candidate = generateRoomCode();
			if (!rooms.has(candidate)) {
				picked = candidate;
				break;
			}
		}
		if (!picked) {
			refuseUpgrade(req, socket, head, "busy", "no free code was found");
			return;
		}
		code = picked;
		roomKey = code;
	} else {
		kind = "invite";
		code = rawCode.toUpperCase();
		if (!CODE.test(code)) {
			refuseUpgrade(req, socket, head, "not-found", "no room has that code");
			return;
		}
		roomKey = code;
	}

	const existingRoom = rooms.get(roomKey);
	if (!creatingInvite) {
		if (!existingRoom && kind === "invite") {
			refuseUpgrade(req, socket, head, "not-found", "no room has that code");
			return;
		}
		if (existingRoom) {
			const roles: Role[] = ["host", "join"];
			const preRole =
				roles.find((r) => existingRoom.places[r] === peer) ??
				roles.find((r) => existingRoom.places[r] === undefined);
			if (preRole === undefined) {
				refuseUpgrade(req, socket, head, "full", "the room is full");
				return;
			}
		}
	}

	const client = clientIp(req);

	accept(req, socket, head, (ws) => {
		let room = rooms.get(roomKey);
		if (creatingInvite) {
			if (room) {
				tell(ws, JSON.stringify({ type: "error", reason: "busy", message: "room code collision" }));
				ws.close(CLOSE.busy, "room code collision");
				return;
			}
			room = { key: roomKey, kind, code, places: {}, sockets: {} };
			rooms.set(roomKey, room);
		} else if (!room) {
			if (kind === "invite") {
				tell(ws, JSON.stringify({ type: "error", reason: "not-found", message: "no room has that code" }));
				ws.close(CLOSE["not-found"], "no room has that code");
				return;
			}
			room = { key: roomKey, kind, code, places: {}, sockets: {} };
			rooms.set(roomKey, room);
		}

		const roles: Role[] = ["host", "join"];
		const role = roles.find((r) => room.places[r] === peer) ?? roles.find((r) => room.places[r] === undefined);
		if (role === undefined) {
			tell(ws, JSON.stringify({ type: "error", reason: "full", message: "the room is full" }));
			ws.close(CLOSE.full, "the room is full");
			return;
		}

		room.places[role] = peer;
		cancelForget(room);
		if (role === "join") {
			cancelJoinRelease(room);
		}

		const both = room.places.host !== undefined && room.places.join !== undefined;
		const otherRole = other(role);
		const otherWs = room.sockets[otherRole];
		const otherOpen = otherWs?.readyState === WebSocket.OPEN;

		const ice = both ? buildIceServers(client, room.key, role) : undefined;
		const theirs = both && otherOpen ? buildIceServers(client, room.key, otherRole) : undefined;

		const old = room.sockets[role];
		if (old && old !== ws) {
			const oldMeta = metaBySocket.get(old);
			if (oldMeta) oldMeta.replaced = true;
			try {
				old.close(4001, "replaced by a new connection");
			} catch {
				// Ignore
			}
		}

		room.sockets[role] = ws;
		metaBySocket.set(ws, { roomKey: room.key, role, replaced: false });

		const welcome =
			kind === "invite"
				? { type: "welcome", role, peer: otherOpen, code, ...(ice ? { iceServers: ice } : {}) }
				: { type: "welcome", peer: otherOpen, ...(ice ? { iceServers: ice } : {}) };
		tell(ws, JSON.stringify(welcome));

		if (otherOpen) {
			const present = { type: "peer", present: true, ...(theirs ? { iceServers: theirs } : {}) };
			tell(otherWs, JSON.stringify(present));
		}

		ws.on("message", (data: RawData, isBinary: boolean) => {
			if (isBinary) return;
			const text = typeof data === "string" ? data : data.toString("utf8");
			if (text === "ping") {
				tell(ws, "pong");
				return;
			}
			let said: { type?: string; data?: unknown };
			try {
				said = JSON.parse(text);
			} catch {
				return;
			}
			const meta = metaBySocket.get(ws);
			if (!meta || meta.replaced || !said) return;
			const currentRoom = rooms.get(meta.roomKey);
			if (!currentRoom) return;

			if (said.type === "signal") {
				tell(currentRoom.sockets[other(meta.role)], JSON.stringify({ type: "signal", data: said.data }));
			} else if (said.type === "leave") {
				if (meta.role === "join") {
					cancelJoinRelease(currentRoom);
				}
				delete currentRoom.places[meta.role];
				if (currentRoom.sockets[meta.role] === ws) {
					delete currentRoom.sockets[meta.role];
				}
				if (currentRoom.places.host === undefined && currentRoom.places.join === undefined) {
					forgetRoom(currentRoom);
				}
				if (!meta.replaced) {
					meta.replaced = true;
					tell(currentRoom.sockets[other(meta.role)], JSON.stringify({ type: "peer", present: false }));
				}
				ws.close(1000, "left");
			}
		});

		const handleGone = () => {
			const meta = metaBySocket.get(ws);
			if (!meta) return;
			const currentRoom = rooms.get(meta.roomKey);
			if (!currentRoom) return;

			if (currentRoom.sockets[meta.role] === ws) {
				delete currentRoom.sockets[meta.role];
			}
			if (!meta.replaced) {
				meta.replaced = true;
				tell(currentRoom.sockets[other(meta.role)], JSON.stringify({ type: "peer", present: false }));
				if (currentRoom.kind === "invite" && meta.role === "join" && currentRoom.places.join === peer) {
					scheduleJoinRelease(currentRoom, peer);
				}
			}
			const anyOpen =
				currentRoom.sockets.host?.readyState === WebSocket.OPEN ||
				currentRoom.sockets.join?.readyState === WebSocket.OPEN;
			if (!anyOpen && rooms.has(currentRoom.key)) {
				scheduleForget(currentRoom);
			}
		};

		ws.on("close", handleGone);
		ws.on("error", handleGone);
	});
}
