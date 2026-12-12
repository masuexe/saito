import { Worker } from "node:worker_threads";
import type { Request } from "./replay-db.js";
import type { ReplayStoreConfig } from "./replays.js";

export class ReplayRepository {
	private readonly worker: Worker;
	private seq = 0;
	private failure?: Error;
	private pending = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();

	constructor({ dir, maxCount, maxAgeDays }: ReplayStoreConfig) {
		if (!Number.isSafeInteger(maxCount) || maxCount < 1 || !Number.isFinite(maxAgeDays) || maxAgeDays < 1) {
			throw new Error("invalid replay retention settings");
		}
		this.worker = new Worker(new URL("./replay-db.js", import.meta.url), {
			workerData: { dir: dir.trim(), maxCount, maxAgeDays },
		});
		this.worker.on("message", ({ seq, value, error }) => {
			const pending = this.pending.get(seq);
			this.pending.delete(seq);
			if (error) pending?.reject(new Error(error));
			else pending?.resolve(value);
		});
		this.worker.on("error", err => {
			console.error("Replay storage unavailable:", err);
			this.fail(err);
		});
		this.worker.on("exit", () => this.fail(new Error("replay worker stopped")));
	}

	private fail(err: Error) {
		this.failure ??= err;
		for (const p of this.pending.values()) p.reject(this.failure);
		this.pending.clear();
	}

	async query<T>(req: Request): Promise<T> {
		if (this.failure) throw this.failure;
		if (this.pending.size >= 64 && req.op !== "close") throw new Error("replay storage busy");
		const seq = ++this.seq;
		return new Promise<T>((resolve, reject) => {
			this.worker.postMessage({ seq, req });
			this.pending.set(seq, { resolve: value => resolve(value as T), reject });
		});
	}

	async close() {
		if (!this.failure) await this.query({ op: "close" });
	}
}
