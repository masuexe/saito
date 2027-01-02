//! Spectator mode for Play:
//! - [`HostPublisher`]: streams settled ticks from the room host's match to the
//!   signaling server's `/spectate/host/<CODE>` relay without interfering with
//!   P1/P2 WebRTC rollback netplay.
//! - [`WatchSession`]: connects to `/spectate/watch/<CODE>`, follows a room
//!   across lobby waiting and multiple sets, handles mid-match catch-up, and
//!   renders live frames & audio through `saito_frontend::viewer::Viewer`.
//! - [`DirectoryClient`]: subscribes to `/spectate/list` for the public live
//!   matches list.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use saito_battle::Content;
use saito_battle::content::BackgroundId;
use saito_battle::setup::{BattleSettings, SetScore};
use saito_content_api::StageHandle;
use saito_frontend::game::{Enhancements, Loaded, Sound};
use saito_frontend::lobby::Agreement;
use saito_frontend::replay::{RecordedRoundStart, Recorder};
use saito_frontend::viewer::Viewer;
use saito_match::RoundStart;
use saito_replay::{Header, Tick, TickDecoder};
use saito_signaling::spectate::{
    HostEvent, RoomMeta, RoomStage, RoomSummary, RoundCheckpoint, SetSnapshot, SpectateDirectory, SpectateHost,
    SpectateWatcher, TickChunk, Visibility, WatcherEvent, base64_decode,
};
use web_time::Instant;

use crate::shell::Shell;
use crate::stage::Surface;
use crate::spectate::{Tail, WatchEvents};

/// How often the host flushes pending ticks to the relay (even if fewer than
/// `BATCH_TICKS` accumulated).
const FLUSH_INTERVAL: Duration = Duration::from_millis(100);
/// Batch size before flushing immediately (~100ms at 59.73 Hz).
const BATCH_TICKS: u32 = 6;
/// How many silent ticks a mid-match spectator runs per UI frame while catching up.
/// Kept at 30 (~30x real-time) so mobile UI stays responsive during catch-up.
const CATCHUP_TICKS_PER_FRAME: u32 = 30;
/// Enter silent catch-up mode when lag exceeds `viewer.live_catchup_margin()` by more than this many ticks (~2.5s).
const CATCHUP_START_EXTRA: u32 = 150;
/// Supported anti-ghosting delay presets (seconds).
pub const DELAY_PRESETS: [u16; 4] = [0, 5, 10, 15];
/// Minimum cooldown between gap-triggered watcher reconnects for the same missing tick.
const GAP_RECONNECT_COOLDOWN: Duration = Duration::from_secs(3);
/// Maximum gap-triggered reconnect attempts for the same missing tick before giving up on that tick.
const GAP_RECONNECT_MAX_ATTEMPTS: u8 = 3;

// ---- Host publisher ------------------------------------------------------------

/// `saito-replay` tick control bits (mirrors `saito_replay::ROUND_END` / `SET_END`).
const REPLAY_ROUND_END_BIT: u8 = 1 << 3;
const REPLAY_SET_END_BIT: u8 = 1 << 4;

#[derive(Default)]
struct SinkState {
    header_done: bool,
    header: Option<Vec<u8>>,
    /// Complete chunks split cleanly on round boundaries before `pending`.
    completed: VecDeque<(u32, Vec<u8>)>,
    /// Accumulated tick bytes since the last drain.
    pending: Vec<u8>,
    /// Number of complete tick records in `pending`.
    pending_ticks: u32,
    /// Bytes written inside the current `write_all` call before `flush()`.
    current_record: Vec<u8>,
}

struct SpectateSink {
    state: Arc<Mutex<SinkState>>,
}

impl Write for SpectateSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Ok(mut s) = self.state.lock() {
            s.current_record.extend_from_slice(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Ok(mut s) = self.state.lock() {
            if s.current_record.is_empty() {
                return Ok(());
            }
            let bytes = std::mem::take(&mut s.current_record);
            if !s.header_done {
                s.header_done = true;
                s.header = Some(bytes);
            } else {
                let round_boundary = (bytes[0] & REPLAY_ROUND_END_BIT) != 0 && (bytes[0] & REPLAY_SET_END_BIT) == 0;
                s.pending.extend_from_slice(&bytes);
                s.pending_ticks += 1;
                if round_boundary {
                    let count = s.pending_ticks;
                    let chunk = std::mem::take(&mut s.pending);
                    s.pending_ticks = 0;
                    s.completed.push_back((count, chunk));
                }
            }
        }
        Ok(())
    }
}

/// Host-side spectator publisher attached to an invite room.
pub struct HostPublisher {
    host: SpectateHost,
    visibility: Visibility,
    delay_secs: u16,
    spectators: u32,
    set_id: u32,
    sent_ticks: u32,
    active_sink: Option<Arc<Mutex<SinkState>>>,
    pending_checkpoints: VecDeque<RoundCheckpoint>,
    last_flush: Instant,
    last_meta: Option<RoomMeta>,
    card: Option<saito_signaling::spectate::RoomCard>,
}

impl HostPublisher {
    pub fn start(server: &str, code: &str, peer: &str, visibility: Visibility, delay_secs: u16) -> HostPublisher {
        HostPublisher {
            host: SpectateHost::connect(server, code, peer),
            visibility,
            delay_secs,
            spectators: 0,
            set_id: 0,
            sent_ticks: 0,
            active_sink: None,
            pending_checkpoints: VecDeque::new(),
            last_flush: Instant::now(),
            last_meta: None,
            card: None,
        }
    }

    pub fn visibility(&self) -> Visibility {
        self.visibility
    }

    pub fn set_visibility(&mut self, visibility: Visibility) {
        self.visibility = visibility;
        if visibility == Visibility::Off {
            self.active_sink = None;
            self.pending_checkpoints.clear();
            self.publish_meta(RoomMeta { visibility, ..RoomMeta::default() });
        }
    }

    pub fn delay_secs(&self) -> u16 {
        self.delay_secs
    }

    pub fn set_delay_secs(&mut self, secs: u16) {
        self.delay_secs = secs;
    }

    pub fn spectators(&self) -> u32 {
        self.spectators
    }

    /// Create a `Recorder` whose header and settled ticks stream directly to this publisher.
    pub fn make_recorder(&mut self, content: &Arc<Content>, agreed: &Agreement, when: u64) -> Option<Recorder> {
        if self.visibility == Visibility::Off {
            return None;
        }
        self.set_id = self.set_id.wrapping_add(1).max(1);
        self.sent_ticks = 0;
        self.card = None;
        self.pending_checkpoints.clear();
        let state = Arc::new(Mutex::new(SinkState::default()));
        let sink = SpectateSink { state: state.clone() };
        match Recorder::of_agreement(Box::new(sink), content, agreed, when) {
            Ok(recorder) => {
                self.active_sink = Some(state);
                self.last_flush = Instant::now();
                Some(recorder)
            }
            Err(why) => {
                crate::errors::log("starting spectator stream recorder", &why);
                None
            }
        }
    }

    pub fn update_card(&mut self, b: &saito_battle::Battle) {
        use saito_battle::kinds::player;
        use saito_signaling::spectate::{RoomCard, RoomFace};
        if self.active_sink.is_none() || !crate::canary::IS_CANARY {
            return;
        }
        let (Some(left), Some(right)) = (b.player(0), b.player(1)) else { return };
        let actors = [left, right];
        // Keep the starting form, even when the battle later changes form.
        let faces = self.card.and_then(|c| c.faces).unwrap_or_else(|| [0u8, 1].map(|side| {
            let stats = &b.stats[side as usize];
            RoomFace {
                navi: stats.navi.0,
                form: stats.form.0,
                emotion: player::emotion(b, side).0,
                variant: player::face_variant(b, side),
                palette: b.objects.sprite(actors[side as usize]).look.palette,
            }
        }));
        self.card = Some(RoomCard {
            hp: actors.map(|actor| b.objects.get(actor).hp),
            faces: Some(faces),
            round: Some(b.round.round.max(1).into()),
            score: Some([b.round.wins, b.round.losses]),
        });
    }

    /// Queue a round >= 2 transition checkpoint so late-joining spectators start at the new round.
    pub fn push_round_start(&mut self, rs: &RecordedRoundStart) {
        self.pending_checkpoints.push_back(RoundCheckpoint {
            from_tick: rs.from_tick,
            stage: rs.start.settings.stage.0 as u32,
            background: rs.start.settings.background.0,
            effects: rs.start.settings.effects,
            wins: rs.start.score.wins,
            losses: rs.start.score.losses,
            round: rs.start.score.round,
            max_combo: rs.start.score.max_combo,
            console_rng: rs.start.console_rng,
            console_frames: rs.start.console_frames,
            prev_inputs: rs.prev_inputs,
            prev_delays: rs.prev_delays,
        });
    }

    /// Flush any remaining ticks and end the active set on the relay.
    pub fn end_set(&mut self, reason: &str) {
        self.flush_sink(true);
        self.pending_checkpoints.clear();
        if self.active_sink.take().is_some() {
            self.host.end_set(self.set_id, reason);
        }
    }

    /// Poll the host socket, send metadata updates on change, and flush batched ticks.
    pub fn poll(&mut self, now: Instant, mut meta: RoomMeta) {
        meta.visibility = self.visibility;
        meta.delay_secs = self.delay_secs;
        self.publish_meta(meta);
        self.flush_sink(now.saturating_duration_since(self.last_flush) >= FLUSH_INTERVAL);
        while let Some(ev) = self.host.poll(now) {
            match ev {
                HostEvent::Connected { spectators } => self.spectators = spectators,
                HostEvent::Spectators(n) => self.spectators = n,
                HostEvent::Refused { reason, message } => {
                    crate::errors::log("spectate host refused", &format_args!("{reason:?}: {message}"));
                }
            }
        }
    }

    fn publish_meta(&mut self, meta: RoomMeta) {
        let meta = if self.visibility == Visibility::Off {
            RoomMeta { visibility: Visibility::Off, ..RoomMeta::default() }
        } else {
            meta
        };
        if self.last_meta.as_ref() != Some(&meta) {
            self.last_meta = Some(meta.clone());
            self.host.update_meta(meta);
        }
    }

    fn flush_sink(&mut self, force: bool) {
        let Some(state) = &self.active_sink else { return };
        let Ok(mut s) = state.lock() else { return };
        if let Some(header) = s.header.take() {
            self.host.start_set(self.set_id, &header);
        }
        while let Some((count, bytes)) = s.completed.pop_front() {
            let from = self.sent_ticks;
            self.sent_ticks += count;
            self.last_flush = Instant::now();
            // Only the last batch drained can carry this frame's settled state.
            let card = if s.completed.is_empty() && s.pending_ticks == 0 { self.card } else { None };
            self.host.send_ticks_with_card(self.set_id, from, count, &bytes, card);
            while self.pending_checkpoints.front().is_some_and(|cp| cp.from_tick <= self.sent_ticks) {
                let cp = self.pending_checkpoints.pop_front().expect("checked front");
                self.host.send_checkpoint(self.set_id, cp);
            }
        }
        if s.pending_ticks >= BATCH_TICKS || (force && s.pending_ticks > 0) {
            let count = s.pending_ticks;
            let bytes = std::mem::take(&mut s.pending);
            s.pending_ticks = 0;
            let from = self.sent_ticks;
            self.sent_ticks += count;
            self.last_flush = Instant::now();
            self.host.send_ticks_with_card(self.set_id, from, count, &bytes, self.card);
        }
        while self.pending_checkpoints.front().is_some_and(|cp| cp.from_tick <= self.sent_ticks) {
            let cp = self.pending_checkpoints.pop_front().expect("checked front");
            self.host.send_checkpoint(self.set_id, cp);
        }
    }

    pub fn close(&mut self) {
        self.end_set("host-left");
        self.host.close();
    }
}

// ---- Watcher session -----------------------------------------------------------

/// High-level update returned by [`WatchSession::poll`].
pub enum WatchUpdate {
    /// Still watching normally.
    Active,
    /// Room closed cleanly (host left or disabled spectating).
    Closed(String),
    /// Connection refused or timed out.
    Failed(saito_signaling::Error),
}

/// Timeout waiting for the signaling server to respond to `RequestHistory`.
const HISTORY_TIMEOUT: Duration = Duration::from_secs(5);

/// Raw `saito-replay` byte buffer accumulated while spectating a set (`S-121`).
/// Supports both Round 1 spectators and mid-match (R2+) joiners whose tick-0 prefix
/// is backfilled on demand via `RequestHistory` -> `SetHistory`.
#[derive(Clone, Debug)]
struct SpectateReplayBuffer {
    set_id: u32,
    game: String,
    when: u64,
    header_raw: Vec<u8>,
    /// Raw tick chunk bytes keyed by `from_tick` so history backfill merges deduplicatedly.
    chunks: BTreeMap<u32, (u32, Vec<u8>)>,
    /// Whether tick 0 has been received (immediately true when joining at R1; true after `SetHistory` backfill).
    has_start: bool,
    /// Path already written to disk if the spectator clicked Save; updated with subsequent ticks on set end / leave.
    saved_path: Option<PathBuf>,
    /// Number of contiguous ticks last written to `saved_path`.
    saved_ticks: u32,
}

impl SpectateReplayBuffer {
    fn new(set_id: u32, game: String, when: u64, header_raw: Vec<u8>, joined_from_start: bool) -> Self {
        Self {
            set_id,
            game,
            when,
            header_raw,
            chunks: BTreeMap::new(),
            has_start: joined_from_start,
            saved_path: None,
            saved_ticks: 0,
        }
    }

    fn push_chunk(&mut self, from_tick: u32, count: u32, raw: Vec<u8>) {
        if count == 0 || raw.is_empty() {
            return;
        }
        if from_tick == 0 {
            self.has_start = true;
        }
        self.chunks.entry(from_tick).or_insert((count, raw));
    }

    fn merge_history(&mut self, header_raw: Vec<u8>, chunks: &[TickChunk]) {
        if header_raw != self.header_raw {
            return;
        }
        let mut decoder = TickDecoder::new();
        let mut checked = Vec::new();
        for c in chunks {
            let Ok(raw) = base64_decode(&c.data_b64) else { return };
            if c.from_tick as usize != decoder.count() || c.count == 0 || decoder.decode_counted_chunk(&raw, c.count).is_err() {
                return;
            }
            checked.push((c.from_tick, c.count, raw));
        }
        for (from, count, raw) in checked {
            self.push_chunk(from, count, raw);
        }
    }

    /// Assemble a complete contiguous `.bin` replay starting at tick 0, returning `(bytes, tick_count)`.
    fn assemble_bytes(&self) -> Option<(Vec<u8>, u32)> {
        if !self.has_start || self.header_raw.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(self.header_raw.len() + self.chunks.values().map(|(_, b)| b.len()).sum::<usize>());
        out.extend_from_slice(&self.header_raw);
        let mut expected_tick = 0u32;
        for (&from_tick, (count, raw)) in &self.chunks {
            if from_tick < expected_tick {
                // Already covered by an earlier overlapping chunk.
                continue;
            }
            if from_tick > expected_tick {
                // Gap in tick stream; stop at last contiguous tick so the file stays valid.
                break;
            }
            out.extend_from_slice(raw);
            expected_tick = expected_tick.saturating_add(*count);
        }
        Some((out, expected_tick))
    }

    /// Write (or update) this replay as a `.bin` file inside `dir`.
    fn write_to_dir(&mut self, dir: &Path) -> Result<PathBuf, String> {
        let (bytes, ticks) = self.assemble_bytes().ok_or_else(|| "incomplete spectate replay buffer".to_string())?;
        if let Some(existing) = &self.saved_path
            && ticks <= self.saved_ticks
        {
            return Ok(existing.clone());
        }
        saito_files::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = if let Some(existing) = &self.saved_path {
            existing.clone()
        } else {
            let stamp = chrono::DateTime::from_timestamp(self.when as i64, 0)
                .map(|t| t.with_timezone(&chrono::Local).format("%Y%m%d-%H%M%S").to_string())
                .unwrap_or_else(|| format!("{}", self.when));
            let base = format!("{stamp}-{}", self.game);
            let ext = saito_frontend::replay::EXTENSION;
            let mut candidate = dir.join(format!("{base}.{ext}"));
            let mut n = 2u32;
            while candidate.exists() {
                candidate = dir.join(format!("{base}-{n}.{ext}"));
                n += 1;
            }
            candidate
        };
        saito_files::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        self.saved_path = Some(path.clone());
        self.saved_ticks = ticks;
        Ok(path)
    }
}

/// Active spectator session watching a room across lobby and multiple sets.
pub struct WatchSession {
    watcher: SpectateWatcher,
    events: WatchEvents,
    code: String,
    room: Option<RoomSummary>,
    active_set_id: Option<u32>,
    /// Next expected contiguous tick index for `decoder` in `active_set_id` (used
    /// for duplicate suppression and seamless reconnect resume).
    next_tick: u32,
    decoder: TickDecoder,
    viewer: Option<Viewer>,
    pending_header: Option<(u32, Header, Option<RoundStart>)>,
    pending_ticks: Vec<Tick>,
    set_ended_remote: bool,
    set_end_since: Option<Instant>,
    /// Deferred host-disconnect close reason held while a locally synthesized
    /// host escape-forfeit sequence plays out on the spectator viewer.
    pending_close: Option<String>,
    surface: Surface,
    samples: Vec<[f32; 2]>,
    view: u8,
    both: bool,
    catching_up: bool,
    buffering_since: Option<Instant>,
    logged_divergence: bool,
    gap_resync: Option<(u32, Instant, u8)>,
    last_frame: Option<Instant>,
    problem: Option<String>,
    game: Option<String>,
    lang: String,
    lang_loaded: bool,
    enhancements: Enhancements,
    /// Accumulated replay bytes for the current (or most recently finished) watched set (`S-121`).
    replay_buf: Option<SpectateReplayBuffer>,
    /// Set ID currently awaiting `SetHistory` backfill from the server to finish saving (`S-121`).
    pending_save: Option<(u32, Instant)>,
    /// Count of seamless WebSocket reconnects absorbed without resetting the viewer.
    reconnects: u32,
    /// Opt-in `SAITO_SPECTATE_STATS` periodic diagnostic timer.
    stats_since: Option<Instant>,
}

impl WatchSession {
    pub fn connect(server: &str, code: &str, peer: &str) -> Result<WatchSession, saito_signaling::Error> {
        let watcher = SpectateWatcher::connect(server, code, peer, Duration::from_secs(20))?;
        let normalized = saito_signaling::normalize_code(code).unwrap_or_else(|| code.to_uppercase());
        Ok(WatchSession {
            watcher,
            events: WatchEvents::default(),
            code: normalized,
            room: None,
            active_set_id: None,
            next_tick: 0,
            decoder: TickDecoder::new(),
            viewer: None,
            pending_header: None,
            pending_ticks: Vec::new(),
            set_ended_remote: false,
            set_end_since: None,
            pending_close: None,
            surface: Surface::new(),
            samples: Vec::new(),
            view: 0,
            both: false,
            catching_up: false,
            buffering_since: None,
            logged_divergence: false,
            gap_resync: None,
            last_frame: None,
            problem: None,
            game: None,
            lang: String::new(),
            lang_loaded: false,
            enhancements: Enhancements::NONE,
            replay_buf: None,
            pending_save: None,
            reconnects: 0,
            stats_since: std::env::var_os("SAITO_SPECTATE_STATS").map(|_| Instant::now()),
        })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn room(&self) -> Option<&RoomSummary> {
        self.room.as_ref()
    }

    pub fn in_battle(&self) -> bool {
        self.viewer.is_some()
    }

    /// Live playback indicator for the spectator HUD:
    /// `0` = live/delay, `1` = catching up, `2` = buffering, `3` = reconnecting.
    pub fn live_state(&self, now: Instant) -> i32 {
        crate::spectate::live_state(self.watcher.is_reconnecting(), self.catching_up, self.buffering_since, now)
    }

    pub fn view(&self) -> u8 {
        self.view
    }

    pub fn both(&self) -> bool {
        self.both
    }

    pub fn extra_buttons(&self) -> bool {
        self.viewer.as_ref().is_some_and(|v| v.battle().game_rules().extra_buttons())
    }

    /// Current battle tick's input bitmasks ordered for the spectator's active view:
    /// `[watched_or_p1, other_or_p2]`.
    pub fn held_inputs(&self) -> Option<[u16; 2]> {
        let viewer = self.viewer.as_ref()?;
        let inputs = &viewer.battle().inputs;
        Some(spectate_held_order([inputs[0].held, inputs[1].held], self.view, self.both, viewer.battle().button_mask()))
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Spectator replay saving UI state (`S-121`):
    /// `0` = no set available, `1` = ready to save, `2` = fetching full history, `3` = saved.
    pub fn save_state(&self) -> i32 {
        let Some(buf) = &self.replay_buf else { return 0 };
        if self.pending_save.is_some_and(|(id, _)| id == buf.set_id) {
            return 2;
        }
        if buf.saved_path.is_some() {
            return 3;
        }
        // Once the signaling link has closed for a pending host-disconnect escape tail,
        // mid-set joiners without tick 0 can no longer fetch full history.
        if self.pending_close.is_some() && !buf.has_start {
            return 0;
        }
        1
    }

    /// Save the current (or just-finished) watched set into the local Replays library (`S-121`).
    /// For mid-match (R2+) joiners, requests full tick history from the signaling server and writes
    /// the complete `.bin` file automatically once received.
    pub fn save_replay(&mut self) -> bool {
        let Some(buf) = &mut self.replay_buf else { return false };
        if buf.saved_path.is_some() {
            // Already saved; flush any newer ticks if available.
            let _ = buf.write_to_dir(&crate::replays::folder());
            return false;
        }
        if buf.has_start {
            match buf.write_to_dir(&crate::replays::folder()) {
                Ok(_) => true,
                Err(why) => {
                    crate::errors::log("saving spectated replay", &why);
                    false
                }
            }
        } else {
            let set_id = buf.set_id;
            if self.watcher.request_history(set_id) {
                self.pending_save = Some((set_id, Instant::now()));
                true
            } else {
                false
            }
        }
    }

    fn flush_saved_replay(&mut self) {
        if let Some(buf) = &mut self.replay_buf
            && buf.saved_path.is_some()
            && buf.has_start
            && let Err(why) = buf.write_to_dir(&crate::replays::folder())
        {
            crate::errors::log("updating saved spectated replay", &why);
        }
    }

    pub fn set_view(&mut self, side: u8) {
        self.view = side & 1;
        self.both = false;
        if let Some(v) = &mut self.viewer {
            v.set_both(false);
            v.set_view(self.view);
            self.surface.stale = true;
        }
    }

    pub fn set_both(&mut self, both: bool) {
        self.both = both;
        if let Some(v) = &mut self.viewer {
            v.set_both(both);
            self.surface.stale = true;
        }
    }

    pub fn mark_stale(&mut self) {
        self.surface.stale = true;
    }

    pub fn close(&mut self) {
        self.flush_saved_replay();
        self.watcher.set_resume_cursor(None);
        self.watcher.close();
        self.events = WatchEvents::default();
        self.viewer = None;
        self.game = None;
        self.active_set_id = None;
        self.next_tick = 0;
        self.pending_header = None;
        self.pending_ticks.clear();
        self.pending_save = None;
        self.buffering_since = None;
        self.logged_divergence = false;
        self.gap_resync = None;
        self.pending_close = None;
    }

    /// Synthesize a local host escape-forfeit tail (side 0) when the host
    /// disconnects before the set ended normally. Returns true if synthesized.
    fn synthesize_host_escape(&mut self) -> bool {
        if self.set_ended_remote {
            return false;
        }
        let Some(viewer) = &mut self.viewer else {
            return false;
        };
        if viewer.result().is_some() {
            return false;
        }
        let tail = viewer.append_escape_forfeit(0, self.next_tick as u64);
        if tail.is_empty() {
            return false;
        }
        if let Some(buf) = &mut self.replay_buf
            && Some(buf.set_id) == self.active_set_id
        {
            let (prev_inputs, prev_delays) = self.decoder.prev();
            let raw = saito_replay::encode_ticks_from(prev_inputs, prev_delays, &tail);
            buf.push_chunk(self.next_tick, tail.len() as u32, raw);
            self.next_tick = self.next_tick.saturating_add(tail.len() as u32);
        }
        self.set_ended_remote = true;
        true
    }

    // The first batch can contain an entire short set while the game
    // pack is still loading. Keep its decoded input until a viewer opens.
    fn loading_with_ticks(&self) -> bool {
        self.pending_header.is_some() && !self.pending_ticks.is_empty()
    }

    // Lobby updates can already describe a different game. Don't switch
    // packs or overwrite the loading error for an outstanding set.
    fn can_preload_room(&self, game: &str) -> bool {
        self.viewer.is_none() && self.pending_header.is_none() && !game.is_empty()
    }

    fn tail(&self) -> Tail {
        let buffered = self.viewer.as_ref().is_some_and(|v| v.lag_ticks() > 0 && v.result().is_none());
        if self.set_ended_remote && (buffered || self.loading_with_ticks()) {
            Tail::Ended
        } else {
            Tail::Empty
        }
    }

    fn end_remote_set(&mut self) {
        self.flush_saved_replay();
        self.set_ended_remote = true;
        if let Some(viewer) = &mut self.viewer {
            viewer.mark_live_ended();
        } else if !self.loading_with_ticks() {
            self.pending_header = None;
            self.pending_ticks.clear();
            self.active_set_id = None;
            self.next_tick = 0;
            self.watcher.set_resume_cursor(None);
            self.set_ended_remote = false;
            self.set_end_since = None;
            self.gap_resync = None;
        }
    }

    pub fn poll(&mut self, shell: &mut Shell, now: Instant) -> WatchUpdate {
        while self.pending_close.is_none() {
            let tail = self.tail();
            match self.events.poll(tail, || self.watcher.poll(now)) {
                Ok(None) => break,
                Ok(Some(WatcherEvent::Snapshot { room, set })) => {
                    if self.can_preload_room(&room.meta.game) {
                        self.ensure_game(shell, &room.meta.game);
                    }
                    self.room = Some(room);
                    if let Some(snap) = set {
                        if !self.try_resume_set_snapshot(&snap, now) {
                            self.begin_set_snapshot(shell, snap, now);
                        }
                    } else if self.active_set_id.is_some() {
                        self.end_remote_set();
                    }
                }
                Ok(Some(WatcherEvent::RoomUpdate(room))) => {
                    if self.can_preload_room(&room.meta.game) {
                        self.ensure_game(shell, &room.meta.game);
                    }
                    self.room = Some(room);
                }
                Ok(Some(WatcherEvent::Spectators(count))) => {
                    if let Some(room) = &mut self.room {
                        room.spectators = count;
                    }
                }
                Ok(Some(WatcherEvent::SetStart { set_id, header_b64 })) => {
                    self.begin_set(shell, set_id, &header_b64, None, &[], now);
                }
                Ok(Some(WatcherEvent::Ticks { set_id, from_tick, count, data_b64 })) => {
                    if self.active_set_id == Some(set_id) {
                        self.ingest_chunk(from_tick, count, &data_b64, true, now);
                    }
                }
                Ok(Some(WatcherEvent::SetHistory { set_id, header_b64, chunks })) => {
                    if let Some(buf) = &mut self.replay_buf
                        && buf.set_id == set_id
                    {
                        let header_raw = base64_decode(&header_b64).unwrap_or_default();
                        buf.merge_history(header_raw, &chunks);
                        if self.pending_save.is_some_and(|(id, _)| id == set_id) {
                            self.pending_save = None;
                            if let Err(why) = buf.write_to_dir(&crate::replays::folder()) {
                                crate::errors::log("saving spectated replay history", &why);
                            } else {
                                shell.sound.play(crate::sound::Cue::Pick);
                            }
                        } else if buf.saved_path.is_some() {
                            let _ = buf.write_to_dir(&crate::replays::folder());
                        }
                    }
                }
                Ok(Some(WatcherEvent::SetEnd { set_id, reason })) => {
                    if self.active_set_id == Some(set_id) {
                        if matches!(reason.as_str(), "host-disconnected" | "host-left") {
                            self.synthesize_host_escape();
                        }
                        self.end_remote_set();
                    }
                }
                Ok(Some(WatcherEvent::Closed(reason))) => {
                    if matches!(reason.as_str(), "host-disconnected" | "host-left") && self.synthesize_host_escape() {
                        self.pending_close = Some(reason);
                        break;
                    }
                    self.close();
                    return WatchUpdate::Closed(reason);
                }
                Err(err) => {
                    self.close();
                    return WatchUpdate::Failed(err);
                }
            }
        }

        // Clear timed-out `RequestHistory` requests (e.g., if connected to an older server).
        if let Some((_, since)) = self.pending_save
            && now.saturating_duration_since(since) >= HISTORY_TIMEOUT
        {
            self.pending_save = None;
            shell.sound.play(crate::sound::Cue::Refused);
        }

        // If waiting for the match's game pack to finish loading, try opening the viewer now.
        if self.viewer.is_none()
            && let Some((set_id, header, start_round)) = self.pending_header.take()
        {
            if !self.try_open_viewer(shell, set_id, header, start_round)
                && self.pending_header.is_none() && self.set_ended_remote
            {
                // Loading failed permanently. Let the next set through.
                self.end_remote_set();
            }
        }

        // Advance and present the active viewer.
        self.sync_presentation(shell);
        if let Some(viewer) = &mut self.viewer {
            let (music, effects) = shell.sound.battle_levels();
            viewer.set_sound_levels(music, effects);

            let mut played = 0;
            if self.catching_up {
                let still_behind = viewer.catch_up_step(CATCHUP_TICKS_PER_FRAME, viewer.live_catchup_margin());
                if !still_behind {
                    self.catching_up = false;
                    self.last_frame = Some(now);
                }
                self.surface.stale = true;
            } else {
                let dt = self.last_frame.map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
                self.last_frame = Some(now);
                let (ran, audio_frames) = viewer.advance_live_frame(dt);
                viewer.take_samples(&mut self.samples);
                played = audio_frames;
                self.surface.stale |= ran > 0;
                if !self.set_ended_remote && viewer.lag_ticks() > viewer.live_catchup_margin() + CATCHUP_START_EXTRA {
                    self.catching_up = true;
                }
            }
            if played == 0 {
                self.samples.clear();
            }
            // Always submit a frame's tick count (including 0 while catching up or on >60Hz frames
            // with no new GBA tick) so `App::run` keeps title music suppressed.
            shell.play_samples(&mut self.samples, played);

            shell.show_surface(&mut self.surface, true, |size, buffer, width, height| {
                viewer.renderer().size = size;
                viewer.present(buffer, width, height);
            });

            if !self.catching_up && viewer.live_buffering() {
                self.buffering_since.get_or_insert(now);
            } else {
                self.buffering_since = None;
            }
            if !self.logged_divergence
                && let Some(div) = viewer.diverged()
            {
                self.logged_divergence = true;
                crate::errors::log("spectate playback diverged", &div);
            }
            if let Some(detail) = viewer.stopped().map(str::to_string) {
                crate::errors::log("spectate playback stopped", &detail);
                if let Some(reason) = self.pending_close.take() {
                    self.close();
                    return WatchUpdate::Closed(reason);
                }
                self.flush_saved_replay();
                self.viewer = None;
                self.game = None;
                self.active_set_id = None;
                self.next_tick = 0;
                self.watcher.set_resume_cursor(None);
                self.set_ended_remote = false;
                self.set_end_since = None;
                self.catching_up = false;
                self.buffering_since = None;
                self.logged_divergence = false;
                self.gap_resync = None;
                self.problem = Some(crate::errors::UserError::Other.line(&shell.ui()));
                if let Some(room) = &mut self.room {
                    room.meta.stage = RoomStage::Lobby;
                }
                return WatchUpdate::Active;
            }

            // After remote set end and buffer drained (+ brief pause), return to spectator lobby.
            if self.set_ended_remote && (viewer.lag_ticks() == 0 || viewer.result().is_some()) {
                let since = *self.set_end_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= Duration::from_secs(2) {
                    if let Some(reason) = self.pending_close.take() {
                        self.close();
                        return WatchUpdate::Closed(reason);
                    }
                    self.flush_saved_replay();
                    self.viewer = None;
                    self.game = None;
                    self.active_set_id = None;
                    self.next_tick = 0;
                    self.watcher.set_resume_cursor(None);
                    self.set_ended_remote = false;
                    self.set_end_since = None;
                    self.catching_up = false;
                    self.buffering_since = None;
                    self.logged_divergence = false;
                    self.gap_resync = None;
                    if let Some(room) = &mut self.room {
                        room.meta.stage = RoomStage::Lobby;
                    }
                }
            }
            if let Some(since) = &mut self.stats_since
                && now.saturating_duration_since(*since) >= Duration::from_secs(1)
                && let Some(viewer) = &self.viewer
            {
                let st = viewer.live_stats();
                eprintln!(
                    "spectate stats: ahead={} target={} rate={:.3}x jitter={:.1} underruns={} reconnects={} buffering={}",
                    st.ahead, st.target, st.rate, st.jitter_peak, st.underruns, self.reconnects, st.buffering
                );
                *since = now;
            }
        }

        WatchUpdate::Active
    }

    fn sync_presentation(&mut self, shell: &Shell) {
        let (Some(viewer), Some(game)) = (&mut self.viewer, self.game.as_deref()) else { return };
        let Some(ready) = shell.games.ready(game) else { return };
        let lang = shell.i18n.code;
        let lang_loaded = ready.has_language(lang);
        let enhancements = shell.effective_enhancements();
        if self.lang != lang || self.lang_loaded != lang_loaded || self.enhancements != enhancements {
            viewer.set_language(&ready.graphics(lang));
            viewer.set_enhancements(enhancements, ready.loaded.font_in(lang));
            self.lang = lang.to_string();
            self.lang_loaded = lang_loaded;
            self.enhancements = enhancements;
            self.surface.stale = true;
        }
    }

    fn begin_set_snapshot(&mut self, shell: &mut Shell, snap: SetSnapshot, now: Instant) {
        self.begin_set(shell, snap.set_id, &snap.header_b64, snap.checkpoint, &snap.chunks, now);
    }

    /// Seamlessly continue an already-open viewer after a transient WebSocket reconnect
    /// when `snap` belongs to the active set and carries contiguous chunks from `self.next_tick`
    /// (works both with new servers sending delta snapshots and older servers sending full snapshots).
    fn try_resume_set_snapshot(&mut self, snap: &SetSnapshot, now: Instant) -> bool {
        if self.active_set_id != Some(snap.set_id) || (self.viewer.is_none() && self.pending_header.is_none()) {
            return false;
        }
        if snap.checkpoint.is_some_and(|cp| cp.from_tick > self.next_tick) {
            return false;
        }
        let first_unseen = snap.chunks.iter().find(|c| c.from_tick.saturating_add(c.count) > self.next_tick);
        if let Some(first) = first_unseen
            && first.from_tick != self.next_tick
        {
            return false;
        }
        self.reconnects = self.reconnects.saturating_add(1);
        for chunk in &snap.chunks {
            self.ingest_chunk(chunk.from_tick, chunk.count, &chunk.data_b64, false, now);
        }
        true
    }

    fn begin_set(&mut self, shell: &mut Shell, set_id: u32, header_b64: &str, checkpoint: Option<RoundCheckpoint>, chunks: &[TickChunk], now: Instant) {
        self.flush_saved_replay();
        self.viewer = None;
        self.game = None;
        self.pending_header = None;
        self.pending_ticks.clear();
        self.pending_save = None;
        self.buffering_since = None;
        self.logged_divergence = false;
        self.gap_resync = None;
        let start_round = checkpoint.map(|cp| {
            self.decoder = TickDecoder::with_state(cp.prev_inputs, cp.prev_delays, cp.from_tick as usize);
            RoundStart {
                settings: BattleSettings {
                    stage: StageHandle(cp.stage as u16),
                    background: BackgroundId(cp.background),
                    effects: cp.effects,
                },
                score: SetScore {
                    wins: cp.wins,
                    losses: cp.losses,
                    round: cp.round,
                    max_combo: cp.max_combo,
                },
                console_rng: cp.console_rng,
                console_frames: cp.console_frames,
            }
        });
        if start_round.is_none() {
            self.decoder = TickDecoder::new();
        }
        self.active_set_id = Some(set_id);
        self.next_tick = checkpoint.map_or(0, |cp| cp.from_tick);
        self.watcher.set_resume_cursor(Some((set_id, self.next_tick)));
        self.set_ended_remote = false;
        self.set_end_since = None;
        self.catching_up = false;
        self.last_frame = None;
        self.problem = None;

        let raw = match base64_decode(header_b64) {
            Ok(b) => b,
            Err(why) => {
                crate::errors::log("decoding spectate stream header", &why);
                self.problem = Some(crate::errors::UserError::ReplayDamaged.line(&shell.ui()));
                return;
            }
        };
        let header = match Header::read(&raw) {
            Ok(h) => h,
            Err(why) => {
                crate::errors::log("reading spectate stream header", &why);
                self.problem = Some(crate::errors::UserError::VersionMismatch.line(&shell.ui()));
                return;
            }
        };
        let when = if header.info.when > 0 {
            header.info.when
        } else {
            web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
        };
        self.replay_buf = Some(SpectateReplayBuffer::new(
            set_id,
            header.head.game.clone(),
            when,
            raw,
            start_round.is_none(),
        ));
        for chunk in chunks {
            self.ingest_chunk(chunk.from_tick, chunk.count, &chunk.data_b64, false, now);
        }
        self.try_open_viewer(shell, set_id, header, start_round);
    }

    fn ingest_chunk(&mut self, from_tick: u32, count: u32, data_b64: &str, allow_gap_reconnect: bool, now: Instant) {
        // Ignore already-decoded duplicate chunks (e.g. from older servers on reconnect).
        if from_tick.saturating_add(count) <= self.next_tick {
            return;
        }
        // Refuse out-of-order gaps that would corrupt `TickDecoder`'s delta state, and
        // request an incremental resume snapshot from `self.next_tick` on forward gaps.
        if from_tick != self.next_tick {
            if allow_gap_reconnect && from_tick > self.next_tick {
                let should_retry = match self.gap_resync {
                    Some((tick, last, attempts)) if tick == self.next_tick => {
                        attempts < GAP_RECONNECT_MAX_ATTEMPTS && now.saturating_duration_since(last) >= GAP_RECONNECT_COOLDOWN
                    }
                    _ => true,
                };
                if should_retry {
                    let attempts = match self.gap_resync {
                        Some((tick, _, a)) if tick == self.next_tick => a + 1,
                        _ => 1,
                    };
                    self.gap_resync = Some((self.next_tick, now, attempts));
                    crate::errors::log(
                        "spectate tick gap",
                        &format_args!(
                            "set={:?} expected={} got={} count={} (reconnect attempt {attempts}/{GAP_RECONNECT_MAX_ATTEMPTS})",
                            self.active_set_id, self.next_tick, from_tick, count
                        ),
                    );
                    self.watcher.force_reconnect(now);
                }
            }
            return;
        }
        let Ok(raw) = base64_decode(data_b64) else { return };
        let Ok(ticks) = self.decoder.decode_counted_chunk(&raw, count) else { return };
        if let Some(buf) = &mut self.replay_buf
            && self.active_set_id == Some(buf.set_id)
        {
            buf.push_chunk(from_tick, count, raw);
        }
        self.gap_resync = None;
        self.next_tick = self.next_tick.saturating_add(ticks.len() as u32);
        if let Some(set_id) = self.active_set_id {
            self.watcher.set_resume_cursor(Some((set_id, self.next_tick)));
        }
        if let Some(viewer) = &mut self.viewer {
            viewer.push_ticks(&ticks);
        } else {
            self.pending_ticks.extend(ticks);
        }
    }

    fn ensure_game(&mut self, shell: &mut Shell, game: &str) -> bool {
        if shell.games.ready(game).is_some() {
            if shell.game() != Some(game) {
                shell.select_game(game);
            }
            return true;
        }
        if shell.games.playable().iter().any(|g| g == game) {
            shell.select_game(game);
        } else {
            let ui = shell.ui();
            self.problem = Some(
                slint::ComponentHandle::global::<saito_ui::PlayView>(&ui)
                    .invoke_watch_game_missing(Shell::game_name(game).into())
                    .into(),
            );
        }
        false
    }

    fn try_open_viewer(&mut self, shell: &mut Shell, set_id: u32, header: Header, start_round: Option<RoundStart>) -> bool {
        let game = header.head.game.clone();
        if !self.ensure_game(shell, &game) {
            if self.problem.is_none() {
                self.pending_header = Some((set_id, header, start_round));
            }
            return false;
        }
        let Some(ready) = shell.games.ready(&game) else { return false };
        let lang = shell.i18n.code;
        let lang_loaded = ready.has_language(lang);
        if !lang_loaded {
            shell.games.load_language(lang, |id, lang, graphics| {
                crate::with_app(move |app| {
                    app.shell.games.language(&id, &lang, graphics);
                    if app.shell.i18n.code == lang {
                        app.shell.show_language();
                    }
                })
            });
        }
        let enhancements = shell.effective_enhancements();
        let localized = Loaded {
            game: ready.loaded.game.clone(),
            graphics: ready.graphics(lang),
            enhancements,
            font: ready.loaded.font_in(lang).filter(|_| enhancements.wants_font()),
            sound: ready.loaded.sound.as_ref().map(|s| Sound {
                bank: s.bank.clone(),
                ds_bank: s.ds_bank.clone(),
                ds_voices: s.ds_voices.clone(),
                songs: s.songs.clone(),
                report: Default::default(),
            }),
        };
        let music = crate::music::round_music(&shell.games, &ready, &crate::music::Music::Background);
        match Viewer::open_live_at(&localized, header, Some(self.view), music, start_round) {
            Ok(mut viewer) => {
                viewer.set_both(self.both);
                if !self.pending_ticks.is_empty() {
                    let ticks = std::mem::take(&mut self.pending_ticks);
                    viewer.push_ticks(&ticks);
                }
                if self.set_ended_remote {
                    viewer.mark_live_ended();
                }
                self.catching_up = !self.set_ended_remote && viewer.lag_ticks() > viewer.live_catchup_margin() + CATCHUP_START_EXTRA;
                self.surface = Surface::new();
                self.surface.stale = true;
                self.viewer = Some(viewer);
                self.game = Some(game);
                self.lang = lang.to_string();
                self.lang_loaded = lang_loaded;
                self.enhancements = enhancements;
                self.problem = None;
                true
            }
            Err(refused) => {
                self.problem = Some(crate::errors::UserError::of_refusal("watching a match", &refused).line(&shell.ui()));
                false
            }
        }
    }
}

// ---- Public directory client ---------------------------------------------------

/// Live directory of public spectatable rooms.
#[derive(Default)]
pub struct DirectoryClient {
    dir: Option<SpectateDirectory>,
    rooms: Vec<RoomSummary>,
    #[cfg(pon)]
    pub(super) poses: [std::cell::OnceCell<[slint::Image; 2]>; 2],
    loading: bool,
}

impl DirectoryClient {
    pub fn open(&mut self, server: &str) {
        self.dir = Some(SpectateDirectory::connect(server));
        // Keep stale rooms out of the list and code lookup until the new snapshot arrives.
        self.rooms.clear();
        #[cfg(pon)]
        for pose in &mut self.poses {
            pose.take();
        }
        self.loading = true;
    }

    pub fn close(&mut self) {
        if let Some(mut dir) = self.dir.take() {
            dir.close();
        }
        self.loading = false;
    }

    pub fn is_open(&self) -> bool {
        self.dir.is_some()
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    pub fn rooms(&self) -> &[RoomSummary] {
        &self.rooms
    }

    pub fn refresh(&mut self) {
        if let Some(dir) = &mut self.dir {
            self.loading = true;
            dir.refresh();
        }
    }

    /// Returns `true` when the room list or loading state changed.
    pub fn poll(&mut self, now: Instant) -> bool {
        let Some(dir) = &mut self.dir else { return false };
        let was_loading = self.loading;
        let mut changed = false;
        loop {
            match dir.poll(now) {
                Ok(Some(rooms)) => {
                    self.loading = false;
                    if was_loading || self.rooms != rooms {
                        self.rooms = rooms;
                        changed = true;
                    }
                }
                Ok(None) => break,
                Err(err) => {
                    crate::errors::log("spectate directory", &err);
                    self.loading = false;
                    if was_loading {
                        changed = true;
                    }
                    break;
                }
            }
        }
        changed
    }
}

/// Order two players' raw input bitmasks for the spectator's active view:
/// P1 or Both shows `[P1, P2]`; P2 shows `[P2, P1]` (watched console on top, matching Replays).
pub(crate) fn spectate_held_order(raw: [u16; 2], view: u8, both: bool, buttons: u16) -> [u16; 2] {
    let masked = raw.map(|held| held & buttons);
    let top = if both { 0 } else { (view & 1) as usize };
    [masked[top], masked[top ^ 1]]
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_signaling::spectate::base64_encode;

    #[test]
    fn reopening_room_list_hides_old_rooms_until_the_new_snapshot() {
        let server = saito_signaling::testing::Server::start();
        let mut host = SpectateHost::connect(&server.url(), "ABC234", "host1");
        host.update_meta(RoomMeta { visibility: Visibility::Public, ..Default::default() });
        let mut directory = DirectoryClient::default();
        directory.open(&server.url());
        let deadline = Instant::now() + Duration::from_secs(3);
        while directory.rooms().is_empty() {
            assert!(Instant::now() < deadline, "public room never appeared");
            host.poll(Instant::now());
            directory.poll(Instant::now());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(directory.rooms()[0].code, "ABC234");
        directory.close();
        server.drop_spectate_room("ABC234");

        directory.open(&server.url());
        assert!(directory.loading());
        assert!(directory.rooms().is_empty());
        let deadline = Instant::now() + Duration::from_secs(3);
        while !directory.poll(Instant::now()) {
            assert!(Instant::now() < deadline, "missing initial room list on reopen");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!directory.loading());
        assert!(directory.rooms().is_empty());
    }

    #[test]
    fn only_normal_transitions_wait_for_the_last_buffered_ticks() {
        assert!(Tail::Ended.holds(&WatcherEvent::SetStart { set_id: 2, header_b64: String::new() }));
        assert!(Tail::Ended.holds(&WatcherEvent::Closed("host-left".into())));
        assert!(!Tail::Ended.holds(&WatcherEvent::Closed("disabled".into())));
        assert!(!Tail::Ended.holds(&WatcherEvent::SetHistory { set_id: 1, header_b64: String::new(), chunks: vec![] }));
    }

    #[test]
    #[ignore = "requires EXE6 in SAITO_ROMS"]
    fn room_faces_match_the_build_overview() {
        check_room_faces("exe6");
    }

    #[test]
    #[ignore = "requires OSS in SAITO_ROMS"]
    fn oss_room_faces_match_the_build_overview() {
        check_room_faces("oss");
    }

    fn check_room_faces(id: &str) {
        if !crate::canary::IS_CANARY {
            return;
        }
        use saito_frontend::game;
        let loaded = game::load(id, &game::Options { sound: false, ..Default::default() }).unwrap();
        let games = crate::games::Games::read_of(vec![(id, loaded)]);
        let ready = games.read(id).unwrap();
        let content = ready.content();
        let m = saito_match::pick::live(content, id, 123, None).unwrap();
        let mut battle = saito_match::Set::of(content, &m, 123).start();
        battle.tick(&Default::default(), Default::default());
        let server = saito_signaling::testing::Server::start();
        let mut host = HostPublisher::start(&server.url(), "ABC234", "host", Visibility::Public, 0);
        host.active_sink = Some(Default::default());
        host.update_card(&battle);
        let card = host.card.unwrap();
        assert_eq!(card.hp, [0, 1].map(|i| battle.objects.get(battle.player(i).unwrap()).hp));
        assert_eq!((card.score, card.round), (Some([0, 0]), Some(1)));
        let mut room = RoomSummary::default();
        room.meta.game = id.into();
        room.meta.content_hash = format!("{:016x}", content.hash().0);
        let mut keys = card.faces.unwrap();
        let faces = super::super::watch::exe_faces(&games, &room, keys).unwrap();
        let kit = crate::builds::kit_of(id, &ready).unwrap();
        for (index, (side, image)) in m.sides.iter().zip(faces).enumerate() {
            let checked = saito_match::build::Checked::of(content, id, side);
            let expected = kit.pictures.shown(&kit.pictures.build_face(side.navi(content), &checked));
            let actual = image.to_rgba8().unwrap();
            let home = expected.to_rgba8().unwrap();
            assert_eq!((actual.width(), actual.height()), (home.width(), home.height()));
            if index == 0 {
                assert_eq!(actual.as_bytes(), home.as_bytes());
            } else {
                let width = home.width() as usize;
                for (a, b) in actual.as_slice().chunks_exact(width).zip(home.as_slice().chunks_exact(width)) {
                    assert!(a.iter().eq(b.iter().rev()), "the right portrait should face left");
                }
            }
        }
        keys[0].navi = u16::MAX;
        assert_eq!(super::super::watch::exe_faces(&games, &room, keys).unwrap()[0].size().width, 0);
        room.meta.content_hash.clear();
        assert!(super::super::watch::exe_faces(&games, &room, keys).is_none());
    }

    fn recorded_set() -> (Vec<u8>, Vec<TickChunk>) {
        let content = saito_match::testing::exe6_content();
        let m = saito_match::pick::live(&content, "exe6", 123, None).unwrap();
        let set = saito_match::Set::of(&content, &m, 123);
        let match_bytes = saito_match::binary::match_bytes(&content, &m).unwrap();
        let head = saito_replay::Head {
            engine: env!("CARGO_PKG_VERSION").into(),
            game: "exe6".into(),
            content: content.hash().0,
            start: saito_battle::Battle::new(set.first().clone(), content.clone()).digest(),
        };
        let info = saito_replay::Info {
            when: 1_700_000_000,
            side: 0,
            kind: saito_replay::MatchKind::Online,
            open_setups: true,
            names: ["Alice".into(), "Bob".into()],
            ruleset: String::new(),
            presentation: String::new(),
            modern_players: [false, false],
        };

        // Write a real replay stream through `SpectateSink` just as `HostPublisher` does.
        let state = Arc::new(Mutex::new(SinkState::default()));
        let sink = SpectateSink { state: state.clone() };
        let mut writer = saito_replay::Writer::new(Box::new(sink), &head, &match_bytes, &info).unwrap();
        let mut all_chunks: Vec<TickChunk> = Vec::new();
        let mut next_tick = 0u32;
        for batch in 0..4u32 {
            for t in 0..10u32 {
                let tick = Tick { inputs: [batch + t, 0], delays: [2, 2], digest: None, round_ended: false, set_ended: false };
                writer.tick(&tick).unwrap();
            }
            let mut s = state.lock().unwrap();
            let count = s.pending_ticks;
            let raw = std::mem::take(&mut s.pending);
            s.pending_ticks = 0;
            all_chunks.push(TickChunk { from_tick: next_tick, count, data_b64: base64_encode(&raw) });
            next_tick += count;
        }
        let header_raw = state.lock().unwrap().header.take().unwrap();
        (header_raw, all_chunks)
    }

    #[test]
    fn set_end_while_loading_keeps_decoded_input_until_the_viewer_can_open() {
        let server = saito_signaling::testing::Server::start();
        let mut session = WatchSession::connect(&server.url(), "ABC234", "viewer").unwrap();
        let (raw, chunks) = recorded_set();
        session.active_set_id = Some(1);
        session.pending_header = Some((1, Header::read(&raw).unwrap(), None));
        for c in &chunks {
            session.ingest_chunk(c.from_tick, c.count, &c.data_b64, false, Instant::now());
        }
        session.end_remote_set();
        let next = WatcherEvent::SetStart { set_id: 2, header_b64: String::new() };
        assert!(session.tail().holds(&next));
        assert_eq!(session.pending_ticks.len(), 40);
        assert_eq!(session.next_tick, 40);
        assert!(session.pending_header.is_some());
        assert!(!session.can_preload_room("exe5"));
        assert!(!session.tail().holds(&WatcherEvent::Closed("disabled".into())));

        session.pending_header = None;
        session.end_remote_set();
        assert!(!session.tail().holds(&next));
        assert!(session.pending_ticks.is_empty());
        assert!(session.can_preload_room("exe5"));
    }

    /// Verifies that raw spectate stream chunks (including mid-match R2+ joiners whose
    /// tick-0 prefix is backfilled via `SetHistory`) assemble into a valid `.bin` replay
    /// readable and playable by `saito_frontend::replay`.
    #[test]
    fn spectate_replay_buffer_assembles_and_merges_mid_match_history() {
        let (header_raw, all_chunks) = recorded_set();
        let header_b64 = base64_encode(&header_raw);

        // Simulate a mid-match spectator who joined at chunk 2 (tick 20) and later receives `SetHistory`.
        let mut buf = SpectateReplayBuffer::new(1, "exe6".into(), 1_700_000_000, header_raw.clone(), false);
        for c in &all_chunks[2..] {
            buf.push_chunk(c.from_tick, c.count, base64_decode(&c.data_b64).unwrap());
        }
        assert!(buf.assemble_bytes().is_none(), "cannot save before tick-0 history arrives");

        let mut corrupt = all_chunks.clone();
        corrupt[1].count += 1;
        buf.merge_history(header_raw.clone(), &corrupt);
        assert!(buf.assemble_bytes().is_none());
        buf.merge_history(base64_decode(&header_b64).unwrap(), &all_chunks);
        let dir = tempfile::tempdir().unwrap();
        let path = buf.write_to_dir(dir.path()).unwrap();
        let saved_bytes = std::fs::read(&path).unwrap();
        let replay = saito_frontend::replay::Replay::read(&saved_bytes).expect("valid saito-replay file");
        assert_eq!(replay.head.game, "exe6");
        assert_eq!(replay.info.names, ["Alice", "Bob"]);
        assert_eq!(replay.ticks.len(), 40);
        assert_eq!(replay.ticks[0].inputs, [0, 0]);
        assert_eq!(replay.ticks[39].inputs, [12, 0]);
    }

    #[test]
    fn spectate_held_order_respects_view_and_the_games_button_mask() {
        use saito_battle::input::keys;
        let p1 = keys::X | 0x0011;
        let p2 = keys::Y | 0x0022;
        assert_eq!(spectate_held_order([p1, p2], 1, false, keys::GBA | keys::EXTRA), [p2, p1]);
        assert_eq!(spectate_held_order([p1, p2], 0, false, keys::GBA), [0x0011, 0x0022]);
        assert_eq!(spectate_held_order([p1, p2], 1, false, keys::GBA), [0x0022, 0x0011]);
        assert_eq!(spectate_held_order([p1, p2], 1, true, keys::GBA), [0x0011, 0x0022]);
    }
}
