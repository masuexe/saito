import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { WebSocket } from "ws";

// Exercise the production entrypoint and wire protocol on an ephemeral loopback port.
export async function start(t, options = {}) {
	const child = spawn(process.execPath, ["dist/server.js"], {
		env: { PORT: "0", HOST: "127.0.0.1", REPLAYS_DIR: "off", ...options },
		stdio: ["ignore", "pipe", "inherit"],
	});
	const sockets = [];
	t.after(async () => {
		for (const ws of sockets) ws.terminate();
		if (child.exitCode === null && child.signalCode === null) {
			child.kill();
			await once(child, "exit");
		}
	});
	const lines = createInterface({ input: child.stdout });
	const [line] = await once(lines, "line", { signal: AbortSignal.timeout(5000) });
	const port = line.match(/listening on 127\.0\.0\.1:(\d+)/)[1];
	const base = "127.0.0.1:" + port;
	function connect(route) {
		const ws = new WebSocket("ws://" + base + route);
		sockets.push(ws);
		const queue = [];
		ws.on("message", data => {
			const text = data.toString();
			queue.push(text === "pong" ? { type: "pong" } : JSON.parse(text));
		});
		async function next(type) {
			const signal = AbortSignal.timeout(4000);
			for (;;) {
				const i = queue.findIndex(m => !type || m.type === type);
				if (i >= 0) return queue.splice(i, 1)[0];
				await once(ws, "message", { signal });
			}
		}
		return {
			next, queue, ws,
			send: msg => ws.send(JSON.stringify(msg)),
			async sync() {
				ws.send("ping");
				await next("pong");
			},
		};
	}
	return { connect, base: "http://" + base };
}
