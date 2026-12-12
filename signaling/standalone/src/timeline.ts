interface SpectateChunk {
	from_tick: number;
	count: number;
	data_b64: string;
	releaseAt: number;
	released: boolean;
}

export interface RoundCheckpoint {
	from_tick: number;
	stage: number;
	background: number;
	effects: number;
	wins: number;
	losses: number;
	round: number;
	max_combo: number;
	console_rng: [number, number];
	console_frames: [number, number];
	prev_inputs: [number, number];
	prev_delays: [number, number];
}

interface DelayedCheckpoint {
	checkpoint: RoundCheckpoint;
	releaseAt: number;
	released: boolean;
}

interface SpectateSet {
	bytes: number;
	delayMs: number;
	setId: number;
	headerB64: string;
	releaseAt: number;
	released: boolean;
	/** Wall-clock anchor (ms) corresponding to the paced release time of tick 0 when `delay_secs > 0`. */
	pacedAnchorMs: number;
	/** Monotonic high-water mark of scheduled chunk release timestamps (ms). */
	lastChunkReleaseAt: number;
	/** Next contiguous tick expected from the host for this set. */
	nextExpectedTick: number;
	/** Timestamp (ms) of the last `resync` request sent to the host (rate-limited). */
	lastResyncAt: number;
	checkpoints: DelayedCheckpoint[];
	nextUnreleasedCpIdx: number;
	chunks: SpectateChunk[];
	nextUnreleasedChunkIdx: number;
	ended: boolean;
	endReason: string;
	endReleaseAt?: number;
	endReleased: boolean;
}

const MAX_HEADER_B64_BYTES = 128 * 1024;
const MAX_CHUNK_B64_BYTES = 32 * 1024;
const MAX_CHUNKS_PER_SET = 20_000;
const GBA_TICK_MS = 1000 / 59.7275;

/**
 * Schedule a tick-paced release timestamp for a delayed room (`delayMs > 0`) so
 * upstream P1<->P2 rollback stalls and host TCP bursts are smoothed out along
 * the GBA 59.73 Hz timeline instead of being replayed verbatim `delayMs` later.
 */
function schedulePacedRelease(set: SpectateSet, endTick: number, now: number, delayMs: number): number {
	if (delayMs <= 0) {
		return now;
	}
	const ideal = set.pacedAnchorMs + endTick * GBA_TICK_MS;
	// Allow absorbing up to min(2s, 40% of delayMs) of upstream host stalls while
	// still preserving a strict anti-ghosting floor (e.g. >= 3s for 5s delay).
	const maxAdvanceMs = Math.min(2000, Math.floor(delayMs * 0.4));
	const minAllowed = Math.max(now, now + delayMs - maxAdvanceMs);
	const maxAllowed = now + delayMs + 500;
	let releaseAt: number;
	if (ideal < minAllowed) {
		set.pacedAnchorMs += minAllowed - ideal;
		releaseAt = minAllowed;
	} else if (ideal > maxAllowed) {
		set.pacedAnchorMs -= ideal - maxAllowed;
		releaseAt = maxAllowed;
	} else {
		releaseAt = ideal;
	}
	releaseAt = Math.max(releaseAt, set.releaseAt, set.lastChunkReleaseAt);
	set.lastChunkReleaseAt = releaseAt;
	return releaseAt;
}

function release(set: SpectateSet, now: number, send: (payload: string) => void): void {
	if (!set.released) {
		if (now < set.releaseAt) return;
		set.released = true;
		send(JSON.stringify({ type: "set_start", set_id: set.setId, header_b64: set.headerB64 }));
	}
	while (set.nextUnreleasedCpIdx < set.checkpoints.length) {
		const cp = set.checkpoints[set.nextUnreleasedCpIdx];
		if (cp.released) {
			set.nextUnreleasedCpIdx++;
			continue;
		}
		if (now < cp.releaseAt) break;
		cp.released = true;
		set.nextUnreleasedCpIdx++;
	}
	while (set.nextUnreleasedChunkIdx < set.chunks.length) {
		const chunk = set.chunks[set.nextUnreleasedChunkIdx];
		if (chunk.released) {
			set.nextUnreleasedChunkIdx++;
			continue;
		}
		if (now < chunk.releaseAt) return;
		chunk.released = true;
		set.nextUnreleasedChunkIdx++;
		send(
			JSON.stringify({
				type: "ticks",
				set_id: set.setId,
				from_tick: chunk.from_tick,
				count: chunk.count,
				data_b64: chunk.data_b64,
			}),
		);
	}
	if (set.ended && !set.endReleased && (set.endReleaseAt === undefined || now >= set.endReleaseAt)) {
		set.endReleased = true;
		send(JSON.stringify({ type: "set_end", set_id: set.setId, reason: set.endReason }));
	}
}

export interface WatcherResumeCursor {
	setId: number;
	after: number;
}

function snapshot(set: SpectateSet | undefined, resume?: WatcherResumeCursor) {
	if (!set || !set.released || set.endReleased) return undefined;
	let latestCheckpoint: RoundCheckpoint | undefined;
	for (const cp of set.checkpoints) {
		if (cp.released) {
			latestCheckpoint = cp.checkpoint;
		}
	}
	if (resume && resume.setId === set.setId) {
		let latestEnd = 0;
		for (let i = set.chunks.length - 1; i >= 0; i--) {
			const c = set.chunks[i];
			if (c.released) {
				latestEnd = c.from_tick + c.count;
				break;
			}
		}
		const shouldJumpRound =
			latestCheckpoint !== undefined &&
			latestCheckpoint.from_tick > resume.after &&
			latestEnd - resume.after > 600;
		if (!shouldJumpRound && resume.after <= latestEnd) {
			const delta = set.chunks
				.filter((c) => c.released && c.from_tick >= resume.after)
				.map((c) => ({ from_tick: c.from_tick, count: c.count, data_b64: c.data_b64 }));
			if (delta.length === 0 || delta[0].from_tick === resume.after) {
				return {
					set_id: set.setId,
					header_b64: set.headerB64,
					chunks: delta,
				};
			}
		}
	}
	const minTick = latestCheckpoint ? latestCheckpoint.from_tick : 0;
	return {
		set_id: set.setId,
		header_b64: set.headerB64,
		...(latestCheckpoint ? { checkpoint: latestCheckpoint } : {}),
		chunks: set.chunks
			.filter((c) => c.released && c.from_tick >= minTick)
			.map((c) => ({ from_tick: c.from_tick, count: c.count, data_b64: c.data_b64 })),
	};
}

// Budget the base64 payload plus a conservative per-entry allowance. Keep
// only the last completed set for late saves, expiring it even in idle rooms.
const ROOM_BYTES = 4 * 1024 * 1024;
const TOTAL_BYTES = 128 * 1024 * 1024;
const HISTORY_MS = 10 * 60_000;
let retained = 0;
type Send = (payload: string) => void;

export class Timeline {
	private pending: SpectateSet[] = [];
	private last?: SpectateSet;
	private expires = 0;
	private bytes = 0;

	// The publisher can be ahead of the audience by several short sets.
	get current() { return this.pending.at(-1); }

	private reserve(bytes: number) {
		if (this.bytes + bytes > ROOM_BYTES || retained + bytes > TOTAL_BYTES) this.expire();
		if (this.bytes + bytes > ROOM_BYTES || retained + bytes > TOTAL_BYTES) return false;
		this.bytes += bytes;
		retained += bytes;
		return true;
	}

	private expire() {
		if (!this.last) return;
		this.bytes -= this.last.bytes;
		retained -= this.last.bytes;
		this.last = undefined;
	}

	clear() {
		retained -= this.bytes;
		this.bytes = 0;
		this.last = undefined;
		this.pending = [];
	}

	start(setId: number, headerB64: string, delayMs: number, now: number, send: Send) {
		if (!Number.isSafeInteger(setId) || setId <= 0 || setId > 0xffffffff ||
			!headerB64 || headerB64.length > MAX_HEADER_B64_BYTES) return true;
		if (this.current?.setId === setId) return true;
		this.finish("next-set", now, send);
		const bytes = headerB64.length * 2 + 512;
		if (this.pending.length >= 64 || !this.reserve(bytes)) return false;
		const releaseAt = now + delayMs;
		this.pending.push({
			setId, headerB64, delayMs, bytes, releaseAt, released: false,
			pacedAnchorMs: releaseAt, lastChunkReleaseAt: releaseAt, nextExpectedTick: 0,
			lastResyncAt: 0, checkpoints: [], nextUnreleasedCpIdx: 0, chunks: [],
			nextUnreleasedChunkIdx: 0, ended: false, endReason: "", endReleased: false,
		});
		this.flush(now, send);
		return true;
	}

	checkpoint(cp: RoundCheckpoint, now: number) {
		const set = this.current!;
		if (set.checkpoints.some(c => c.checkpoint.from_tick === cp.from_tick)) return true;
		if (!this.reserve(512)) return false;
		set.bytes += 512;
		const releaseAt = Math.max(set.lastChunkReleaseAt, Math.min(now + set.delayMs, set.pacedAnchorMs + cp.from_tick * GBA_TICK_MS));
		set.checkpoints.push({ checkpoint: cp, releaseAt, released: false });
		return true;
	}

	append(from_tick: number, count: number, data_b64: string, now: number, send: Send) {
		const set = this.current!;
		const bytes = data_b64.length * 2 + 160;
		if (data_b64.length > MAX_CHUNK_B64_BYTES || set.chunks.length >= MAX_CHUNKS_PER_SET || !this.reserve(bytes)) return false;
		set.bytes += bytes;
		set.nextExpectedTick = from_tick + count;
		const releaseAt = schedulePacedRelease(set, set.nextExpectedTick, now, set.delayMs);
		set.chunks.push({ from_tick, count, data_b64, releaseAt, released: false });
		this.flush(now, send);
		return true;
	}

	finish(reason: string, now: number, send: Send) {
		const set = this.current;
		if (set && !set.ended) {
			set.ended = true;
			set.endReason = reason;
			set.endReleaseAt = Math.max(now + set.delayMs, set.lastChunkReleaseAt);
		}
		this.flush(now, send);
	}

	flush(now: number, send: Send) {
		if (now >= this.expires) this.expire();
		while (this.pending.length) {
			const head = this.pending[0];
			release(head, now, send);
			if (!head.endReleased) break;
			this.expire();
			this.last = this.pending.shift();
			this.expires = now + HISTORY_MS;
		}
	}

	snapshot(resume?: WatcherResumeCursor) {
		return snapshot(this.pending[0], resume);
	}

	history(id: number) {
		const head = this.pending[0];
		if (head?.setId === id) return head;
		return this.last?.setId === id ? this.last : undefined;
	}
}
