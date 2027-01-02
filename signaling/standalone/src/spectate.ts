import type http from "node:http";
import type { Duplex } from "node:stream";
import { WebSocket, type RawData } from "ws";
import { accept, clientIp, CODE, refuseUpgrade, tell } from "./transport.js";
import type { NameModerator } from "./moderation.js";
import { cleanDisplayText } from "./text-policy.ts";
import { Timeline, type RoundCheckpoint, type WatcherResumeCursor } from "./timeline.js";

type Visibility = "off" | "code-only" | "public";
type RoomStage = "lobby" | "loading" | "playing";

interface RoomMeta {
	visibility: Visibility;
	delay_secs: number;
	game: string;
	engine: string;
	content_hash: string;
	rules: string;
	names: [string, string];
	stage: RoomStage;
	score: [number, number];
}

interface SpectateRoom {
	code: string;
	hostPeer: string;
	hostWs?: WebSocket;
	hostGraceTimer?: NodeJS.Timeout;
	meta: RoomMeta;
	metaVersion: number;
	participants: string;
	watchers: Map<string, WebSocket>;
	timeline: Timeline;
}

const MAX_SPECTATORS = Number(process.env.MAX_SPECTATORS ?? "30");
const SPECTATE_HOST_GRACE_MS = 30 * 1000;
const MAX_DELAY_SECS = 60;
const SPECTATE_FLUSH_INTERVAL_MS = 33;

const spectateRooms = new Map<string, SpectateRoom>();
const listSubscribers = new Set<WebSocket>();

function logSpectate(msg: string): void {
	console.log(`${new Date().toISOString()} [spectate] ${msg}`);
}

function warnSpectate(msg: string): void {
	console.warn(`${new Date().toISOString()} [spectate] ${msg}`);
}

function defaultMeta(): RoomMeta {
	return {
		visibility: "code-only",
		delay_secs: 0,
		game: "",
		engine: "",
		content_hash: "",
		rules: "",
		names: ["", ""],
		stage: "lobby",
		score: [0, 0],
	};
}

function sanitizeMeta(moderator: NameModerator, raw: unknown): RoomMeta {
	const base = defaultMeta();
	if (!raw || typeof raw !== "object") return base;
	const m = raw as Record<string, unknown>;
	if (m.visibility === "off" || m.visibility === "code-only" || m.visibility === "public") {
		base.visibility = m.visibility;
	}
	if (typeof m.delay_secs === "number" && Number.isFinite(m.delay_secs)) {
		base.delay_secs = Math.max(0, Math.min(MAX_DELAY_SECS, Math.floor(m.delay_secs)));
	}
	if (typeof m.game === "string") base.game = m.game.slice(0, 32);
	if (typeof m.engine === "string") base.engine = m.engine.slice(0, 32);
	if (typeof m.content_hash === "string") base.content_hash = m.content_hash.slice(0, 32);
	if (typeof m.rules === "string") base.rules = moderator.sanitizeSync(m.rules, 64, "Custom");
	if (Array.isArray(m.names) && m.names.length === 2) {
		base.names = [
			typeof m.names[0] === "string" ? moderator.sanitizeSync(m.names[0], 16) : "",
			typeof m.names[1] === "string" ? moderator.sanitizeSync(m.names[1], 16) : "",
		];
	}
	if (m.stage === "lobby" || m.stage === "loading" || m.stage === "playing") {
		base.stage = m.stage;
	}
	if (base.delay_secs === 0 && Array.isArray(m.score) && m.score.length === 2) {
		base.score = [
			typeof m.score[0] === "number" ? Math.max(0, Math.min(99, Math.floor(m.score[0]))) : 0,
			typeof m.score[1] === "number" ? Math.max(0, Math.min(99, Math.floor(m.score[1]))) : 0,
		];
	}
	return base;
}

function roomSummary(room: SpectateRoom) {
	return {
		code: room.code,
		...room.meta,
		spectators: room.watchers.size,
	};
}

export function publicRoomsList() {
	const stageRank: Record<RoomStage, number> = { playing: 0, loading: 1, lobby: 2 };
	return Array.from(spectateRooms.values())
		.filter((r) => r.meta.visibility === "public")
		.map(room => {
			const card = room.timeline.card(room.participants);
			const summary = roomSummary(room);
			if (!card) return summary;
			const delay_secs = (room.timeline.audienceDelayMs ?? 0) / 1000;
			return { ...summary, stage: "playing" as const, delay_secs, card };
		})
		.sort((a, b) =>
			stageRank[a.stage] - stageRank[b.stage] ||
			b.spectators - a.spectators ||
			a.code.localeCompare(b.code)
		);
}

function broadcastPublicList(): void {
	if (listSubscribers.size === 0) return;
	const payload = JSON.stringify({ type: "rooms", rooms: publicRoomsList() });
	for (const ws of listSubscribers) {
		tell(ws, payload);
	}
}

function broadcastWatchers(room: SpectateRoom, payload: string): void {
	for (const ws of room.watchers.values()) {
		tell(ws, payload);
	}
}

function notifySpectatorCount(room: SpectateRoom): void {
	const count = room.watchers.size;
	const msg = JSON.stringify({ type: "spectators", count });
	tell(room.hostWs, msg);
	broadcastWatchers(room, msg);
	if (room.meta.visibility === "public") {
		broadcastPublicList();
	}
}

function kickAllWatchers(room: SpectateRoom, reason: string): void {
	const msg = JSON.stringify({ type: "closed", reason });
	for (const ws of room.watchers.values()) {
		tell(ws, msg);
		try {
			ws.close(1000, reason);
		} catch {
			// Ignore
		}
	}
	room.watchers.clear();
}

// Unlist a departed host immediately. Only already connected viewers can
// receive the delayed tail, and a reused code identifies a different room.
const draining = new Map<SpectateRoom, string>();

function closeSpectateRoom(room: SpectateRoom, reason: string): void {
	if (room.hostGraceTimer) {
		clearTimeout(room.hostGraceTimer);
		room.hostGraceTimer = undefined;
	}
	logSpectate(`room closed code=${room.code} reason=${reason} watchers=${room.watchers.size}`);
	const wasPublic = room.meta.visibility === "public";
	spectateRooms.delete(room.code);
	if (room.watchers.size && (reason === "host-left" || reason === "host-disconnected")) {
		room.timeline.finish(reason, Date.now(), payload => broadcastWatchers(room, payload));
	}
	if (room.watchers.size && room.timeline.current?.ended && reason !== "buffer-full") {
		draining.set(room, reason);
	} else {
		room.timeline.clear();
		kickAllWatchers(room, reason);
	}
	if (wasPublic) {
		broadcastPublicList();
	}
}

// Coalesce card changes across all rooms. Metadata and visibility changes
// still broadcast immediately, and refresh always reads the released head.
setInterval(() => {
	if (!listSubscribers.size) return;
	let changed = false;
	for (const room of spectateRooms.values()) {
		if (room.timeline.takeCardChange() && room.meta.visibility === "public") changed = true;
	}
	if (changed) broadcastPublicList();
}, 500).unref();

// Periodically release delayed spectator frames
setInterval(() => {
	const now = Date.now();
	for (const room of spectateRooms.values()) {
		room.timeline.flush(now, payload => broadcastWatchers(room, payload));
	}
	for (const [room, reason] of draining) {
		room.timeline.flush(now, payload => broadcastWatchers(room, payload));
		if (!room.timeline.current || !room.watchers.size) {
			draining.delete(room);
			room.timeline.clear();
			kickAllWatchers(room, reason);
		}
	}
}, SPECTATE_FLUSH_INTERVAL_MS).unref();

export function handleSpectateListUpgrade(req: http.IncomingMessage, socket: Duplex, head: Buffer): void {
	accept(req, socket, head, (ws) => {
		listSubscribers.add(ws);
		tell(ws, JSON.stringify({ type: "rooms", rooms: publicRoomsList() }));
		ws.on("message", (data: RawData, isBinary: boolean) => {
			if (isBinary) return;
			const text = typeof data === "string" ? data : data.toString("utf8");
			if (text === "ping") {
				tell(ws, "pong");
			} else if (text === "refresh") {
				tell(ws, JSON.stringify({ type: "rooms", rooms: publicRoomsList() }));
			}
		});
		const cleanup = () => {
			listSubscribers.delete(ws);
		};
		ws.on("close", cleanup);
		ws.on("error", cleanup);
	});
}

export function handleSpectateHostUpgrade(
	moderator: NameModerator,
	req: http.IncomingMessage,
	socket: Duplex,
	head: Buffer,
	rawCode: string,
	peer: string,
): void {
	const code = rawCode.toUpperCase();
	if (!CODE.test(code)) {
		refuseUpgrade(req, socket, head, "bad-request", "invalid room code");
		return;
	}
	const existing = spectateRooms.get(code);
	if (existing && existing.hostPeer !== peer) {
		refuseUpgrade(req, socket, head, "full", "room already has a spectator host");
		return;
	}
	accept(req, socket, head, (ws) => {
		let room = existing;
		if (!room) {
			room = {
				code,
				hostPeer: peer,
				meta: defaultMeta(),
				metaVersion: 0,
				participants: "",
				watchers: new Map(),
				timeline: new Timeline(),
			};
			spectateRooms.set(code, room);
		}
		if (room.hostGraceTimer) {
			clearTimeout(room.hostGraceTimer);
			room.hostGraceTimer = undefined;
		}
		const targetRoom = room;
		if (targetRoom.hostWs && targetRoom.hostWs !== ws) {
			try {
				targetRoom.hostWs.close(4001, "replaced by a new connection");
			} catch {
				// Ignore
			}
		}
		targetRoom.hostWs = ws;
		const activeSet = targetRoom.timeline.current && !targetRoom.timeline.current.ended ? targetRoom.timeline.current : undefined;
		const welcomeSetId = activeSet ? activeSet.setId : 0;
		const welcomeNextTick = activeSet ? activeSet.nextExpectedTick : 0;
		logSpectate(
			`host connected code=${targetRoom.code} set=${welcomeSetId} next_tick=${welcomeNextTick} watchers=${targetRoom.watchers.size}`,
		);
		tell(
			ws,
			JSON.stringify({
				type: "welcome",
				code: targetRoom.code,
				spectators: targetRoom.watchers.size,
				set_id: welcomeSetId,
				next_tick: welcomeNextTick,
			}),
		);

		ws.on("message", (data: RawData, isBinary: boolean) => {
			if (isBinary) return;
			const text = typeof data === "string" ? data : data.toString("utf8");
			if (text === "ping") {
				tell(ws, "pong");
				return;
			}
			let msg: Record<string, unknown>;
			try {
				msg = JSON.parse(text);
			} catch {
				return;
			}
			if (!msg || spectateRooms.get(code) !== targetRoom || targetRoom.hostWs !== ws) return;
			if (targetRoom.meta.visibility === "off" && msg.type !== "config" && msg.type !== "close") return;
			const now = Date.now();
			const timeline = targetRoom.timeline;
			const send = (payload: string) => broadcastWatchers(targetRoom, payload);
			const full = () => {
				tell(ws, JSON.stringify({ type: "error", reason: "busy", message: "spectator buffer full" }));
				closeSpectateRoom(targetRoom, "buffer-full");
				ws.close(4005, "spectator buffer full");
			};

			if (msg.type === "config") {
				const prevVisibility = targetRoom.meta.visibility;
				const rawMeta = msg.meta && typeof msg.meta === "object" ? (msg.meta as Record<string, unknown>) : undefined;
				const rawNames: [string, string] =
					rawMeta && Array.isArray(rawMeta.names) && rawMeta.names.length === 2
						? [
								typeof rawMeta.names[0] === "string" ? rawMeta.names[0] : "",
								typeof rawMeta.names[1] === "string" ? rawMeta.names[1] : "",
							]
						: ["", ""];
				const rawRules = rawMeta && typeof rawMeta.rules === "string" ? rawMeta.rules : "";
				const version = ++targetRoom.metaVersion;
				targetRoom.meta = sanitizeMeta(moderator, msg.meta);
				if (timeline.delayed) targetRoom.meta.score = [0, 0];
				const { game, engine, content_hash } = targetRoom.meta;
				// Moderation can change the public label mid-set or give both players the same fallback.
				// Keep the stable comparison key private. Only moderated names go into roomSummary.
				targetRoom.participants = JSON.stringify([game, engine, content_hash, rawNames.map(name => cleanDisplayText(name))]);
				if (targetRoom.meta.visibility === "off") {
					targetRoom.timeline.clear();
					targetRoom.meta = { ...defaultMeta(), visibility: "off" };
					if (targetRoom.watchers.size > 0) {
						kickAllWatchers(targetRoom, "disabled");
						tell(ws, JSON.stringify({ type: "spectators", count: 0 }));
					}
				} else {
					broadcastWatchers(targetRoom, JSON.stringify({ type: "room_update", room: roomSummary(targetRoom) }));
				}
				if (prevVisibility === "public" || targetRoom.meta.visibility === "public") {
					broadcastPublicList();
				}
				if (targetRoom.meta.visibility === "off") return;
				const ip = clientIp(req);
				void Promise.all([
					moderator.moderatePublicName(rawNames[0], ip),
					moderator.moderatePublicName(rawNames[1], ip),
					moderator.moderatePublicRules(rawRules, ip),
				]).then(([n0, n1, r]) => {
					if (spectateRooms.get(code) !== targetRoom || targetRoom.metaVersion !== version) return;
					let changed = false;
					if (targetRoom.meta.names[0] !== n0) {
						targetRoom.meta.names[0] = n0;
						changed = true;
					}
					if (targetRoom.meta.names[1] !== n1) {
						targetRoom.meta.names[1] = n1;
						changed = true;
					}
					if (targetRoom.meta.rules !== r) {
						targetRoom.meta.rules = r;
						changed = true;
					}
					if (changed) {
						if (targetRoom.meta.visibility !== "off") {
							broadcastWatchers(targetRoom, JSON.stringify({ type: "room_update", room: roomSummary(targetRoom) }));
						}
						if (targetRoom.meta.visibility === "public") {
							broadcastPublicList();
						}
					}
				});
			} else if (msg.type === "set_start") {
				const setId = typeof msg.set_id === "number" ? Math.floor(msg.set_id) : 0;
				const headerB64 = typeof msg.header_b64 === "string" ? msg.header_b64 : "";
				if (!timeline.start(setId, headerB64, targetRoom.meta.delay_secs * 1000, now, send, targetRoom.participants)) full();
			} else if (msg.type === "round_checkpoint") {
				const set = targetRoom.timeline.current;
				const setId = typeof msg.set_id === "number" ? Math.floor(msg.set_id) : -1;
				const cp = msg.checkpoint as Partial<RoundCheckpoint> | undefined;
				if (!set || set.setId !== setId || set.ended || !cp || typeof cp !== "object") return;
				if (
					typeof cp.from_tick !== "number" ||
					typeof cp.stage !== "number" ||
					typeof cp.background !== "number" ||
					typeof cp.effects !== "number" ||
					typeof cp.wins !== "number" ||
					typeof cp.losses !== "number" ||
					typeof cp.round !== "number" ||
					typeof cp.max_combo !== "number" ||
					!Array.isArray(cp.console_rng) ||
					cp.console_rng.length !== 2 ||
					!Array.isArray(cp.console_frames) ||
					cp.console_frames.length !== 2 ||
					!Array.isArray(cp.prev_inputs) ||
					cp.prev_inputs.length !== 2 ||
					!Array.isArray(cp.prev_delays) ||
					cp.prev_delays.length !== 2
				) {
					return;
				}
				if (set.checkpoints.length >= 64) return;
				const sanitized: RoundCheckpoint = {
					from_tick: Math.max(0, Math.floor(cp.from_tick)),
					stage: Math.max(0, Math.floor(cp.stage)),
					background: Math.max(0, Math.floor(cp.background)),
					effects: Math.max(0, Math.floor(cp.effects)),
					wins: Math.max(0, Math.min(255, Math.floor(cp.wins))),
					losses: Math.max(0, Math.min(255, Math.floor(cp.losses))),
					round: Math.max(0, Math.min(255, Math.floor(cp.round))),
					max_combo: Math.max(0, Math.min(255, Math.floor(cp.max_combo))),
					console_rng: [Math.floor(cp.console_rng[0]) >>> 0, Math.floor(cp.console_rng[1]) >>> 0],
					console_frames: [Math.floor(cp.console_frames[0]) >>> 0, Math.floor(cp.console_frames[1]) >>> 0],
					prev_inputs: [Math.floor(cp.prev_inputs[0]) >>> 0, Math.floor(cp.prev_inputs[1]) >>> 0],
					prev_delays: [Math.max(0, Math.min(255, Math.floor(cp.prev_delays[0]))), Math.max(0, Math.min(255, Math.floor(cp.prev_delays[1])))],
				};
				if (!timeline.checkpoint(sanitized, now)) full();
			} else if (msg.type === "ticks") {
				const set = targetRoom.timeline.current;
				const setId = typeof msg.set_id === "number" ? Math.floor(msg.set_id) : -1;
				const fromTick = typeof msg.from_tick === "number" && Number.isFinite(msg.from_tick) ? Math.floor(msg.from_tick) : -1;
				const count = typeof msg.count === "number" && Number.isFinite(msg.count) ? Math.floor(msg.count) : 0;
				const dataB64 = typeof msg.data_b64 === "string" ? msg.data_b64 : "";
				if (!set || set.setId !== setId || set.ended) return;
				if (fromTick < 0 || count <= 0 || fromTick + count > 0xffffffff) return;
				if (fromTick + count <= set.nextExpectedTick) {
					return;
				}
				if (fromTick !== set.nextExpectedTick) {
					if (fromTick > set.nextExpectedTick && now - set.lastResyncAt >= 500) {
						set.lastResyncAt = now;
						warnSpectate(
							`tick gap code=${targetRoom.code} set=${setId} expected=${set.nextExpectedTick} got=${fromTick} count=${count} -> resync`,
						);
						tell(ws, JSON.stringify({ type: "resync", set_id: set.setId, from_tick: set.nextExpectedTick }));
					}
					return;
				}
				if (!timeline.append(fromTick, count, dataB64, now, send, msg.card)) full();
			} else if (msg.type === "set_end") {
				const set = targetRoom.timeline.current;
				const setId = typeof msg.set_id === "number" ? Math.floor(msg.set_id) : -1;
				const reason = typeof msg.reason === "string" ? msg.reason.slice(0, 64) : "";
				if (!set || set.setId !== setId || set.ended) return;
				timeline.finish(reason, now, send);
			} else if (msg.type === "close") {
				closeSpectateRoom(targetRoom, "host-left");
				try {
					ws.close(1000, "closed");
				} catch {
					// Ignore
				}
			}
		});

		const handleGone = () => {
			if (targetRoom.hostWs !== ws) return;
			targetRoom.hostWs = undefined;
			if (spectateRooms.get(code) !== targetRoom) return;
			logSpectate(`host disconnected code=${targetRoom.code} grace=${SPECTATE_HOST_GRACE_MS}ms watchers=${targetRoom.watchers.size}`);
			targetRoom.hostGraceTimer = setTimeout(() => {
				if (targetRoom.hostWs === undefined && spectateRooms.get(code) === targetRoom) {
					closeSpectateRoom(targetRoom, "host-disconnected");
				}
			}, SPECTATE_HOST_GRACE_MS);
		};
		ws.on("close", handleGone);
		ws.on("error", handleGone);
	});
}

export function handleSpectateWatchUpgrade(
	req: http.IncomingMessage,
	socket: Duplex,
	head: Buffer,
	rawCode: string,
	peer: string,
	url: URL,
): void {
	const code = rawCode.toUpperCase();
	if (!CODE.test(code)) {
		refuseUpgrade(req, socket, head, "not-found", "no room has that code");
		return;
	}
	const room = spectateRooms.get(code);
	if (!room) {
		refuseUpgrade(req, socket, head, "not-found", "no spectatable room has that code");
		return;
	}
	if (room.meta.visibility === "off") {
		refuseUpgrade(req, socket, head, "disabled", "spectating is disabled for this room");
		return;
	}
	const existing = room.watchers.get(peer);
	if (!existing && room.watchers.size >= MAX_SPECTATORS) {
		refuseUpgrade(req, socket, head, "full", "the spectator limit has been reached");
		return;
	}
	accept(req, socket, head, (ws) => {
		if (existing && existing !== ws) {
			try {
				existing.close(4001, "replaced by a new connection");
			} catch {
				// Ignore
			}
		}
		room.timeline.flush(Date.now(), payload => broadcastWatchers(room, payload));
		room.watchers.set(peer, ws);
		const setSnap = room.timeline.snapshot(resumeCursor(url));
		tell(
			ws,
			JSON.stringify({
				type: "snapshot",
				room: roomSummary(room),
				...(setSnap ? { set: setSnap } : {}),
			}),
		);
		notifySpectatorCount(room);

		ws.on("message", (data: RawData, isBinary: boolean) => {
			if (isBinary) return;
			const text = typeof data === "string" ? data : data.toString("utf8");
			if (text === "ping") {
				tell(ws, "pong");
				return;
			}
			let msg: Record<string, unknown>;
			try {
				msg = JSON.parse(text);
			} catch {
				return;
			}
			if (msg?.type === "request_history" && room.watchers.get(peer) === ws && room.meta.visibility !== "off") {
				const reqSetId = typeof msg.set_id === "number" ? Math.floor(msg.set_id) : -1;
				room.timeline.flush(Date.now(), payload => broadcastWatchers(room, payload));
				const targetSet = room.timeline.history(reqSetId);
				if (!targetSet || !targetSet.released) return;
				const releasedChunks = targetSet.chunks
					.filter((c) => c.released)
					.map((c) => ({ from_tick: c.from_tick, count: c.count, data_b64: c.data_b64 }));
				tell(
					ws,
					JSON.stringify({
						type: "set_history",
						set_id: targetSet.setId,
						header_b64: targetSet.headerB64,
						chunks: releasedChunks,
					}),
				);
			}
		});
		const handleGone = () => {
			if (room.watchers.get(peer) === ws) {
				room.watchers.delete(peer);
				if (spectateRooms.get(code) === room) {
					notifySpectatorCount(room);
				}
			}
		};
		ws.on("close", handleGone);
		ws.on("error", handleGone);
	});
}

function resumeCursor(url: URL): WatcherResumeCursor | undefined {
	const setId = Number(url.searchParams.get("set"));
	const after = Number(url.searchParams.get("after"));
	if (url.searchParams.has("after") && Number.isSafeInteger(setId) && setId > 0 && Number.isSafeInteger(after) && after >= 0) {
		return { setId, after };
	}
}
