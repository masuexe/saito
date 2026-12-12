import http from "node:http";
import type { Duplex } from "node:stream";
import { WebSocketServer, WebSocket } from "ws";

type Reason = "not-found" | "full" | "version" | "bad-request" | "busy" | "disabled";
export const CODE = /^[A-HJKMNP-Z2-9]{6}$/;
const WS_HEARTBEAT_INTERVAL_MS = Math.max(1000, Number(process.env.WS_HEARTBEAT_INTERVAL_MS ?? String(15 * 1000)));
const WS_IDLE_TIMEOUT_MS = Math.max(5000, Number(process.env.WS_IDLE_TIMEOUT_MS ?? String(45 * 1000)));

export const CLOSE: Record<Reason, number> = {
	full: 4000,
	version: 4002,
	"bad-request": 4003,
	"not-found": 4004,
	busy: 4005,
	disabled: 4006,
};

const wss = new WebSocketServer({ noServer: true, maxPayload: 256 * 1024 });
const lastSeenBySocket = new WeakMap<WebSocket, number>();

// Track sockets independently of room membership, including replacement
// connections and the directory subscription.
export function accept(req: http.IncomingMessage, socket: Duplex, head: Buffer, connected: (ws: WebSocket) => void) {
	wss.handleUpgrade(req, socket, head, ws => {
		const touch = () => lastSeenBySocket.set(ws, Date.now());
		touch();
		ws.on("pong", touch);
		ws.on("message", touch);
		// A refused upgrade may never install an application error handler.
		ws.on("error", () => ws.terminate());
		connected(ws);
	});
}

setInterval(() => {
	const now = Date.now();
	for (const ws of wss.clients) {
		if (ws.readyState !== WebSocket.OPEN) continue;
		if (now - (lastSeenBySocket.get(ws) ?? now) >= WS_IDLE_TIMEOUT_MS) {
			ws.terminate();
		} else {
			ws.ping();
		}
	}
}, WS_HEARTBEAT_INTERVAL_MS).unref();

export function clientIp(req: http.IncomingMessage): string {
	const xff = req.headers["x-forwarded-for"];
	const raw = Array.isArray(xff) ? xff[0] : xff?.split(",")[0]?.trim() || req.socket.remoteAddress || "";
	const ip = raw.startsWith("::ffff:") ? raw.slice(7) : raw;
	if (!ip.includes(":") || ip.includes(".")) {
		return ip;
	}
	const [head, tail] = ip.split("::");
	const front = head ? head.split(":") : [];
	const back = tail ? tail.split(":") : [];
	const groups =
		tail === undefined
			? front
			: [...front, ...Array(Math.max(0, 8 - front.length - back.length)).fill("0"), ...back];
	return `${groups
		.slice(0, 4)
		.map((g) => parseInt(g || "0", 16).toString(16))
		.join(":")}::/64`;
}

export function tell(ws: WebSocket | undefined, text: string): void {
	if (!ws || ws.readyState !== WebSocket.OPEN) return;
	if (ws.bufferedAmount + Buffer.byteLength(text) > 8 * 1024 * 1024) {
		ws.terminate();
		return;
	}
	try {
		ws.send(text);
	} catch {
		// Socket closed concurrently
	}
}

export function refuseUpgrade(req: http.IncomingMessage, socket: Duplex, head: Buffer, reason: Reason, message: string): void {
	accept(req, socket, head, (ws) => {
		tell(ws, JSON.stringify({ type: "error", reason, message }));
		ws.close(CLOSE[reason], message);
	});
}

export function rejectHttp(socket: Duplex, status: number, body: string): void {
	socket.write(
		`HTTP/1.1 ${status} ${http.STATUS_CODES[status] ?? ""}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: ${Buffer.byteLength(body)}\r\nConnection: close\r\n\r\n${body}`,
	);
	socket.destroy();
}
