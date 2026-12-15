import { BUILTIN_CUSTOM_WORDS, cleanDisplayText, DEFAULT_PLAYER_NAME, MAX_ENTITY_NAME_LEN, MAX_NAME_LEN, normalizeCompact } from "../standalone/src/text-policy.ts";

const headers = {
	"Access-Control-Allow-Origin": "*",
	"Access-Control-Allow-Methods": "POST, OPTIONS",
	"Access-Control-Allow-Headers": "Content-Type",
	"Cache-Control": "no-store",
};

async function checkName(request: Request) {
	if (request.method === "OPTIONS") return new Response(null, { headers, status: 204 });
	if (request.method !== "POST") return Response.json({ allowed: false, reason: "method-not-allowed" }, { headers, status: 405 });
	try {
		const reader = request.body?.getReader();
		if (!reader) throw new Error();
		const data = new Uint8Array(1024);
		let size = 0;
		for (;;) {
			const { done, value } = await reader.read();
			if (done) break;
			if (size + value.length > data.length) {
				await reader.cancel();
				throw new Error();
			}
			data.set(value, size);
			size += value.length;
		}
		const input = JSON.parse(new TextDecoder().decode(data.subarray(0, size)));
		if (typeof input?.name !== "string") throw new Error();
		const entity = input.kind === "build" || input.kind === "ruleset";
		const name = cleanDisplayText(input.name, entity ? MAX_ENTITY_NAME_LEN : MAX_NAME_LEN) || DEFAULT_PLAYER_NAME;
		const compact = normalizeCompact(name);
		if (BUILTIN_CUSTOM_WORDS.some(word => compact.includes(normalizeCompact(word)))) {
			return Response.json({ allowed: false, reason: "blocked", fallback: DEFAULT_PLAYER_NAME }, { headers });
		}
		return Response.json({ allowed: true, name }, { headers });
	} catch {
		return Response.json({ allowed: false, reason: "bad-request" }, { headers, status: 400 });
	}
}

// The Durable Object owns player signaling. Route optional services, including
// WebSocket upgrades, to a single standalone relay when configured.
export function extras(request: Request, url: URL, origin?: string, forward = fetch): Promise<Response> | undefined {
	const check = url.pathname === "/api/check-name";
	const nameRegistry = /^\/api\/name\/(claim|verify|release|restore|rotate)$/.test(url.pathname);
	if (!check && !nameRegistry && !/^\/(spectate|replays)(\/|$)/.test(url.pathname)) return;
	if (!origin && check) return checkName(request);
	if (!origin && nameRegistry) {
		return Promise.resolve(Response.json({ ok: false, allowed: false, reason: "unsupported" }, { headers, status: 501 }));
	}
	const unavailable = () => Response.json({ ok: false, allowed: false, reason: "unavailable" }, { headers, status: 503 });
	if (!origin) return Promise.resolve(unavailable());
	const target = new URL(origin);
	if (target.protocol !== "https:" || target.host === url.host) return Promise.resolve(unavailable());
	target.pathname = url.pathname;
	target.search = url.search;
	const upstream = new Request(target.toString(), request);
	upstream.headers.delete("cookie");
	upstream.headers.delete("authorization");
	upstream.headers.set("x-forwarded-for", request.headers.get("cf-connecting-ip") || "unknown");
	return forward(upstream, { redirect: "manual" }).catch(unavailable);
}
