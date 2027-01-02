//! Spectator relay protocol and clients over the signaling server's WebSocket.
//!
//! A room's host publishes confirmed (settled) replay headers and tick batches
//! to `/spectate/host/<CODE>?peer=<ID>&v=1`. Watchers connect to
//! `/spectate/watch/<CODE>?peer=<ID>&v=1` to receive the room's live state,
//! mid-match catch-up chunks, and subsequent ticks (held on the server for the
//! room's anti-ghosting delay). Anyone browsing live matches connects to
//! `/spectate/list?v=1` to receive the public room directory.
//!
//! All existing `/rooms` and `/reconnect` endpoints remain untouched.

use serde::{Deserialize, Serialize};
use web_time::{Duration, Instant};

use crate::platform::system::{Socket, WsEvent};
use crate::protocol::{self as signal, PING, PONG, Refusal, VERSION};
use crate::room::{Error, ErrorKind};

/// Keepalive interval for spectator sockets.
const KEEP_ALIVE: Duration = Duration::from_secs(10);
/// Time to wait for a `"pong"` reply after sending `"ping"` before reconnecting.
const PONG_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum chunks retained in the host's active-set replay journal (matches server cap).
const MAX_JOURNAL_CHUNKS: usize = 20_000;
/// Maximum reconnect backoff.
const MAX_BACKOFF: Duration = Duration::from_secs(5);

/// Who may spectate a room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Visibility {
    /// Spectators are not allowed.
    Off,
    /// Spectators with the room code may join; hidden from the public list.
    #[default]
    CodeOnly,
    /// Spectators may join by code or from the public live matches list.
    Public,
}

/// High-level phase of a room, shown to spectators and in the public list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoomStage {
    /// Waiting in the lobby (waiting for opponent or between sets).
    #[default]
    Lobby,
    /// Both players agreed on a match and are loading it.
    Loading,
    /// A set is actively being played.
    Playing,
}

/// Host-published metadata describing a spectatable room.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomMeta {
    #[serde(default)]
    pub visibility: Visibility,
    /// Server-enforced anti-ghosting delay in seconds (e.g. 0, 5, 10, 15).
    #[serde(default)]
    pub delay_secs: u16,
    /// Game pack id (e.g. `"exe6"`).
    #[serde(default)]
    pub game: String,
    /// Engine version (e.g. `"0.1.2"`).
    #[serde(default)]
    pub engine: String,
    /// Content hash encoded as 16-char lowercase hex (avoids JS number precision loss).
    #[serde(default)]
    pub content_hash: String,
    /// Ruleset label for display.
    #[serde(default)]
    pub rules: String,
    /// Player names by side `[P1, P2]`.
    #[serde(default)]
    pub names: [String; 2],
    /// Current phase of the room.
    #[serde(default)]
    pub stage: RoomStage,
    /// Current set/round score `[P1, P2]`.
    #[serde(default)]
    pub score: [u8; 2],
}

/// Local art keys only. No URLs, player builds or image bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomFace {
    pub navi: u16,
    pub form: u16,
    pub emotion: u8,
    pub variant: u8,
    pub palette: u8,
}

/// A sparse update at the end of one confirmed input batch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomCard {
    pub hp: [u16; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<[RoomFace; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<[u8; 2]>,
}

/// Public or watcher-facing summary of a spectatable room.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummary {
    pub code: String,
    #[serde(flatten)]
    pub meta: RoomMeta,
    #[serde(default)]
    pub spectators: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<RoomCard>,
}

/// One batch of `saito-replay` tick records encoded as base64.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TickChunk {
    pub from_tick: u32,
    pub count: u32,
    pub data_b64: String,
}

/// Minimal deterministic state at the start of round >= 2 so late-joining
/// spectators can start directly from the current round instead of replaying R1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundCheckpoint {
    /// First tick index of this round in the set's continuous replay stream.
    pub from_tick: u32,
    pub stage: u32,
    pub background: u16,
    pub effects: u32,
    pub wins: u8,
    pub losses: u8,
    pub round: u8,
    pub max_combo: u8,
    pub console_rng: [u32; 2],
    pub console_frames: [u32; 2],
    /// Delta-encoding baseline for `TickDecoder` immediately before `from_tick`.
    pub prev_inputs: [u32; 2],
    pub prev_delays: [u8; 2],
}

/// Active set state delivered to a watcher joining mid-set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetSnapshot {
    pub set_id: u32,
    /// Base64-encoded `saito-replay` header (`STRP`..`STCK`).
    pub header_b64: String,
    /// Latest released round checkpoint (round >= 2), if any; when present,
    /// `chunks` only contains ticks from `checkpoint.from_tick` onward.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<RoundCheckpoint>,
    #[serde(default)]
    pub chunks: Vec<TickChunk>,
}

/// Messages sent from the room host to the server on `/spectate/host/<CODE>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostToServer {
    Config {
        meta: RoomMeta,
    },
    SetStart {
        set_id: u32,
        header_b64: String,
    },
    RoundCheckpoint {
        set_id: u32,
        checkpoint: RoundCheckpoint,
    },
    Ticks {
        set_id: u32,
        from_tick: u32,
        count: u32,
        data_b64: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card: Option<RoomCard>,
    },
    SetEnd {
        set_id: u32,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        reason: String,
    },
    Close,
}

/// Messages sent from the server to the room host on `/spectate/host/<CODE>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerToHost {
    Welcome {
        code: String,
        #[serde(default)]
        spectators: u32,
        /// Active non-ended set ID currently held by the server (`0` if none; `None` on older servers).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set_id: Option<u32>,
        /// Next contiguous tick expected by the server for `set_id` (`None` on older servers).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next_tick: Option<u32>,
    },
    /// Server detected a tick gap and requests replay of ticks from `from_tick` onward.
    Resync {
        set_id: u32,
        from_tick: u32,
    },
    Spectators {
        count: u32,
    },
    Error {
        #[serde(default)]
        reason: Refusal,
        message: String,
    },
}

/// Messages sent from a watcher to the server on `/spectate/watch/<CODE>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WatcherToServer {
    /// Request the full released tick history from tick 0 for `set_id` so a
    /// mid-match spectator can save a complete local `.bin` replay (`S-121`).
    RequestHistory {
        set_id: u32,
    },
}

/// Messages sent from the server to a watcher on `/spectate/watch/<CODE>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerToWatcher {
    Snapshot {
        room: RoomSummary,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        set: Option<SetSnapshot>,
    },
    RoomUpdate {
        room: RoomSummary,
    },
    Spectators {
        count: u32,
    },
    SetStart {
        set_id: u32,
        header_b64: String,
    },
    Ticks {
        set_id: u32,
        from_tick: u32,
        count: u32,
        data_b64: String,
    },
    /// Full released header and tick chunks from tick 0 in response to `RequestHistory`.
    SetHistory {
        set_id: u32,
        header_b64: String,
        #[serde(default)]
        chunks: Vec<TickChunk>,
    },
    SetEnd {
        set_id: u32,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        reason: String,
    },
    Closed {
        #[serde(default)]
        reason: String,
    },
    Error {
        #[serde(default)]
        reason: Refusal,
        message: String,
    },
}

/// Messages sent from the server to a directory subscriber on `/spectate/list`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerToList {
    Rooms {
        #[serde(default)]
        rooms: Vec<RoomSummary>,
    },
    Error {
        #[serde(default)]
        reason: Refusal,
        message: String,
    },
}

/// WebSocket URL for the room host's spectator publish channel.
pub fn host_url(server: &str, code: &str, peer: &str) -> String {
    format!("{}/spectate/host/{code}?peer={peer}&v={VERSION}", signal::websocket(server))
}

/// WebSocket URL for a spectator watching `code`.
pub fn watch_url(server: &str, code: &str, peer: &str) -> String {
    format!("{}/spectate/watch/{code}?peer={peer}&v={VERSION}", signal::websocket(server))
}

/// WebSocket URL for subscribing to the public spectatable room list.
pub fn list_url(server: &str) -> String {
    format!("{}/spectate/list?v={VERSION}", signal::websocket(server))
}

// ---- Host client ---------------------------------------------------------------

/// Events produced by [`SpectateHost::poll`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostEvent {
    /// Connected (or reconnected) to the server with current spectator count.
    Connected { spectators: u32 },
    /// Spectator count changed.
    Spectators(u32),
    /// Server refused this host channel (permanent; host stops retrying).
    Refused { reason: Refusal, message: String },
}

struct ActiveSetJournal {
    set_id: u32,
    header_b64: String,
    chunks: Vec<(TickChunk, Option<RoomCard>)>,
    last_card: Option<RoomCard>,
    checkpoints: Vec<RoundCheckpoint>,
    ended: Option<String>,
    /// Tracks what was sent on an open socket for older servers that don't report `set_id`/`next_tick`.
    sent_start: bool,
    sent_ticks: u32,
}

fn replay_journal(socket: &mut Socket, journal: &mut ActiveSetJournal, send_header: bool, from_tick: u32) {
    if send_header {
        socket.send(
            serde_json::to_string(&HostToServer::SetStart {
                set_id: journal.set_id,
                header_b64: journal.header_b64.clone(),
            })
            .expect("JSON"),
        );
        journal.sent_start = true;
    }
    let mut cp_idx = journal.checkpoints.partition_point(|cp| cp.from_tick < from_tick);
    while let Some(&cp) = journal.checkpoints.get(cp_idx) {
        if cp.from_tick > from_tick {
            break;
        }
        socket.send(
            serde_json::to_string(&HostToServer::RoundCheckpoint {
                set_id: journal.set_id,
                checkpoint: cp,
            })
            .expect("JSON"),
        );
        cp_idx += 1;
    }
    for (chunk, card) in &journal.chunks {
        if chunk.from_tick < from_tick {
            continue;
        }
        socket.send(
            serde_json::to_string(&HostToServer::Ticks {
                set_id: journal.set_id,
                from_tick: chunk.from_tick,
                count: chunk.count,
                data_b64: chunk.data_b64.clone(),
                card: *card,
            })
            .expect("JSON"),
        );
        let end = chunk.from_tick.saturating_add(chunk.count);
        journal.sent_ticks = journal.sent_ticks.max(end);
        while let Some(&cp) = journal.checkpoints.get(cp_idx) {
            if cp.from_tick > end {
                break;
            }
            socket.send(
                serde_json::to_string(&HostToServer::RoundCheckpoint {
                    set_id: journal.set_id,
                    checkpoint: cp,
                })
                .expect("JSON"),
            );
            cp_idx += 1;
        }
    }
    while let Some(&cp) = journal.checkpoints.get(cp_idx) {
        socket.send(
            serde_json::to_string(&HostToServer::RoundCheckpoint {
                set_id: journal.set_id,
                checkpoint: cp,
            })
            .expect("JSON"),
        );
        cp_idx += 1;
    }
    if let Some(reason) = &journal.ended {
        socket.send(
            serde_json::to_string(&HostToServer::SetEnd {
                set_id: journal.set_id,
                reason: reason.clone(),
            })
            .expect("JSON"),
        );
    }
}

/// Host-side spectator publisher. Reconnects automatically on transient drops
/// and re-publishes its latest `RoomMeta` and any missing set chunks when back online.
pub struct SpectateHost {
    url: String,
    socket: Option<Socket>,
    open: bool,
    welcomed: bool,
    stopped: bool,
    spectators: u32,
    last_meta: Option<RoomMeta>,
    journal: Option<ActiveSetJournal>,
    retry: Option<Instant>,
    backoff: Duration,
    pinged: Instant,
    keep_alive: Duration,
    pong_timeout: Duration,
    last_rx: Instant,
    awaiting_pong: Option<Instant>,
}

impl SpectateHost {
    pub fn connect(server: &str, code: &str, peer: &str) -> SpectateHost {
        let now = Instant::now();
        let url = host_url(server, code, peer);
        let socket = Some(Socket::connect(&url));
        SpectateHost {
            url,
            socket,
            open: false,
            welcomed: false,
            stopped: false,
            spectators: 0,
            last_meta: None,
            journal: None,
            retry: None,
            backoff: Duration::from_millis(500),
            pinged: now,
            keep_alive: KEEP_ALIVE,
            pong_timeout: PONG_TIMEOUT,
            last_rx: now,
            awaiting_pong: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_heartbeat_timeouts(&mut self, keep_alive: Duration, pong_timeout: Duration) {
        self.keep_alive = keep_alive;
        self.pong_timeout = pong_timeout;
    }

    pub fn spectators(&self) -> u32 {
        self.spectators
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn update_meta(&mut self, meta: RoomMeta) {
        if self.stopped {
            return;
        }
        if meta.visibility == Visibility::Off {
            self.journal = None;
        }
        self.last_meta = Some(meta.clone());
        if self.open
            && let Some(s) = &mut self.socket
        {
            s.send(serde_json::to_string(&HostToServer::Config { meta }).expect("JSON"));
        }
    }

    pub fn start_set(&mut self, set_id: u32, header_bytes: &[u8]) {
        if self.stopped || self.last_meta.as_ref().is_some_and(|m| m.visibility == Visibility::Off) {
            return;
        }
        let header_b64 = base64_encode(header_bytes);
        let mut journal = ActiveSetJournal {
            set_id,
            header_b64: header_b64.clone(),
            chunks: Vec::new(),
            last_card: None,
            checkpoints: Vec::new(),
            ended: None,
            sent_start: false,
            sent_ticks: 0,
        };
        if self.open
            && self.welcomed
            && let Some(s) = &mut self.socket
        {
            s.send(serde_json::to_string(&HostToServer::SetStart { set_id, header_b64 }).expect("JSON"));
            journal.sent_start = true;
        }
        self.journal = Some(journal);
    }

    pub fn send_checkpoint(&mut self, set_id: u32, checkpoint: RoundCheckpoint) {
        if self.stopped {
            return;
        }
        if let Some(j) = &mut self.journal
            && j.set_id == set_id
        {
            if j.checkpoints.len() < 64 && !j.checkpoints.iter().any(|c| c.from_tick == checkpoint.from_tick) {
                j.checkpoints.push(checkpoint);
            }
            if self.open
                && self.welcomed
                && let Some(s) = &mut self.socket
            {
                s.send(serde_json::to_string(&HostToServer::RoundCheckpoint { set_id, checkpoint }).expect("JSON"));
            }
        }
    }

    pub fn send_ticks(&mut self, set_id: u32, from_tick: u32, count: u32, tick_bytes: &[u8]) {
        self.send_ticks_with_card(set_id, from_tick, count, tick_bytes, None);
    }

    pub fn send_ticks_with_card(&mut self, set_id: u32, from_tick: u32, count: u32, tick_bytes: &[u8], card: Option<RoomCard>) {
        if self.stopped {
            return;
        }
        if let Some(j) = &mut self.journal
            && j.set_id == set_id
        {
            let card = card.filter(|c| Some(*c) != j.last_card);
            if card.is_some() {
                j.last_card = card;
            }
            let data_b64 = base64_encode(tick_bytes);
            if j.chunks.len() < MAX_JOURNAL_CHUNKS {
                j.chunks.push((TickChunk { from_tick, count, data_b64: data_b64.clone() }, card));
            }
            if self.open
                && self.welcomed
                && let Some(s) = &mut self.socket
            {
                s.send(serde_json::to_string(&HostToServer::Ticks { set_id, from_tick, count, data_b64, card }).expect("JSON"));
                j.sent_ticks = j.sent_ticks.max(from_tick.saturating_add(count));
            }
        }
    }

    pub fn end_set(&mut self, set_id: u32, reason: impl Into<String>) {
        if self.stopped {
            return;
        }
        let reason = reason.into();
        if let Some(j) = &mut self.journal
            && j.set_id == set_id
        {
            j.ended = Some(reason.clone());
            if self.open
                && self.welcomed
                && let Some(s) = &mut self.socket
            {
                s.send(serde_json::to_string(&HostToServer::SetEnd { set_id, reason }).expect("JSON"));
            }
        }
    }

    /// Gracefully close the spectate room (notifies all watchers).
    pub fn close(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        if let Some(s) = &mut self.socket {
            s.send(serde_json::to_string(&HostToServer::Close).expect("JSON"));
            s.close();
        }
        self.socket = None;
        self.open = false;
        self.welcomed = false;
        self.retry = None;
        self.journal = None;
        self.awaiting_pong = None;
    }

    pub fn poll(&mut self, now: Instant) -> Option<HostEvent> {
        if self.stopped {
            return None;
        }
        if self.socket.is_none() {
            match self.retry {
                Some(at) if now >= at => {
                    self.socket = Some(Socket::connect(&self.url));
                    self.retry = None;
                }
                _ => return None,
            }
        }
        let SpectateHost {
            socket,
            open,
            welcomed,
            stopped,
            spectators,
            last_meta,
            journal,
            retry,
            backoff,
            pinged,
            keep_alive,
            pong_timeout,
            last_rx,
            awaiting_pong,
            ..
        } = self;
        let sock = socket.as_mut().expect("socket");
        loop {
            let Some(event) = sock.poll() else { break };
            match event {
                WsEvent::Open => {
                    *open = true;
                    *welcomed = false;
                    *backoff = Duration::from_millis(500);
                    *pinged = now;
                    *last_rx = now;
                    *awaiting_pong = None;
                    if let Some(meta) = last_meta {
                        sock.send(serde_json::to_string(&HostToServer::Config { meta: meta.clone() }).expect("JSON"));
                    }
                }
                WsEvent::Text(text) if text == PONG => {
                    *last_rx = now;
                    *awaiting_pong = None;
                }
                WsEvent::Text(text) => {
                    *last_rx = now;
                    *awaiting_pong = None;
                    match serde_json::from_str::<ServerToHost>(&text) {
                        Ok(ServerToHost::Welcome { spectators: count, set_id, next_tick, .. }) => {
                            *welcomed = true;
                            *spectators = count;
                            if let Some(j) = journal.as_mut() {
                                match (set_id, next_tick) {
                                    (Some(srv_set), Some(srv_tick)) if srv_set == j.set_id => {
                                        replay_journal(sock, j, false, srv_tick);
                                    }
                                    (Some(_), Some(_)) => {
                                        if j.ended.is_none() {
                                            replay_journal(sock, j, true, 0);
                                        }
                                    }
                                    _ => {
                                        if !j.sent_start {
                                            if j.ended.is_none() {
                                                replay_journal(sock, j, true, 0);
                                            }
                                        } else {
                                            let from = j.sent_ticks;
                                            replay_journal(sock, j, false, from);
                                        }
                                    }
                                }
                            }
                            return Some(HostEvent::Connected { spectators: count });
                        }
                        Ok(ServerToHost::Resync { set_id, from_tick }) => {
                            if let Some(j) = journal.as_mut()
                                && j.set_id == set_id
                            {
                                replay_journal(sock, j, false, from_tick);
                            }
                        }
                        Ok(ServerToHost::Spectators { count }) => {
                            *spectators = count;
                            return Some(HostEvent::Spectators(count));
                        }
                        Ok(ServerToHost::Error { reason, message }) => {
                            *stopped = true;
                            *open = false;
                            *welcomed = false;
                            *awaiting_pong = None;
                            *socket = None;
                            return Some(HostEvent::Refused { reason, message });
                        }
                        Err(_) => {}
                    }
                }
                WsEvent::Closed(_) => {
                    *open = false;
                    *welcomed = false;
                    *awaiting_pong = None;
                    *socket = None;
                    *retry = Some(now + *backoff);
                    *backoff = (*backoff * 2).min(MAX_BACKOFF);
                    return None;
                }
            }
        }
        if *open {
            if awaiting_pong.is_some_and(|since| now.saturating_duration_since(since) >= *pong_timeout) {
                sock.close();
                *socket = None;
                *open = false;
                *welcomed = false;
                *awaiting_pong = None;
                *retry = Some(now);
                return None;
            }
            if awaiting_pong.is_none() && now.saturating_duration_since(*last_rx) >= *keep_alive {
                sock.send(PING.into());
                *pinged = now;
                *awaiting_pong = Some(now);
            }
        }
        None
    }
}

impl Drop for SpectateHost {
    fn drop(&mut self) {
        self.close();
    }
}

// ---- Watcher client ------------------------------------------------------------

/// Events produced by [`SpectateWatcher::poll`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatcherEvent {
    Snapshot {
        room: RoomSummary,
        set: Option<SetSnapshot>,
    },
    RoomUpdate(RoomSummary),
    Spectators(u32),
    SetStart {
        set_id: u32,
        header_b64: String,
    },
    Ticks {
        set_id: u32,
        from_tick: u32,
        count: u32,
        data_b64: String,
    },
    SetHistory {
        set_id: u32,
        header_b64: String,
        chunks: Vec<TickChunk>,
    },
    SetEnd {
        set_id: u32,
        reason: String,
    },
    /// Room ended cleanly (host left or disabled spectating).
    Closed(String),
}

/// Spectator-side client watching a single room.
pub struct SpectateWatcher {
    url: String,
    /// Optional `(set_id, after_tick)` cursor appended on automatic reconnect so
    /// the server only replays missing chunks instead of resetting the viewer.
    resume: Option<(u32, u32)>,
    socket: Option<Socket>,
    open: bool,
    welcomed: bool,
    began: Instant,
    server_timeout: Duration,
    retry: Option<Instant>,
    backoff: Duration,
    pinged: Instant,
    keep_alive: Duration,
    pong_timeout: Duration,
    last_rx: Instant,
    awaiting_pong: Option<Instant>,
    last_error: Option<String>,
}

impl SpectateWatcher {
    pub fn connect(server: &str, code: &str, peer: &str, server_timeout: Duration) -> Result<SpectateWatcher, Error> {
        let code = signal::normalize_code(code).ok_or_else(|| Error {
            kind: ErrorKind::Refused(Refusal::NotFound),
            detail: format!("{code:?} isn't a room's code: {} of {}", signal::CODE_LENGTH, signal::ALPHABET),
        })?;
        let now = Instant::now();
        let url = watch_url(server, &code, peer);
        let socket = Some(Socket::connect(&url));
        Ok(SpectateWatcher {
            url,
            resume: None,
            socket,
            open: false,
            welcomed: false,
            began: now,
            server_timeout,
            retry: None,
            backoff: Duration::from_millis(500),
            pinged: now,
            keep_alive: KEEP_ALIVE,
            pong_timeout: PONG_TIMEOUT,
            last_rx: now,
            awaiting_pong: None,
            last_error: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn set_heartbeat_timeouts(&mut self, keep_alive: Duration, pong_timeout: Duration) {
        self.keep_alive = keep_alive;
        self.pong_timeout = pong_timeout;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_reconnecting(&self) -> bool {
        self.welcomed && !self.open
    }

    pub fn force_reconnect(&mut self, now: Instant) {
        if let Some(s) = &mut self.socket {
            s.close();
        }
        self.socket = None;
        self.open = false;
        self.awaiting_pong = None;
        self.retry = Some(now);
    }

    /// Record the current `(set_id, next_tick)` stream cursor so transient WebSocket
    /// reconnects request only chunks from `next_tick` onward.
    pub fn set_resume_cursor(&mut self, cursor: Option<(u32, u32)>) {
        self.resume = cursor;
    }

    fn reconnect_url(&self) -> String {
        match self.resume {
            Some((set_id, after_tick)) if set_id > 0 => format!("{}&set={set_id}&after={after_tick}", self.url),
            _ => self.url.clone(),
        }
    }

    /// Ask the server for the full released tick history from tick 0 for `set_id` (`S-121`).
    pub fn request_history(&mut self, set_id: u32) -> bool {
        if let Some(s) = &mut self.socket
            && self.open
        {
            s.send(serde_json::to_string(&WatcherToServer::RequestHistory { set_id }).expect("JSON"));
            return true;
        }
        false
    }

    pub fn close(&mut self) {
        if let Some(s) = &mut self.socket {
            s.close();
        }
        self.socket = None;
        self.open = false;
        self.retry = None;
        self.awaiting_pong = None;
    }

    pub fn poll(&mut self, now: Instant) -> Result<Option<WatcherEvent>, Error> {
        if !self.welcomed && now.saturating_duration_since(self.began) >= self.server_timeout {
            self.close();
            let mut why = format!("no answer from the signaling server in {} seconds", self.server_timeout.as_secs());
            if let Some(last) = &self.last_error {
                why = format!("{why} (the last try: {last})");
            }
            return Err(Error { kind: ErrorKind::Unreachable, detail: why });
        }
        if self.socket.is_none() {
            match self.retry {
                Some(at) if now >= at => {
                    let url = self.reconnect_url();
                    self.socket = Some(Socket::connect(&url));
                    self.retry = None;
                }
                _ => return Ok(None),
            }
        }
        let socket = self.socket.as_mut().expect("socket");
        loop {
            let Some(event) = socket.poll() else { break };
            match event {
                WsEvent::Open => {
                    self.open = true;
                    self.backoff = Duration::from_millis(500);
                    self.pinged = now;
                    self.last_rx = now;
                    self.awaiting_pong = None;
                }
                WsEvent::Text(text) if text == PONG => {
                    self.last_rx = now;
                    self.awaiting_pong = None;
                }
                WsEvent::Text(text) => {
                    self.last_rx = now;
                    self.awaiting_pong = None;
                    match serde_json::from_str::<ServerToWatcher>(&text) {
                        Ok(ServerToWatcher::Snapshot { room, set }) => {
                            self.welcomed = true;
                            return Ok(Some(WatcherEvent::Snapshot { room, set }));
                        }
                        Ok(ServerToWatcher::RoomUpdate { room }) => {
                            return Ok(Some(WatcherEvent::RoomUpdate(room)));
                        }
                        Ok(ServerToWatcher::Spectators { count }) => {
                            return Ok(Some(WatcherEvent::Spectators(count)));
                        }
                        Ok(ServerToWatcher::SetStart { set_id, header_b64 }) => {
                            return Ok(Some(WatcherEvent::SetStart { set_id, header_b64 }));
                        }
                        Ok(ServerToWatcher::Ticks { set_id, from_tick, count, data_b64 }) => {
                            return Ok(Some(WatcherEvent::Ticks { set_id, from_tick, count, data_b64 }));
                        }
                        Ok(ServerToWatcher::SetHistory { set_id, header_b64, chunks }) => {
                            return Ok(Some(WatcherEvent::SetHistory { set_id, header_b64, chunks }));
                        }
                        Ok(ServerToWatcher::SetEnd { set_id, reason }) => {
                            return Ok(Some(WatcherEvent::SetEnd { set_id, reason }));
                        }
                        Ok(ServerToWatcher::Closed { reason }) => {
                            self.close();
                            return Ok(Some(WatcherEvent::Closed(reason)));
                        }
                        Ok(ServerToWatcher::Error { reason, message }) => {
                            let was_welcomed = self.welcomed;
                            self.close();
                            if was_welcomed && reason == Refusal::NotFound {
                                return Ok(Some(WatcherEvent::Closed("host-disconnected".into())));
                            }
                            if was_welcomed && reason == Refusal::Disabled {
                                return Ok(Some(WatcherEvent::Closed("disabled".into())));
                            }
                            return Err(Error { kind: ErrorKind::Refused(reason), detail: format!("the signaling server refused: {message}") });
                        }
                        Err(_) => {}
                    }
                }
                WsEvent::Closed(why) => {
                    self.open = false;
                    self.socket = None;
                    self.awaiting_pong = None;
                    self.last_error = Some(why);
                    self.retry = Some(now + self.backoff);
                    self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
                    return Ok(None);
                }
            }
        }
        if self.open {
            if self.awaiting_pong.is_some_and(|since| now.saturating_duration_since(since) >= self.pong_timeout) {
                socket.close();
                self.socket = None;
                self.open = false;
                self.awaiting_pong = None;
                self.last_error = Some("signaling connection timed out (no pong)".into());
                self.retry = Some(now);
                return Ok(None);
            }
            if self.awaiting_pong.is_none() && now.saturating_duration_since(self.last_rx) >= self.keep_alive {
                socket.send(PING.into());
                self.pinged = now;
                self.awaiting_pong = Some(now);
            }
        }
        Ok(None)
    }
}

impl Drop for SpectateWatcher {
    fn drop(&mut self) {
        self.close();
    }
}

// ---- Public directory client ---------------------------------------------------

/// Subscribes to `/spectate/list` to receive the list of public spectatable rooms.
pub struct SpectateDirectory {
    url: String,
    socket: Option<Socket>,
    open: bool,
    retry: Option<Instant>,
    backoff: Duration,
    pinged: Instant,
    keep_alive: Duration,
    pong_timeout: Duration,
    last_rx: Instant,
    awaiting_pong: Option<Instant>,
    last_error: Option<String>,
}

impl SpectateDirectory {
    pub fn connect(server: &str) -> SpectateDirectory {
        let now = Instant::now();
        let url = list_url(server);
        let socket = Some(Socket::connect(&url));
        SpectateDirectory {
            url,
            socket,
            open: false,
            retry: None,
            backoff: Duration::from_millis(500),
            pinged: now,
            keep_alive: KEEP_ALIVE,
            pong_timeout: PONG_TIMEOUT,
            last_rx: now,
            awaiting_pong: None,
            last_error: None,
        }
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn set_heartbeat_timeouts(&mut self, keep_alive: Duration, pong_timeout: Duration) {
        self.keep_alive = keep_alive;
        self.pong_timeout = pong_timeout;
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Ask the server to resend the current public room list.
    pub fn refresh(&mut self) {
        if let Some(s) = &mut self.socket {
            if self.open {
                s.send("refresh".into());
            }
        } else {
            self.retry = Some(Instant::now());
        }
    }

    pub fn close(&mut self) {
        if let Some(s) = &mut self.socket {
            s.close();
        }
        self.socket = None;
        self.open = false;
        self.retry = None;
        self.awaiting_pong = None;
    }

    pub fn poll(&mut self, now: Instant) -> Result<Option<Vec<RoomSummary>>, Error> {
        if self.socket.is_none() {
            match self.retry {
                Some(at) if now >= at => {
                    self.socket = Some(Socket::connect(&self.url));
                    self.retry = None;
                }
                _ => return Ok(None),
            }
        }
        let socket = self.socket.as_mut().expect("socket");
        loop {
            let Some(event) = socket.poll() else { break };
            match event {
                WsEvent::Open => {
                    self.open = true;
                    self.backoff = Duration::from_millis(500);
                    self.pinged = now;
                    self.last_rx = now;
                    self.awaiting_pong = None;
                    self.last_error = None;
                }
                WsEvent::Text(text) if text == PONG => {
                    self.last_rx = now;
                    self.awaiting_pong = None;
                }
                WsEvent::Text(text) => {
                    self.last_rx = now;
                    self.awaiting_pong = None;
                    match serde_json::from_str::<ServerToList>(&text) {
                        Ok(ServerToList::Rooms { rooms }) => return Ok(Some(rooms)),
                        Ok(ServerToList::Error { reason, message }) => {
                            self.close();
                            return Err(Error { kind: ErrorKind::Refused(reason), detail: format!("the signaling server refused: {message}") });
                        }
                        Err(_) => {}
                    }
                }
                WsEvent::Closed(why) => {
                    self.open = false;
                    self.socket = None;
                    self.awaiting_pong = None;
                    self.last_error = Some(why);
                    self.retry = Some(now + self.backoff);
                    self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
                    return Ok(None);
                }
            }
        }
        if self.open {
            if self.awaiting_pong.is_some_and(|since| now.saturating_duration_since(since) >= self.pong_timeout) {
                socket.close();
                self.socket = None;
                self.open = false;
                self.awaiting_pong = None;
                self.last_error = Some("signaling connection timed out (no pong)".into());
                self.retry = Some(now);
                return Ok(None);
            }
            if self.awaiting_pong.is_none() && now.saturating_duration_since(self.last_rx) >= self.keep_alive {
                socket.send(PING.into());
                self.pinged = now;
                self.awaiting_pong = Some(now);
            }
        }
        Ok(None)
    }
}

impl Drop for SpectateDirectory {
    fn drop(&mut self) {
        self.close();
    }
}

// ---- Zero-dependency standard base64 -------------------------------------------

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard RFC 4648 base64 encoding.
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(B64_ENC[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_ENC[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_ENC[(n & 0x3F) as usize] as char);
    }
    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = (rem[0] as u32) << 16;
        out.push(B64_ENC[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3F) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem.len() == 2 {
        let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(B64_ENC[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_ENC[((n >> 6) & 0x3F) as usize] as char);
        out.push('=');
    }
    out
}

/// Standard RFC 4648 base64 decoding.
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.len() % 4 != 0 {
        return Err("invalid base64 length".into());
    }
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for (idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let last = idx + 1 == bytes.len() / 4;
        let a = val(chunk[0]).ok_or("invalid base64 character")?;
        let b = val(chunk[1]).ok_or("invalid base64 character")?;
        if chunk[2] == b'=' {
            if !last || chunk[3] != b'=' {
                return Err("invalid base64 padding".into());
            }
            let n = (a << 18) | (b << 12);
            out.push((n >> 16) as u8);
        } else if chunk[3] == b'=' {
            if !last {
                return Err("invalid base64 padding".into());
            }
            let c = val(chunk[2]).ok_or("invalid base64 character")?;
            let n = (a << 18) | (b << 12) | (c << 6);
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
        } else {
            let c = val(chunk[2]).ok_or("invalid base64 character")?;
            let d = val(chunk[3]).ok_or("invalid base64 character")?;
            let n = (a << 18) | (b << 12) | (c << 6) | d;
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
            out.push(n as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for sample in [b"".as_slice(), b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0, 1, 2, 254, 255]] {
            let enc = base64_encode(sample);
            assert_eq!(base64_decode(&enc).unwrap(), sample);
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert!(base64_decode("abc").is_err());
        assert!(base64_decode("a=aa").is_err());
    }

    #[test]
    fn spectate_urls_and_json() {
        assert_eq!(host_url("https://signal.example/", "ABC234", "p1"), "wss://signal.example/spectate/host/ABC234?peer=p1&v=1");
        assert_eq!(watch_url("http://127.0.0.1:8787", "ABC234", "w1"), "ws://127.0.0.1:8787/spectate/watch/ABC234?peer=w1&v=1");
        assert_eq!(list_url("signal.example"), "wss://signal.example/spectate/list?v=1");

        let meta = RoomMeta {
            visibility: Visibility::Public,
            delay_secs: 10,
            game: "exe6".into(),
            engine: "0.1.2".into(),
            content_hash: "0123456789abcdef".into(),
            rules: "masters".into(),
            names: ["Lan".into(), "Chaud".into()],
            stage: RoomStage::Playing,
            score: [1, 0],
        };
        let msg = HostToServer::Config { meta: meta.clone() };
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(serde_json::from_str::<HostToServer>(&json).unwrap(), msg);
    }

    #[cfg(feature = "testing")]
    mod live {
        use super::*;
        use crate::testing::Server;

        fn wait_for<T>(mut poll: impl FnMut() -> Option<T>) -> T {
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if let Some(v) = poll() {
                    return v;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("timed out waiting for event");
        }

        #[test]
        fn public_list_mid_match_catchup_and_multi_set() {
            let server = Server::start();
            let mut dir = SpectateDirectory::connect(&server.url());
            let initial = wait_for(|| dir.poll(Instant::now()).unwrap());
            assert!(initial.is_empty());

            let mut host = SpectateHost::connect(&server.url(), "ABC234", "host1");
            assert_eq!(wait_for(|| host.poll(Instant::now())), HostEvent::Connected { spectators: 0 });

            // CodeOnly stays hidden from public list.
            let mut meta = RoomMeta {
                visibility: Visibility::CodeOnly,
                delay_secs: 0,
                game: "exe6".into(),
                engine: "0.1.2".into(),
                content_hash: "0000000000000001".into(),
                rules: "masters".into(),
                names: ["Lan".into(), "Chaud".into()],
                stage: RoomStage::Lobby,
                score: [0, 0],
            };
            host.update_meta(meta.clone());

            // Switching to Public publishes to directory subscribers.
            meta.visibility = Visibility::Public;
            meta.stage = RoomStage::Playing;
            host.update_meta(meta.clone());
            let listed = wait_for(|| {
                let rooms = dir.poll(Instant::now()).unwrap()?;
                (!rooms.is_empty()).then_some(rooms)
            });
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].code, "ABC234");
            assert_eq!(listed[0].meta.names, ["Lan", "Chaud"]);

            // Host starts set 1 and sends ticks before watcher joins.
            host.start_set(1, b"HEADER1");
            host.send_ticks(1, 0, 10, b"TICKS_A");
            std::thread::sleep(Duration::from_millis(40));

            // Watcher joins mid-match and gets full catch-up snapshot.
            let mut watcher = SpectateWatcher::connect(&server.url(), "abc-234", "watch1", Duration::from_secs(3)).unwrap();
            let snap = wait_for(|| watcher.poll(Instant::now()).unwrap());
            match snap {
                WatcherEvent::Snapshot { room, set } => {
                    assert_eq!(room.code, "ABC234");
                    let set = set.expect("active set snapshot");
                    assert_eq!(set.set_id, 1);
                    assert_eq!(base64_decode(&set.header_b64).unwrap(), b"HEADER1");
                    assert_eq!(set.chunks.len(), 1);
                    assert_eq!(base64_decode(&set.chunks[0].data_b64).unwrap(), b"TICKS_A");
                }
                other => panic!("expected Snapshot, got {other:?}"),
            }
            assert_eq!(wait_for(|| host.poll(Instant::now())), HostEvent::Spectators(1));

            // Live ticks and set end, followed by set 2 in same room.
            host.send_ticks(1, 10, 5, b"TICKS_B");
            let live_ticks = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Ticks { .. }) => Some(e),
                _ => None,
            });
            assert_eq!(live_ticks, WatcherEvent::Ticks { set_id: 1, from_tick: 10, count: 5, data_b64: base64_encode(b"TICKS_B") });

            host.end_set(1, "finished");
            let ended = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::SetEnd { .. }) => Some(e),
                _ => None,
            });
            assert_eq!(ended, WatcherEvent::SetEnd { set_id: 1, reason: "finished".into() });

            host.start_set(2, b"HEADER2");
            let set2 = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::SetStart { .. }) => Some(e),
                _ => None,
            });
            assert_eq!(set2, WatcherEvent::SetStart { set_id: 2, header_b64: base64_encode(b"HEADER2") });

            // Host closes room cleanly -> watcher notified.
            host.close();
            let closed = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Closed(_)) => Some(e),
                _ => None,
            });
            assert_eq!(closed, WatcherEvent::Closed("host-left".into()));
        }

        #[test]
        fn directory_card_only_follows_released_inputs() {
            let server = Server::start();
            let mut dir = SpectateDirectory::connect(&server.url());
            let mut host = SpectateHost::connect(&server.url(), "ABC234", "host");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public, delay_secs: 1, stage: RoomStage::Playing,
                score: [1, 0], ..Default::default()
            });
            let card = RoomCard { hp: [500, 0], score: Some([1, 0]), ..Default::default() };
            host.start_set(1, b"HEADER");
            let start = Instant::now();
            host.send_ticks_with_card(1, 0, 5, b"TICKS", Some(card));
            let shown = wait_for(|| {
                let rooms = dir.poll(Instant::now()).unwrap()?;
                let room = rooms.first()?;
                assert_eq!(room.meta.score, [0, 0]);
                room.card
            });
            assert!(start.elapsed() >= Duration::from_millis(900));
            assert_eq!(shown, card);
            host.update_meta(RoomMeta { visibility: Visibility::Off, ..Default::default() });
            wait_for(|| dir.poll(Instant::now()).unwrap()?.is_empty().then_some(()));
        }

        #[test]
        fn server_enforces_delay_visibility_off_and_limit() {
            let server = Server::start();
            server.set_max_spectators(1);

            let mut host = SpectateHost::connect(&server.url(), "DEF567", "host1");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta { visibility: Visibility::CodeOnly, delay_secs: 1, game: "exe6".into(), ..RoomMeta::default() });
            std::thread::sleep(Duration::from_millis(30));

            let mut w1 = SpectateWatcher::connect(&server.url(), "DEF567", "w1", Duration::from_secs(3)).unwrap();
            let snap = wait_for(|| w1.poll(Instant::now()).unwrap());
            assert!(matches!(snap, WatcherEvent::Snapshot { set: None, .. }));

            // Second watcher hits limit.
            let mut w2 = SpectateWatcher::connect(&server.url(), "DEF567", "w2", Duration::from_secs(3)).unwrap();
            let err = wait_for(|| w2.poll(Instant::now()).err());
            assert_eq!(err.kind, ErrorKind::Refused(Refusal::Full));

            // Start set with 1s anti-ghosting delay: must NOT arrive within 300ms.
            let sent_at = Instant::now();
            host.start_set(1, b"DELAYED_HDR");
            host.send_ticks(1, 0, 5, b"DELAYED_TICKS");
            std::thread::sleep(Duration::from_millis(300));
            while let Some(ev) = w1.poll(Instant::now()).unwrap() {
                assert!(!matches!(ev, WatcherEvent::SetStart { .. } | WatcherEvent::Ticks { .. }), "released too early: {ev:?}");
            }

            // Arrives after ~1s.
            let got = wait_for(|| match w1.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::SetStart { .. }) => Some(e),
                _ => None,
            });
            assert!(sent_at.elapsed() >= Duration::from_millis(900));
            assert_eq!(got, WatcherEvent::SetStart { set_id: 1, header_b64: base64_encode(b"DELAYED_HDR") });

            // Turning visibility Off kicks active watcher and refuses new ones with Disabled.
            host.update_meta(RoomMeta { visibility: Visibility::Off, ..RoomMeta::default() });
            assert!(host.journal.is_none());
            host.start_set(2, b"PRIVATE");
            host.send_ticks(2, 0, 1, b"PRIVATE");
            assert!(host.journal.is_none());
            let closed = wait_for(|| match w1.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Closed(_)) => Some(e),
                _ => None,
            });
            assert_eq!(closed, WatcherEvent::Closed("disabled".into()));

            let mut w3 = SpectateWatcher::connect(&server.url(), "DEF567", "w3", Duration::from_secs(3)).unwrap();
            let err = wait_for(|| w3.poll(Instant::now()).err());
            assert_eq!(err.kind, ErrorKind::Refused(Refusal::Disabled));
        }

        #[test]
        fn late_watcher_snapshot_starts_from_latest_round_checkpoint() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "GHJ789", "host1");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            host.start_set(1, b"HEADER_BO3");
            host.send_ticks(1, 0, 100, b"R1_CHUNK_A");
            host.send_ticks(1, 100, 50, b"R1_CHUNK_B");
            let cp = RoundCheckpoint {
                from_tick: 150,
                stage: 2,
                background: 3,
                effects: 0x05,
                wins: 1,
                losses: 0,
                round: 1,
                max_combo: 4,
                console_rng: [0x1111_2222, 0x3333_4444],
                console_frames: [150, 150],
                prev_inputs: [0x12, 0x34],
                prev_delays: [2, 3],
            };
            host.send_checkpoint(1, cp);
            host.send_ticks(1, 150, 20, b"R2_CHUNK_A");
            std::thread::sleep(Duration::from_millis(50));

            let mut watcher = SpectateWatcher::connect(&server.url(), "GHJ789", "w1", Duration::from_secs(3)).unwrap();
            let snap = wait_for(|| watcher.poll(Instant::now()).unwrap());
            match snap {
                WatcherEvent::Snapshot { set: Some(set), .. } => {
                    assert_eq!(set.set_id, 1);
                    assert_eq!(set.checkpoint, Some(cp));
                    assert_eq!(set.chunks.len(), 1, "R1 chunks must be omitted");
                    assert_eq!(set.chunks[0].from_tick, 150);
                    assert_eq!(set.chunks[0].data_b64, base64_encode(b"R2_CHUNK_A"));
                }
                other => panic!("expected Snapshot with round checkpoint, got {other:?}"),
            }
        }

        #[test]
        fn watcher_reconnect_resumes_incrementally_without_replaying_old_chunks() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "JKM234", "host1");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            host.start_set(1, b"HEADER_RESUME");
            host.send_ticks(1, 0, 10, b"CHUNK_0");
            host.send_ticks(1, 10, 10, b"CHUNK_10");
            std::thread::sleep(Duration::from_millis(40));

            let mut watcher = SpectateWatcher::connect(&server.url(), "JKM234", "w1", Duration::from_secs(3)).unwrap();
            let snap = wait_for(|| watcher.poll(Instant::now()).unwrap());
            assert!(matches!(snap, WatcherEvent::Snapshot { set: Some(ref s), .. } if s.chunks.len() == 2));
            watcher.set_resume_cursor(Some((1, 20)));

            // Simulate a transient drop on the watcher socket while the host keeps streaming.
            if let Some(s) = &mut watcher.socket {
                s.close();
            }
            host.send_ticks(1, 20, 10, b"CHUNK_20");
            host.send_ticks(1, 30, 10, b"CHUNK_30");

            // Automatic reconnect appends `&set=1&after=20` and receives only chunks from tick 20 onward.
            let resumed = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Snapshot { .. }) => Some(e),
                _ => None,
            });
            match resumed {
                WatcherEvent::Snapshot { set: Some(set), .. } => {
                    assert_eq!(set.set_id, 1);
                    assert_eq!(set.checkpoint, None);
                    assert_eq!(set.chunks.len(), 2);
                    assert_eq!(set.chunks[0].from_tick, 20);
                    assert_eq!(base64_decode(&set.chunks[0].data_b64).unwrap(), b"CHUNK_20");
                    assert_eq!(set.chunks[1].from_tick, 30);
                    assert_eq!(base64_decode(&set.chunks[1].data_b64).unwrap(), b"CHUNK_30");
                }
                other => panic!("expected incremental resume Snapshot, got {other:?}"),
            }
        }

        #[test]
        fn host_reconnect_replays_in_flight_lost_chunks_without_gap() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "HJK234", "host1");
            assert_eq!(wait_for(|| host.poll(Instant::now())), HostEvent::Connected { spectators: 0 });
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            std::thread::sleep(Duration::from_millis(30));

            let mut watcher = SpectateWatcher::connect(&server.url(), "HJK234", "w1", Duration::from_secs(3)).unwrap();
            let _ = wait_for(|| watcher.poll(Instant::now()).unwrap());

            host.start_set(1, b"HDR_HOST_REPLAY");
            host.send_ticks(1, 0, 10, b"CHUNK_0");
            wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(WatcherEvent::Ticks { from_tick: 0, .. }) => Some(()),
                _ => None,
            });

            // Simulate a drop where the host socket closes and an in-flight chunk is lost
            // before host.poll observes WsEvent::Closed, plus another chunk queued while down.
            host.socket.as_mut().expect("open socket").close();
            host.send_ticks(1, 10, 10, b"INFLIGHT_10");
            wait_for(|| {
                let _ = host.poll(Instant::now());
                (!host.is_open()).then_some(())
            });
            host.send_ticks(1, 20, 10, b"QUEUED_20");

            assert_eq!(
                wait_for(|| host.poll(Instant::now())),
                HostEvent::Connected { spectators: 1 }
            );

            let mut received = Vec::new();
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until && received.len() < 2 {
                if let Some(WatcherEvent::Ticks { from_tick, data_b64, .. }) = watcher.poll(Instant::now()).unwrap() {
                    received.push((from_tick, base64_decode(&data_b64).unwrap()));
                } else {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            assert_eq!(
                received,
                vec![(10, b"INFLIGHT_10".to_vec()), (20, b"QUEUED_20".to_vec())]
            );
        }

        #[test]
        fn server_rejects_gap_and_host_resyncs_missing_chunk() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "KMN345", "host1");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            std::thread::sleep(Duration::from_millis(30));

            let mut watcher = SpectateWatcher::connect(&server.url(), "KMN345", "w1", Duration::from_secs(3)).unwrap();
            let _ = wait_for(|| watcher.poll(Instant::now()).unwrap());

            host.start_set(1, b"HDR_RESYNC");
            host.send_ticks(1, 0, 10, b"C0");
            wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(WatcherEvent::Ticks { from_tick: 0, .. }) => Some(()),
                _ => None,
            });

            // Record chunk [10..20) in the host journal as if it were lost on the wire,
            // then send chunk [20..30) -> server must reject the gap, request Resync(10),
            // and never forward [20..30) before [10..20).
            host.journal.as_mut().expect("journal").chunks.push((TickChunk {
                from_tick: 10,
                count: 10,
                data_b64: base64_encode(b"C10"),
            }, None));
            host.send_ticks(1, 20, 10, b"C20");

            let mut received = Vec::new();
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until && received.len() < 2 {
                let _ = host.poll(Instant::now());
                if let Some(WatcherEvent::Ticks { from_tick, data_b64, .. }) = watcher.poll(Instant::now()).unwrap() {
                    received.push((from_tick, base64_decode(&data_b64).unwrap()));
                } else {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            assert_eq!(received, vec![(10, b"C10".to_vec()), (20, b"C20".to_vec())]);
        }

        #[test]
        fn host_reconnect_after_room_lost_republishes_active_set() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "RST456", "host1");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            host.start_set(1, b"HDR_RECOVER");
            let card = RoomCard { hp: [400, 250], ..Default::default() };
            host.send_ticks_with_card(1, 0, 10, b"C0", Some(card));
            std::thread::sleep(Duration::from_millis(40));

            let mut w1 = SpectateWatcher::connect(&server.url(), "RST456", "w1", Duration::from_secs(3)).unwrap();
            let snap1 = wait_for(|| w1.poll(Instant::now()).unwrap());
            assert!(matches!(snap1, WatcherEvent::Snapshot { set: Some(_), .. }));
            w1.close();

            // Simulate server restart / room eviction while the host set is active.
            server.drop_spectate_room("RST456");
            wait_for(|| {
                let _ = host.poll(Instant::now());
                (!host.is_open()).then_some(())
            });
            assert_eq!(
                wait_for(|| host.poll(Instant::now())),
                HostEvent::Connected { spectators: 0 }
            );
            std::thread::sleep(Duration::from_millis(50));

            let mut dir = SpectateDirectory::connect(&server.url());
            assert_eq!(wait_for(|| dir.poll(Instant::now()).unwrap()?.first()?.card), card);
            let mut w2 = SpectateWatcher::connect(&server.url(), "RST456", "w2", Duration::from_secs(3)).unwrap();
            let snap2 = wait_for(|| w2.poll(Instant::now()).unwrap());
            match snap2 {
                WatcherEvent::Snapshot { room, set: Some(set) } => {
                    assert_eq!(room.meta.game, "exe6");
                    assert_eq!(set.set_id, 1);
                    assert_eq!(base64_decode(&set.header_b64).unwrap(), b"HDR_RECOVER");
                    assert_eq!(set.chunks.len(), 1);
                    assert_eq!(base64_decode(&set.chunks[0].data_b64).unwrap(), b"C0");
                }
                other => panic!("expected recovered Snapshot, got {other:?}"),
            }
        }

        #[test]
        fn watcher_pong_timeout_forces_reconnect_and_closes_if_room_gone() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "MNP567", "host1");
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            host.start_set(1, b"HDR_PONG");
            host.send_ticks(1, 0, 10, b"C0");
            std::thread::sleep(Duration::from_millis(40));

            let mut watcher = SpectateWatcher::connect(&server.url(), "MNP567", "w1", Duration::from_secs(3)).unwrap();
            watcher.set_heartbeat_timeouts(Duration::from_millis(60), Duration::from_millis(80));
            let snap = wait_for(|| watcher.poll(Instant::now()).unwrap());
            assert!(matches!(snap, WatcherEvent::Snapshot { set: Some(_), .. }));
            watcher.set_resume_cursor(Some((1, 10)));

            // Stop answering pings -> watcher must time out and reconnect on its own.
            server.set_spectate_ignore_pings(true);
            let saw_reconnecting = wait_for(|| {
                let _ = watcher.poll(Instant::now()).unwrap();
                watcher.is_reconnecting().then_some(true)
            });
            assert!(saw_reconnecting);

            server.set_spectate_ignore_pings(false);
            host.send_ticks(1, 10, 10, b"C10");
            let resumed = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Snapshot { .. }) => Some(e),
                _ => None,
            });
            assert!(matches!(resumed, WatcherEvent::Snapshot { set: Some(ref s), .. } if s.set_id == 1));

            // If the room disappears while the watcher reconnects, post-welcome NotFound closes cleanly.
            server.drop_spectate_room("MNP567");
            let closed = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Closed(_)) => Some(e),
                _ => None,
            });
            assert_eq!(closed, WatcherEvent::Closed("host-disconnected".into()));
        }

        #[test]
        fn host_pong_timeout_forces_reconnect_and_resumes_streaming() {
            let server = Server::start();
            let mut host = SpectateHost::connect(&server.url(), "PQR678", "host1");
            host.set_heartbeat_timeouts(Duration::from_millis(60), Duration::from_millis(80));
            wait_for(|| host.poll(Instant::now()));
            host.update_meta(RoomMeta {
                visibility: Visibility::Public,
                delay_secs: 0,
                game: "exe6".into(),
                stage: RoomStage::Playing,
                ..RoomMeta::default()
            });
            host.start_set(1, b"HDR_HPONG");
            host.send_ticks(1, 0, 10, b"C0");
            std::thread::sleep(Duration::from_millis(40));

            let mut watcher = SpectateWatcher::connect(&server.url(), "PQR678", "w1", Duration::from_secs(3)).unwrap();
            let _ = wait_for(|| watcher.poll(Instant::now()).unwrap());

            server.set_spectate_ignore_pings(true);
            wait_for(|| {
                let _ = host.poll(Instant::now());
                (!host.is_open()).then_some(())
            });
            server.set_spectate_ignore_pings(false);

            assert_eq!(
                wait_for(|| host.poll(Instant::now())),
                HostEvent::Connected { spectators: 1 }
            );
            host.send_ticks(1, 10, 10, b"C10");
            let got = wait_for(|| match watcher.poll(Instant::now()).unwrap() {
                Some(e @ WatcherEvent::Ticks { from_tick: 10, .. }) => Some(e),
                _ => None,
            });
            assert_eq!(
                got,
                WatcherEvent::Ticks {
                    set_id: 1,
                    from_tick: 10,
                    count: 10,
                    data_b64: base64_encode(b"C10"),
                }
            );
        }
    }
}
