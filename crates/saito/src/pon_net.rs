//! PoN online rollback rooms and live spectating.
//!
//! Host is always fixed slot `0` and guest is always fixed slot `1` (no mirror
//! swap). Only validated builds and random nonces travel during setup — never
//! player names, ScratchPad contents, or save files. Both peers verify a
//! rules-only SHA-256 fingerprint (excluding localized names, images, and
//! audio) before starting a deterministic rollback session ticked every
//! [`TICK`] (62 ms), including during [`Phase::Custom`].

pub(crate) mod spectate;

use doja_compat::pon::{
    Outcome,
    session::{Build, Control, Phase, Rules, Session as PonSession},
    wire,
};
use saito_netplay::{
    getgud::{Session as RollbackSession, SessionParams, World},
    link::{Delivery, InputLink},
    protocol::{HORIZON, WireInput},
};
use saito_rtc::Link;
use sha2::{Digest, Sha256};
use std::{convert::Infallible, io, sync::Arc};
use web_time::{Duration, Instant};

/// Fixed PoN simulation interval (62 ms, ~16.1 Hz) for both Custom and Battle.
pub(crate) const TICK: Duration = Duration::from_millis(62);

/// PoN-specific wire signature. Bump on any wire or simulation change.
const MAGIC: &[u8; 4] = b"PON\x01";
const HEADER_LEN: usize = 10;
const SETUP: u8 = 0;
const PLAY: u8 = 1;
const LEAVE: u8 = 2;

const NONCE_LEN: usize = 16;
const REVEAL_LEN: usize = wire::BUILD_LEN + NONCE_LEN;
const SETUP_COMMIT_LEN: usize = 32 + 32;
const SETUP_REVEAL_LEN: usize = SETUP_COMMIT_LEN + REVEAL_LEN;
const MAX_PACKET_LEN: usize = 2048;

/// Maximum speculative ticks ahead of the confirmed frontier (~1 s at 62 ms/tick).
const MAX_LEAD: usize = 16;
/// Clock-sync stall threshold tuned for 62 ms ticks (~0.5 s per tick of lead).
const SKEW_PER_STALL: i32 = 16;
/// Setup retransmission cadence until the peer's first gameplay packet arrives.
const SETUP_RESEND: Duration = Duration::from_millis(80);
/// Keepalive / ack retransmission cadence while stalled or on the result screen.
const PLAY_KEEPALIVE: Duration = Duration::from_millis(50);
/// Silence / no-progress timeout once connected (exceeds the 30 s RTC reconnect window).
const SILENCE_TIMEOUT: Duration = Duration::from_secs(45);

type Hash = [u8; 32];

/// Errors produced by a PoN online [`Room`] or spectator [`spectate::Watch`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NetError {
    Rtc(saito_rtc::Error),
    Signal(saito_signaling::Error),
    WatchClosed(bool),
    Incompatible,
    Invalid,
    Timeout,
    Desync,
    BadBuild,
    InvalidCode,
    Left,
    Unavailable,
}

impl From<saito_rtc::Error> for NetError {
    fn from(error: saito_rtc::Error) -> Self {
        Self::Rtc(error)
    }
}

/// Mutually validated match parameters agreed during commit-reveal setup.
///
/// Index `0` is always the host and index `1` is always the guest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Setup {
    pub(crate) builds: [Build; 2],
    pub(crate) seeds: [u64; 2],
}

fn canonical(control: Control) -> Control {
    match control {
        Control::Pick(slot) if slot >= 10 => Control::Wait,
        other => other,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct WireControl(Control);

impl WireInput for WireControl {
    fn encode(&self) -> (u32, u8) {
        (canonical(self.0).encode(), 0)
    }

    fn decode(word: u32, flags: u8) -> io::Result<Self> {
        if flags != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "PoN control carries no flags",
            ));
        }
        Control::decode(word)
            .map(WireControl)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid PoN control"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SimState {
    session: PonSession,
    tick: u32,
    finished_at: Option<u32>,
}

impl SimState {
    fn new(session: PonSession) -> Self {
        let finished_at = matches!(session.phase(), Phase::Finished(_)).then_some(0);
        Self {
            session,
            tick: 0,
            finished_at,
        }
    }

    fn step(&mut self, pair: [Control; 2]) {
        if self.finished_at.is_some() {
            return;
        }
        self.session.step(pair);
        self.tick = self.tick.saturating_add(1);
        if matches!(self.session.phase(), Phase::Finished(_)) {
            self.finished_at = Some(self.tick);
        }
    }
}

struct PonWorld {
    state: SimState,
    guest: bool,
}

impl World for PonWorld {
    type Input = Control;
    type State = SimState;
    type Error = Infallible;

    fn predict(&self, last_remote: &Control) -> Control {
        last_remote.predict()
    }

    fn save(&mut self) -> Result<SimState, Infallible> {
        Ok(self.state.clone())
    }

    fn load(&mut self, state: &SimState) -> Result<(), Infallible> {
        self.state.clone_from(state);
        Ok(())
    }

    fn step(&mut self, local: &Control, remotes: &[Control]) -> Result<(), Infallible> {
        let pair = if self.guest {
            [remotes[0], *local]
        } else {
            [*local, remotes[0]]
        };
        self.state.step(pair);
        Ok(())
    }
}

fn commit(rules_fp: &Hash, guest: bool, reveal: &[u8; REVEAL_LEN]) -> Hash {
    Sha256::new()
        .chain_update(MAGIC)
        .chain_update([wire::VERSION, u8::from(guest)])
        .chain_update(rules_fp)
        .chain_update(reveal)
        .finalize()
        .into()
}

fn random_nonce() -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    nonce[..8].copy_from_slice(&saito_rtc::random_u64().to_le_bytes());
    nonce[8..].copy_from_slice(&saito_rtc::random_u64().to_le_bytes());
    nonce
}

struct Handshake {
    guest: bool,
    rules_fp: Hash,
    build: Build,
    reveal: [u8; REVEAL_LEN],
    mine: Hash,
    theirs: Option<Hash>,
    setup: Option<Setup>,
}

impl Handshake {
    fn new(rules: &Rules, build: Build, guest: bool) -> Result<Self, NetError> {
        Self::with_nonce(rules, build, guest, random_nonce())
    }

    fn with_nonce(
        rules: &Rules,
        build: Build,
        guest: bool,
        nonce: [u8; NONCE_LEN],
    ) -> Result<Self, NetError> {
        if !rules.valid(&build) {
            return Err(NetError::BadBuild);
        }
        let rules_fp = rules.fingerprint();
        let mut reveal = [0u8; REVEAL_LEN];
        reveal[..wire::BUILD_LEN].copy_from_slice(&build.encode());
        reveal[wire::BUILD_LEN..].copy_from_slice(&nonce);
        let mine = commit(&rules_fp, guest, &reveal);
        Ok(Self {
            guest,
            rules_fp,
            build,
            reveal,
            mine,
            theirs: None,
            setup: None,
        })
    }

    fn write(&self, packet: &mut Vec<u8>) {
        packet.extend_from_slice(&self.rules_fp);
        packet.extend_from_slice(&self.mine);
        if self.theirs.is_some() {
            packet.extend_from_slice(&self.reveal);
        }
    }

    fn read(&mut self, rules: &Rules, bytes: &[u8]) -> Result<(), NetError> {
        if !matches!(bytes.len(), SETUP_COMMIT_LEN | SETUP_REVEAL_LEN) {
            return Err(NetError::Invalid);
        }
        if bytes[..32] != self.rules_fp {
            return Err(NetError::Incompatible);
        }
        let remote: Hash = bytes[32..64].try_into().unwrap();
        if self.theirs.is_some_and(|old| remote != old) {
            return Err(NetError::Invalid);
        }
        self.theirs = Some(remote);
        let reveal_slice = &bytes[64..];
        if reveal_slice.is_empty() {
            return Ok(());
        }
        let reveal: &[u8; REVEAL_LEN] = reveal_slice.try_into().unwrap();
        if commit(&self.rules_fp, !self.guest, reveal) != remote {
            return Err(NetError::Invalid);
        }
        if self.setup.is_some() {
            return Ok(());
        }
        let peer_build =
            Build::decode(rules, &reveal[..wire::BUILD_LEN]).ok_or(NetError::BadBuild)?;
        let (builds, reveals) = if self.guest {
            ([peer_build, self.build.clone()], [reveal, &self.reveal])
        } else {
            ([self.build.clone(), peer_build], [&self.reveal, reveal])
        };
        let digest = Sha256::new()
            .chain_update(MAGIC)
            .chain_update([wire::VERSION])
            .chain_update(self.rules_fp)
            .chain_update(reveals[0])
            .chain_update(reveals[1])
            .finalize();
        let seeds = [
            u64::from_le_bytes(digest[..8].try_into().unwrap()),
            u64::from_le_bytes(digest[8..16].try_into().unwrap()),
        ];
        self.setup = Some(Setup { builds, seeds });
        Ok(())
    }
}

struct Match {
    guest: bool,
    rules_fp: Hash,
    setup: Setup,
    sim: RollbackSession<PonWorld>,
    display: PonSession,
    stream: InputLink<WireControl>,
    drift: i32,
    stalled: bool,
    received: bool,
    confirmed: Vec<[Control; 2]>,
    confirmed_hasher: Sha256,
    confirmed_count: u32,
    broadcast: Option<Vec<[Control; 2]>>,
    result: Option<Hash>,
    peer_result: Option<Hash>,
    peer_ack: bool,
    rematch: bool,
    peer_rematch: bool,
}

impl Match {
    fn new(rules: &Rules, setup: Setup, guest: bool, broadcasting: bool) -> Result<Self, NetError> {
        let session = rules
            .start(setup.builds.clone(), setup.seeds)
            .map_err(|_| NetError::BadBuild)?;
        let initial = SimState::new(session.clone());
        Ok(Self {
            guest,
            rules_fp: rules.fingerprint(),
            setup,
            sim: RollbackSession::new(SessionParams {
                initial_state: initial.clone(),
                initial_remotes: vec![Control::Wait],
                present_delay: 0,
                world: PonWorld {
                    state: initial,
                    guest,
                },
            }),
            display: session,
            stream: InputLink::new(HORIZON),
            drift: 0,
            stalled: false,
            received: false,
            confirmed: Vec::new(),
            confirmed_hasher: Sha256::new(),
            confirmed_count: 0,
            broadcast: broadcasting.then(|| Vec::with_capacity(8)),
            result: None,
            peer_result: None,
            peer_ack: false,
            rematch: false,
            peer_rematch: false,
        })
    }

    fn verdict(&self, end_tick: u32, settled: &PonSession) -> Result<Hash, NetError> {
        let Phase::Finished(outcome) = settled.phase() else {
            return Err(NetError::Unavailable);
        };
        let winner = match outcome {
            Outcome::Left => 0u8,
            Outcome::Right => 1u8,
        };
        let mut hash = Sha256::new();
        hash.update(MAGIC);
        hash.update([wire::VERSION, winner]);
        hash.update(self.rules_fp);
        for build in &self.setup.builds {
            hash.update(build.encode());
        }
        for seed in self.setup.seeds {
            hash.update(seed.to_le_bytes());
        }
        hash.update(end_tick.to_le_bytes());
        for hp in settled.duel().hp() {
            hash.update(hp.to_le_bytes());
        }
        hash.update([settled.gauge()]);
        for chip in settled.duel().next_chips() {
            if settled.game() == doja_compat::Game::Lon {
                hash.update(chip.unwrap_or(u16::MAX).to_le_bytes());
            } else {
                // Preserve the existing PoN verdict byte for byte.
                hash.update([chip.unwrap_or(255) as u8]);
            }
        }
        hash.update(self.confirmed_hasher.clone().finalize());
        Ok(hash.finalize().into())
    }

    fn write(&mut self, packet: &mut Vec<u8>, now: u64) {
        // Keep sending the unacked input tail even after reaching a settled
        // result so the other peer can still receive the decisive final tick.
        if let Some(digest) = self.result {
            packet.push(if self.rematch {
                3
            } else if self.peer_result.is_some() {
                2
            } else {
                1
            });
            packet.extend_from_slice(&digest);
        } else {
            packet.push(0);
        }
        packet.extend_from_slice(&self.stream.datagram(now));
    }

    fn read(&mut self, bytes: &[u8], now: u64) -> Result<bool, NetError> {
        let (&flag, mut payload) = bytes.split_first().ok_or(NetError::Invalid)?;
        if flag > 3 {
            return Err(NetError::Invalid);
        }
        let had_peer_result = self.peer_result.is_some();
        if flag != 0 {
            let (digest, rest) = payload.split_first_chunk::<32>().ok_or(NetError::Invalid)?;
            if self.peer_result.is_some_and(|old| old != *digest) {
                return Err(NetError::Desync);
            }
            self.peer_result = Some(*digest);
            self.peer_ack |= flag >= 2;
            self.peer_rematch |= flag == 3;
            payload = rest;
        }
        let mut rows = Vec::new();
        self.stream
            .receive(payload, now, &mut rows)
            .map_err(|_| NetError::Invalid)?;
        self.received = true;
        for row in rows {
            let Delivery::Input {
                input,
                tick_advantage,
            } = row
            else {
                return Err(NetError::Invalid);
            };
            if self.result.is_none() {
                if self.sim.remote_queue_length(0) >= HORIZON as usize {
                    return Err(NetError::Invalid);
                }
                self.sim.add_remote_input(0, input.0, tick_advantage);
            }
        }
        self.check_result()?;
        Ok(!had_peer_result && self.peer_result.is_some() && self.result.is_some())
    }

    fn check_result(&self) -> Result<(), NetError> {
        if let (Some(a), Some(b)) = (self.result, self.peer_result)
            && a != b
        {
            return Err(NetError::Desync);
        }
        Ok(())
    }

    fn settled_outcome(&self) -> Option<Outcome> {
        match self.sim.settled_state().session.phase() {
            Phase::Finished(outcome) => Some(outcome),
            _ => None,
        }
    }

    fn done(&self) -> bool {
        self.result.is_some() && self.peer_ack
    }

    fn tick(&mut self, control: Control) -> Result<bool, NetError> {
        if self.result.is_some() {
            self.display.clone_from(&self.sim.settled_state().session);
            return Ok(false);
        }
        if (self.sim.local_queue_length() >= MAX_LEAD && self.sim.matchable() == 0)
            || self.stream.unacked() >= HORIZON / 2
        {
            return Ok(false);
        }
        if self.sim.speculation_balance() >= 0 {
            self.drift = self.drift.saturating_add(self.sim.skew()).max(0);
        }
        if !self.stalled && self.drift >= SKEW_PER_STALL {
            self.drift -= SKEW_PER_STALL;
            self.stalled = true;
            return Ok(false);
        }
        self.stalled = false;

        let input = canonical(control);
        self.stream
            .push(&WireControl(input), self.sim.local_tick_advantage());
        let advance = self.sim.advance(input).unwrap();
        let frame_session = advance.frame.state.session.clone();
        let confirmed_rows: Vec<(u32, Control, Control)> = advance
            .confirmed
            .into_iter()
            .map(|row| (row.tick, row.local, row.remotes[0]))
            .collect();

        let finished_at = self.sim.settled_state().finished_at;
        for (tick, local, remote) in confirmed_rows {
            if finished_at.is_some_and(|end| tick >= end) {
                continue;
            }
            let pair = if self.guest {
                [remote, local]
            } else {
                [local, remote]
            };
            self.confirmed_hasher
                .update([pair[0].encode() as u8, pair[1].encode() as u8]);
            self.confirmed_count += 1;
            self.confirmed.push(pair);
            if let Some(out) = &mut self.broadcast {
                out.push(pair);
            }
        }

        if let Some(end_tick) = finished_at {
            debug_assert_eq!(self.confirmed_count, end_tick);
            let settled = &self.sim.settled_state().session;
            self.display.clone_from(settled);
            self.result = Some(self.verdict(end_tick, settled)?);
        } else {
            self.display = frame_session;
        }
        self.check_result()?;
        Ok(true)
    }
}

struct RoomCore {
    rules: Arc<Rules>,
    handshake: Handshake,
    game: Option<Match>,
    round: u32,
    opened: Option<Instant>,
    last_recv: Option<Instant>,
    last_setup: Option<Instant>,
    last_game: Option<Instant>,
    millis: u64,
    progress: Option<(Instant, bool, u32)>,
    left: bool,
}

impl RoomCore {
    fn new(rules: Arc<Rules>, build: Build, guest: bool) -> Result<Self, NetError> {
        let handshake = Handshake::new(&rules, build, guest)?;
        Ok(Self {
            rules,
            handshake,
            game: None,
            round: 0,
            opened: None,
            last_recv: None,
            last_setup: None,
            last_game: None,
            millis: 0,
            progress: None,
            left: false,
        })
    }

    fn header(&self, kind: u8) -> Vec<u8> {
        let mut buf = Vec::with_capacity(160);
        buf.extend_from_slice(MAGIC);
        buf.push(wire::VERSION);
        buf.extend_from_slice(&self.round.to_le_bytes());
        buf.push(kind);
        debug_assert_eq!(buf.len(), HEADER_LEN);
        buf
    }

    fn update_millis(&mut self, now: Instant) {
        if let Some(opened) = self.opened {
            self.millis = now.saturating_duration_since(opened).as_millis() as u64;
        }
    }

    fn rematch_status(&self) -> (bool, bool) {
        self.game
            .as_ref()
            .map_or((false, false), |g| (g.rematch, g.peer_rematch))
    }

    fn done(&self) -> bool {
        self.game.as_ref().is_some_and(Match::done)
    }

    fn next_round(&mut self) -> Result<(), NetError> {
        self.round = self.round.checked_add(1).ok_or(NetError::Invalid)?;
        self.handshake = Handshake::new(
            &self.rules,
            self.handshake.build.clone(),
            self.handshake.guest,
        )?;
        self.game = None;
        self.progress = None;
        self.last_setup = None;
        self.last_game = None;
        Ok(())
    }

    fn receive(&mut self, data: &[u8], now: Instant) -> Result<bool, NetError> {
        if data.len() > MAX_PACKET_LEN {
            return Err(NetError::Invalid);
        }
        let (header, payload) = data
            .split_first_chunk::<HEADER_LEN>()
            .ok_or(NetError::Incompatible)?;
        if &header[..4] != MAGIC || header[4] != wire::VERSION {
            return Err(NetError::Incompatible);
        }
        // Leaving ends the room immediately even across a rematch handoff.
        if header[9] == LEAVE {
            if !payload.is_empty() {
                return Err(NetError::Invalid);
            }
            return Err(NetError::Left);
        }
        let round = u32::from_le_bytes(header[5..9].try_into().unwrap());
        if round < self.round {
            self.last_recv = Some(now);
            return Ok(false);
        }
        if round > self.round {
            // Peer saw our rematch request and moved on, even if its own flag=3 got lost.
            if round != self.round.saturating_add(1) || !self.rematch_status().0 {
                return Err(NetError::Invalid);
            }
            self.next_round()?;
        }
        self.update_millis(now);
        let urgent = match header[9] {
            SETUP => {
                self.handshake.read(&self.rules, payload)?;
                false
            }
            PLAY => {
                if let Some(game) = &mut self.game {
                    game.read(payload, self.millis)?
                } else {
                    false
                }
            }
            _ => return Err(NetError::Invalid),
        };
        self.last_recv = Some(now);
        Ok(urgent)
    }

    fn maintain(
        &mut self,
        now: Instant,
        urgent_send: bool,
        broadcast: &mut Option<spectate::Broadcast>,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<Option<Setup>, NetError> {
        let mut started = None;
        if self.game.is_none()
            && let Some(setup) = self.handshake.setup.clone()
        {
            let broadcasting = broadcast
                .as_mut()
                .is_some_and(|host| host.start(&self.rules, &setup));
            self.game = Some(Match::new(
                &self.rules,
                setup.clone(),
                self.handshake.guest,
                broadcasting,
            )?);
            started = Some(setup);
        }

        if let Some(game) = &mut self.game
            && game.result.is_some()
            && let Some(host) = broadcast.as_mut()
        {
            let settled_end = game.result.is_some();
            let done = game.done();
            if let Some(pending) = &mut game.broadcast {
                host.flush(
                    pending,
                    settled_end,
                    done,
                    game.sim.settled_state().session.duel().hp(),
                );
            }
        }

        if self.rematch_status() == (true, true) {
            self.next_round()?;
            started = None;
        }

        if self
            .last_recv
            .is_some_and(|t| now.saturating_duration_since(t) > SILENCE_TIMEOUT)
        {
            return Err(NetError::Timeout);
        }

        let has_game = self.game.is_some();
        let tick = self.game.as_ref().map_or(0, |g| g.sim.settled_tick());
        let (since, prev_game, prev_tick) = *self.progress.get_or_insert((now, has_game, tick));
        if (prev_game, prev_tick) != (has_game, tick) || self.done() {
            self.progress = Some((now, has_game, tick));
        } else if now.saturating_duration_since(since) > SILENCE_TIMEOUT {
            return Err(NetError::Timeout);
        }

        if self.game.as_ref().is_none_or(|g| !g.received)
            && self
                .last_setup
                .is_none_or(|t| now.saturating_duration_since(t) >= SETUP_RESEND)
        {
            let mut buf = self.header(SETUP);
            self.handshake.write(&mut buf);
            out.push(buf);
            self.last_setup = Some(now);
        }

        if self.game.is_some()
            && (urgent_send
                || self
                    .last_game
                    .is_none_or(|t| now.saturating_duration_since(t) >= PLAY_KEEPALIVE))
        {
            let mut buf = self.header(PLAY);
            if let Some(game) = &mut self.game {
                game.write(&mut buf, self.millis);
            }
            out.push(buf);
            self.last_game = Some(now);
        }

        Ok(started)
    }

    fn tick(
        &mut self,
        control: Control,
        now: Instant,
        broadcast: &mut Option<spectate::Broadcast>,
    ) -> Result<(bool, Option<Vec<u8>>), NetError> {
        self.update_millis(now);
        let Some(game) = &mut self.game else {
            return Ok((false, None));
        };
        if game.done() {
            game.display.clone_from(&game.sim.settled_state().session);
            return Ok((false, None));
        }
        let advanced = game.tick(control)?;
        if let Some(host) = broadcast.as_mut() {
            let settled_end = game.result.is_some();
            let done = game.done();
            if let Some(pending) = &mut game.broadcast {
                host.flush(
                    pending,
                    settled_end,
                    done,
                    game.sim.settled_state().session.duel().hp(),
                );
            }
        }
        let packet = if advanced {
            let mut buf = self.header(PLAY);
            if let Some(game) = &mut self.game {
                game.write(&mut buf, self.millis);
            }
            self.last_game = Some(now);
            Some(buf)
        } else {
            None
        };
        Ok((advanced, packet))
    }
}

/// A two-player PoN WebRTC rollback room.
///
/// Typical integration loop:
/// 1. Construct with [`Room::new`], optionally attach [`Room::broadcast`] on the
///    host once [`Room::code`] is available.
/// 2. Call [`Room::poll`] every frame. When setup completes it automatically
///    starts the match and returns `Ok(Some(setup))` once for that round.
/// 3. Once [`Room::game`] is `Some(_)`, call [`Room::tick`] every [`TICK`]
///    (62 ms) during both [`Phase::Custom`] and [`Phase::Battle`] until
///    [`Room::done`] is `true` (do not stop early on a speculative finish).
/// 4. Drain confirmed `[host, guest]` input pairs with [`Room::drain_confirmed`]
///    for deterministic replay recording on either peer.
pub(crate) struct Room {
    /// Optional host-side live spectator broadcaster.
    pub(crate) broadcast: Option<spectate::Broadcast>,
    link: Link,
    core: RoomCore,
}

impl Room {
    /// Create a PoN room on top of an established or connecting RTC `link`.
    ///
    /// Validates `build` against `rules` immediately (`NetError::BadBuild` on
    /// failure). Host (`guest == false`) always owns slot `0`; guest
    /// (`guest == true`) always owns slot `1`.
    pub(crate) fn new(
        link: Link,
        rules: Arc<Rules>,
        build: Build,
        guest: bool,
    ) -> Result<Self, NetError> {
        Ok(Self {
            broadcast: None,
            link,
            core: RoomCore::new(rules, build, guest)?,
        })
    }

    /// Whether this peer is the guest (slot `1`) rather than the host (slot `0`).
    pub(crate) fn guest(&self) -> bool {
        self.core.handshake.guest
    }

    /// Fixed logical slot owned by this peer: `0` for host, `1` for guest.
    pub(crate) fn slot(&self) -> usize {
        usize::from(self.guest())
    }

    /// Invite room code assigned by the signaling server, if any.
    pub(crate) fn code(&self) -> Option<&str> {
        self.link.code()
    }

    /// Whether the underlying WebRTC data channel is currently open.
    pub(crate) fn connected(&self) -> bool {
        self.link.is_open()
    }

    /// Mutually validated match setup for the active round, once handshake finishes.
    pub(crate) fn setup(&self) -> Option<&Setup> {
        self.core.game.as_ref().map(|g| &g.setup)
    }

    /// Current presented PoN [`PonSession`] to render, or `None` during setup.
    ///
    /// May reflect speculative remote prediction during live play; use
    /// [`Room::outcome`] and [`Room::done`] (never a speculative
    /// [`Phase::Finished`]) to decide when the match has ended.
    pub(crate) fn game(&self) -> Option<&PonSession> {
        self.core.game.as_ref().map(|g| &g.display)
    }

    /// Authoritative settled PoN [`PonSession`], built only from confirmed inputs.
    pub(crate) fn settled_game(&self) -> Option<&PonSession> {
        self.core
            .game
            .as_ref()
            .map(|g| &g.sim.settled_state().session)
    }

    /// Confirmed match outcome from the settled timeline, or `None` while still
    /// playing or if a finish is only speculative.
    pub(crate) fn outcome(&self) -> Option<Outcome> {
        self.core.game.as_ref().and_then(Match::settled_outcome)
    }

    /// `true` once the settled finish is confirmed locally and acknowledged with
    /// a matching verdict digest by the peer.
    pub(crate) fn done(&self) -> bool {
        self.core.done()
    }

    /// Vote for a rematch once [`Room::done`] is `true`.
    pub(crate) fn rematch(&mut self) {
        if let Some(game) = &mut self.core.game
            && game.done()
        {
            game.rematch = true;
        }
    }

    /// `(local_wants_rematch, peer_wants_rematch)` for the finished match.
    pub(crate) fn rematch_status(&self) -> (bool, bool) {
        self.core.rematch_status()
    }

    /// Drain newly confirmed `[slot0_host, slot1_guest]` input pairs in exact
    /// tick order. Suitable for replay recording from either peer; excludes
    /// speculative inputs and stops at the exact confirmed finish tick.
    pub(crate) fn drain_confirmed(&mut self) -> Vec<[Control; 2]> {
        self.core
            .game
            .as_mut()
            .map_or_else(Vec::new, |g| std::mem::take(&mut g.confirmed))
    }

    /// Poll network I/O, spectator broadcast, handshake, rematch, and timeouts.
    ///
    /// Returns `Ok(Some(setup))` once per round when handshake completes and
    /// [`Room::game`] becomes available.
    pub(crate) fn poll(&mut self, now: Instant) -> Result<Option<Setup>, NetError> {
        if let Some(host) = &mut self.broadcast {
            host.poll(now);
        }
        self.link.poll()?;
        if self.core.opened.is_none() && !self.connected() {
            return Ok(None);
        }
        let opened = *self.core.opened.get_or_insert(now);
        self.core.last_recv.get_or_insert(opened);
        self.core.update_millis(now);

        let mut urgent_send = false;
        while let Some(bytes) = self.link.recv()? {
            let packet = bytes.to_vec();
            urgent_send |= self.core.receive(&packet, now)?;
        }

        let mut outgoing = Vec::new();
        let started = self
            .core
            .maintain(now, urgent_send, &mut self.broadcast, &mut outgoing)?;
        for packet in outgoing {
            self.link.send(&packet)?;
        }
        Ok(started)
    }

    /// Advance the rollback simulation by one 62 ms tick (including during
    /// [`Phase::Custom`]).
    ///
    /// Returns `Ok(true)` if `control` was consumed and sent to the peer, or
    /// `Ok(false)` if no match is active, the match is already settled/done, or
    /// this tick stalled for rollback lead limit or clock sync (in which case
    /// `control` was not consumed).
    pub(crate) fn tick(&mut self, control: Control, now: Instant) -> Result<bool, NetError> {
        let (advanced, packet) = self.core.tick(control, now, &mut self.broadcast)?;
        if let Some(buf) = packet {
            self.link.send(&buf)?;
        }
        Ok(advanced)
    }

    /// Send a graceful `LEAVE` notification immediately (idempotent; also sent
    /// automatically when [`Room`] is dropped).
    pub(crate) fn leave(&mut self) {
        if !self.core.left {
            self.core.left = true;
            let _ = self.link.send(&self.core.header(LEAVE));
        }
    }

    /// Short status label (`P1` / `P2` with smoothed RTT or `…` while stalled).
    pub(crate) fn info(&self) -> String {
        let seat = if self.guest() { "P2" } else { "P1" };
        let Some(g) = &self.core.game else {
            return seat.into();
        };
        if !self.connected() || g.sim.local_queue_length() >= MAX_LEAD {
            return format!("{seat}  ·  …");
        }
        match g.stream.stats().srtt {
            Some(ms) => format!("{seat}  ·  {ms:.0} ms"),
            None => seat.into(),
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.leave();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use doja_compat::{
        Game, ScratchPad,
        animation::AnimationBank,
        pon::{
            Command, Direction,
            folder::{Chip, Folder, Limits, SLOTS},
        },
    };
    use saito_netplay::network::{Network, NetworkConfig};
    use std::io::{Cursor, Write};
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

    fn zip_data_dat(raw: &[u8]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file("data.dat", opts).unwrap();
            zip.write_all(raw).unwrap();
            zip.finish().unwrap();
        }
        let bytes = cursor.into_inner();
        assert_eq!(bytes[6] & 8, 0, "seekable zip must populate local header");
        bytes
    }

    /// Build a minimal valid synthetic PoN ScratchPad in memory so tests run
    /// without external sample files while exercising the real `doja_compat`
    /// parsers, `Rules::fingerprint`, `Build::decode`, and `Session::step`.
    pub(crate) fn synthetic_rules(
        name_prefix: &str,
        cannon_power: u16,
        audio_fill: u8,
    ) -> Arc<Rules> {
        let mut anim_tables: Vec<Vec<u8>> = Vec::with_capacity(56);
        let push_i32 = |buf: &mut Vec<u8>, v: i32| buf.extend_from_slice(&v.to_be_bytes());
        for idx in 0..56usize {
            let mut t = Vec::new();
            let cuts = if idx == 42 { 15 } else { 1 };
            push_i32(&mut t, cuts);
            for _ in 0..cuts {
                for v in [0, 0, 16, 16, 0, 0] {
                    push_i32(&mut t, v);
                }
            }
            if idx < 42 {
                // 2 sequences: seq 0 (looping idle, 2 ticks), seq 1 (non-looping, 6 ticks).
                push_i32(&mut t, 2);
                for len in [2, 6] {
                    push_i32(&mut t, len);
                    for _ in 0..len {
                        push_i32(&mut t, 0);
                        push_i32(&mut t, 0);
                        push_i32(&mut t, 0);
                    }
                }
            }
            anim_tables.push(t);
        }
        let mut entry0_raw = Vec::new();
        for t in &anim_tables {
            push_i32(&mut entry0_raw, t.len() as i32);
        }
        for t in &anim_tables {
            entry0_raw.extend_from_slice(t);
        }
        let entry0 = zip_data_dat(&entry0_raw);

        // Entry 20: 34 PA recipes (raw, 34 * 8 bytes).
        let mut entry20 = Vec::with_capacity(34 * 8);
        for _ in 0..34 {
            let word = (181u32 << 20) | 1u32 | (2u32 << 5) | (100u32.min(26) << 10);
            entry20.extend_from_slice(&[0, 2, 2, 2]);
            entry20.extend_from_slice(&word.to_be_bytes());
        }

        // Entry 21: 510 chip-code pairs (zipped).
        let mut list = Vec::with_capacity(510 * 2);
        list.extend_from_slice(&[0, 100, 1, 100]);
        for id in 2..=180u8 {
            list.extend_from_slice(&[id, 1]); // A
        }
        for id in 2..=180u8 {
            list.extend_from_slice(&[id, 2]); // B
        }
        for id in 2..=150u8 {
            list.extend_from_slice(&[id, 100]); // *
        }
        list.extend_from_slice(&[0, 0]);
        assert_eq!(list.len(), 510 * 2);
        let entry21 = zip_data_dat(&list);

        // Entry 22: 212 * 16-byte names (zipped).
        let mut names = vec![0u8; 212 * 16];
        for id in 2..=180usize {
            let label = format!("{name_prefix}{id:03}");
            let bytes = label.as_bytes();
            let len = bytes.len().min(15);
            names[id * 16..id * 16 + len].copy_from_slice(&bytes[..len]);
        }
        let entry22 = zip_data_dat(&names);

        // Entry 23: 213 * 8-byte tips (zipped).
        let mut tips = vec![0u8; 213 * 8];
        for id in 0..=208usize {
            let (power, atk): (u16, u8) = match id {
                0 => (10, 0),           // normal buster
                1 => (30, 1),           // charged buster
                2 => (cannon_power, 2), // cannon
                3 => (80, 2),
                4 => (120, 2),
                94 => (50, 3),   // recovery
                181 => (300, 2), // PA
                _ => (40, 2),
            };
            let row = &mut tips[id * 8..id * 8 + 8];
            row[2..4].copy_from_slice(&power.to_be_bytes());
            row[4] = 0;
            row[6] = 4; // memory
            row[7] = atk;
        }
        let entry23 = zip_data_dat(&tips);

        // Entry 24: 265 * 8-byte attacks (zipped).
        let mut attacks = vec![0u8; 265 * 8];
        // Attack 0 & 1: buster (delay=0, motion=2, pattern=0, no flinch).
        attacks[3] = 2;
        attacks[8 + 3] = 2;
        // Attack 2: line chip (delay=1, motion=2, pattern=1, flinch=1).
        attacks[16] = 1;
        attacks[16 + 3] = 2;
        attacks[16 + 6] = 1;
        attacks[16 + 7] = 1 << 3;
        // Attack 3: recovery (delay=0, motion=0, pattern=2, no flinch).
        attacks[24 + 6] = 2;
        let entry24 = zip_data_dat(&attacks);

        // Entry 25: 227 * 12-byte hit patterns (zipped; KouSet reverses bytes within each 4-byte word).
        let mut patterns = vec![0u8; 227 * 12];
        let write_pat = |buf: &mut [u8], idx: usize, p: [u8; 12]| {
            let slot = &mut buf[idx * 12..idx * 12 + 12];
            for i in 0..12 {
                slot[i ^ 3] = p[i];
            }
        };
        write_pat(&mut patterns, 0, [1, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0]);
        write_pat(&mut patterns, 1, [1, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0]);
        write_pat(&mut patterns, 2, [0, 0, 0, 0, 0, 0, 0, 26, 0, 0, 0, 0]);
        let entry25 = zip_data_dat(&patterns);

        // Entry 26: 22 * 8-byte motions (raw).
        let mut entry26 = vec![0u8; 22 * 8];
        for m in 0..22usize {
            let row = &mut entry26[m * 8..m * 8 + 8];
            row[1] = if m == 0 { 0 } else { 1 }; // seq 0 loops (idle), seq 1 finite
            row[2] = 0; // table 0
            row[3] = 1; // 1 layer
            row[6] = 0; // wait index 0
        }

        // Entry 36: 45 * 8-byte waits (zipped, all zeros).
        let entry36 = zip_data_dat(&vec![0u8; 45 * 8]);

        let mut entries: Vec<Vec<u8>> = vec![Vec::new(); 37];
        entries[0] = entry0;
        entries[18] = [0, 1, 0, 2].repeat(29);
        entries[20] = entry20;
        entries[21] = entry21;
        entries[22] = entry22;
        entries[23] = entry23;
        entries[24] = entry24;
        entries[25] = entry25;
        entries[26] = entry26;
        entries[36] = entry36;

        let mut sp = vec![0u8; Game::Pon.payload_len()];
        let mut cursor = 3544usize;
        for (i, data) in entries.iter().enumerate() {
            sp[i * 4..i * 4 + 4].copy_from_slice(&(data.len() as u32).to_be_bytes());
            sp[cursor..cursor + data.len()].copy_from_slice(data);
            cursor += data.len();
        }
        assert!(cursor < 420_624);
        // Fill audio region with caller-chosen bytes to verify rules fingerprint ignores audio.
        sp[420_624..421_000].fill(audio_fill);

        let pad = ScratchPad::open(&sp).unwrap();
        let bank = AnimationBank::read(&pad).unwrap();
        Arc::new(Rules::read(&pad, &bank).unwrap())
    }

    pub(crate) fn starter_build(rules: &Rules, hp: u16, attack_level: u8) -> Build {
        let mut slots = [Chip { id: 2, code: 1 }; SLOTS];
        let ids = [2, 3, 4, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 94, 2];
        for (i, &id) in ids.iter().enumerate() {
            slots[i * 2] = Chip { id, code: 1 };
            slots[i * 2 + 1] = Chip {
                id,
                code: if i == 14 { 100 } else { 2 },
            };
        }
        let folder = Folder::new(rules.catalog(), slots, Some(0), Limits::default()).unwrap();
        Build {
            navicust: Default::default(),
            folder,
            hp,
            attack_level,
        }
    }

    fn alt_build(rules: &Rules, hp: u16, attack_level: u8) -> Build {
        let mut slots = [Chip { id: 2, code: 1 }; SLOTS];
        let ids = [3, 4, 2, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 94, 3];
        for (i, &id) in ids.iter().enumerate() {
            slots[i * 2] = Chip { id, code: 1 };
            slots[i * 2 + 1] = Chip {
                id,
                code: if i == 14 { 100 } else { 2 },
            };
        }
        let folder = Folder::new(rules.catalog(), slots, Some(2), Limits::default()).unwrap();
        Build {
            navicust: Default::default(),
            folder,
            hp,
            attack_level,
        }
    }

    #[test]
    fn rules_fingerprint_excludes_names_and_audio_and_detects_rule_diff() {
        let jp = synthetic_rules("JP", 50, 0xaa);
        let en = synthetic_rules("EN", 50, 0x55);
        let modded = synthetic_rules("JP", 60, 0xaa);
        assert_eq!(jp.fingerprint(), en.fingerprint());
        assert_ne!(jp.fingerprint(), modded.fingerprint());

        let mut host =
            Handshake::with_nonce(&jp, starter_build(&jp, 500, 1), false, [1; 16]).unwrap();
        let mut guest_ok =
            Handshake::with_nonce(&en, alt_build(&en, 400, 2), true, [2; 16]).unwrap();
        let mut guest_bad =
            Handshake::with_nonce(&modded, starter_build(&modded, 500, 1), true, [3; 16]).unwrap();

        let packet = |h: &Handshake| {
            let mut p = Vec::new();
            h.write(&mut p);
            p
        };
        assert_eq!(
            guest_bad.read(&modded, &packet(&host)),
            Err(NetError::Incompatible)
        );
        guest_ok.read(&en, &packet(&host)).unwrap();
        host.read(&jp, &packet(&guest_ok)).unwrap();
        guest_ok.read(&en, &packet(&host)).unwrap();
        assert_eq!(host.setup, guest_ok.setup);
    }

    #[test]
    fn handshake_binds_seat_validates_builds_and_handles_reordering() {
        let rules = synthetic_rules("JP", 50, 0x00);
        let mut host_build = starter_build(&rules, 500, 1);
        host_build.navicust = rules.navicust.equip(host_build.navicust, 0).unwrap();
        let guest_build = alt_build(&rules, 600, 3);

        // Invalid local build rejected immediately.
        let bad_hp = Build {
            hp: 0,
            ..host_build.clone()
        };
        assert_eq!(
            Handshake::new(&rules, bad_hp, false).err(),
            Some(NetError::BadBuild)
        );
        let bad_atk = Build {
            attack_level: 6,
            ..host_build.clone()
        };
        assert_eq!(
            Handshake::new(&rules, bad_atk, false).err(),
            Some(NetError::BadBuild)
        );

        let mut host =
            Handshake::with_nonce(&rules, host_build.clone(), false, [0x10; 16]).unwrap();
        let mut guest =
            Handshake::with_nonce(&rules, guest_build.clone(), true, [0x20; 16]).unwrap();
        let packet = |h: &Handshake| {
            let mut p = Vec::new();
            h.write(&mut p);
            p
        };

        let host_commit = packet(&host);
        assert_eq!(host_commit.len(), SETUP_COMMIT_LEN);
        // Seat binding: host cannot accept its own commit as guest.
        assert_ne!(commit(&rules.fingerprint(), true, &host.reveal), host.mine);

        guest.read(&rules, &host_commit).unwrap();
        let guest_reveal = packet(&guest);
        assert_eq!(guest_reveal.len(), SETUP_REVEAL_LEN);
        host.read(&rules, &guest_reveal).unwrap();
        let host_reveal = packet(&host);
        assert_eq!(host_reveal.len(), SETUP_REVEAL_LEN);

        // Tampered reveal is rejected.
        let mut tampered = host_reveal.clone();
        tampered[SETUP_COMMIT_LEN + 5] ^= 1;
        assert_eq!(guest.read(&rules, &tampered), Err(NetError::Invalid));

        // Tampered commitment after initial commitment is rejected.
        let mut changed_commit = host_commit.clone();
        changed_commit[32] ^= 1;
        assert_eq!(guest.read(&rules, &changed_commit), Err(NetError::Invalid));

        // Out-of-order / duplicate packets succeed and produce identical setup (no mirror).
        guest.read(&rules, &host_reveal).unwrap();
        guest.read(&rules, &host_commit).unwrap();
        guest.read(&rules, &host_reveal).unwrap();

        let setup = host.setup.clone().unwrap();
        assert_eq!(guest.setup.as_ref(), Some(&setup));
        assert_eq!(setup.builds, [host_build, guest_build]);
        assert_ne!(setup.seeds[0], setup.seeds[1]);

        // Validly committed packet carrying an invalid build fails with BadBuild.
        let mut bad_reveal = [0u8; REVEAL_LEN];
        bad_reveal[..wire::BUILD_LEN].copy_from_slice(&setup.builds[1].encode());
        bad_reveal[0] = 0;
        bad_reveal[1] = 0; // hp = 0
        let bad_commit = commit(&rules.fingerprint(), true, &bad_reveal);
        let mut bad_pkt = Vec::with_capacity(SETUP_REVEAL_LEN);
        bad_pkt.extend_from_slice(&rules.fingerprint());
        bad_pkt.extend_from_slice(&bad_commit);
        bad_pkt.extend_from_slice(&bad_reveal);
        let mut fresh_host =
            Handshake::with_nonce(&rules, setup.builds[0].clone(), false, [0x30; 16]).unwrap();
        assert_eq!(fresh_host.read(&rules, &bad_pkt), Err(NetError::BadBuild));
    }

    #[test]
    fn packet_parsing_leave_rematch_and_silence_timeout() {
        let rules = synthetic_rules("JP", 50, 0x00);
        let build = starter_build(&rules, 500, 1);
        let t0 = Instant::now();
        let mut core = RoomCore::new(rules.clone(), build, false).unwrap();
        core.opened = Some(t0);
        core.last_recv = Some(t0);

        // Wrong signature or version -> Incompatible.
        assert_eq!(
            core.receive(b"GP\0\x02\x01\0\0\0\0\0", t0),
            Err(NetError::Incompatible)
        );
        assert_eq!(
            core.receive(b"PON\x01\x01\0\0\0\0\0", t0),
            Err(NetError::Incompatible)
        );
        assert_eq!(core.receive(b"PON", t0), Err(NetError::Incompatible));
        // Oversized packet -> Invalid.
        assert_eq!(
            core.receive(&vec![0u8; MAX_PACKET_LEN + 1], t0),
            Err(NetError::Invalid)
        );
        // Unknown kind -> Invalid.
        assert_eq!(core.receive(&core.header(99), t0), Err(NetError::Invalid));
        // Future round without local rematch -> Invalid.
        let mut future = core.header(SETUP);
        future[5..9].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(core.receive(&future, t0), Err(NetError::Invalid));
        // LEAVE with trailing bytes -> Invalid; valid LEAVE -> Left even across rounds.
        let mut bad_leave = core.header(LEAVE);
        bad_leave.push(0);
        assert_eq!(core.receive(&bad_leave, t0), Err(NetError::Invalid));
        let leave_round0 = core.header(LEAVE);
        let stale_play = core.header(PLAY);
        core.next_round().unwrap();
        assert_eq!(core.receive(&stale_play, t0), Ok(false));
        assert_eq!(core.receive(&leave_round0, t0), Err(NetError::Left));

        // Silence / progress timeout after SILENCE_TIMEOUT while connected.
        let mut out = Vec::new();
        let mut bc = None;
        core.maintain(t0, false, &mut bc, &mut out).unwrap();
        assert!(!out.is_empty()); // initial SETUP sent
        let late = t0 + SILENCE_TIMEOUT + Duration::from_secs(1);
        assert_eq!(
            core.maintain(late, false, &mut bc, &mut out),
            Err(NetError::Timeout)
        );
    }

    #[test]
    fn play_packet_rejects_invalid_controls_flags_and_desync() {
        let rules = synthetic_rules("JP", 50, 0x00);
        let build = starter_build(&rules, 500, 1);
        let setup = Setup {
            builds: [build.clone(), build],
            seeds: [1, 2],
        };
        let mut m = Match::new(&rules, setup, false, false).unwrap();

        // Invalid flag (> 3) and truncated result digest.
        assert_eq!(m.read(&[], 0), Err(NetError::Invalid));
        assert_eq!(m.read(&[4], 0), Err(NetError::Invalid));
        assert_eq!(m.read(&[1, 0, 1, 2], 0), Err(NetError::Invalid));

        // Invalid control word (31 is undefined) sent over rennet -> Invalid.
        let mut raw_link: InputLink<u32> = InputLink::new(HORIZON);
        raw_link.push(&31, 0);
        let mut pkt = vec![0u8];
        pkt.extend_from_slice(&raw_link.datagram(0));
        assert_eq!(m.read(&pkt, 0), Err(NetError::Invalid));

        // The first invalid packet ends that stream. Reusing its receive
        // cursor would discard sequence zero as a duplicate.
        let mut m = Match::new(&rules, m.setup.clone(), false, false).unwrap();
        // Unexpected RoundEnd marker -> Invalid.
        let mut marker_link: InputLink<WireControl> = InputLink::new(HORIZON);
        marker_link.push_round_end();
        let mut pkt = vec![0u8];
        pkt.extend_from_slice(&marker_link.datagram(0));
        assert_eq!(m.read(&pkt, 0), Err(NetError::Invalid));

        let mut m = Match::new(&rules, m.setup.clone(), false, false).unwrap();
        // Conflicting peer verdicts -> Desync.
        let mut ok_link: InputLink<WireControl> = InputLink::new(HORIZON);
        let dgram = ok_link.datagram(0);
        let mut p1 = vec![1u8];
        p1.extend_from_slice(&[0xaa; 32]);
        p1.extend_from_slice(&dgram);
        m.read(&p1, 0).unwrap();

        let mut p2 = vec![1u8];
        p2.extend_from_slice(&[0xbb; 32]);
        p2.extend_from_slice(&dgram);
        assert_eq!(m.read(&p2, 1), Err(NetError::Desync));
    }

    #[test]
    fn two_peers_rollback_custom_and_battle_match_lockstep_and_spectate() {
        let rules = synthetic_rules("JP", 50, 0x00);
        let host_build = starter_build(&rules, 100, 1);
        let guest_build = alt_build(&rules, 100, 1);

        let t0 = Instant::now();
        let mut cores = [
            RoomCore::new(rules.clone(), host_build, false).unwrap(),
            RoomCore::new(rules.clone(), guest_build, true).unwrap(),
        ];
        for c in &mut cores {
            c.opened = Some(t0);
            c.last_recv = Some(t0);
        }

        // Lossy, reordered, delayed network with a mid-match outage (> MAX_LEAD ticks).
        let mut cfg = NetworkConfig::lossy(2, 5, 100, 350, 120);
        cfg.outage = Some((25, 45));
        let mut lines = [Network::new(cfg, 41), Network::new(cfg, 42)];

        // Scripted inputs covering Custom screen selection, held-buster prediction,
        // movement, chip firing, and a second Custom cycle if needed.
        let scripted = |tick: u32, seat: usize| -> Control {
            match (tick, seat) {
                (1, 0) => Control::Pick(0),
                (2, 1) => Control::Pick(0),
                (3, 0) => Control::Confirm,
                (5, 1) => Control::Confirm,
                (10..=14, 0) => Control::Play(Command {
                    buster_held: true,
                    ..Command::default()
                }),
                (15, 0) => Control::Play(Command {
                    direction: Some(Direction::Up),
                    ..Command::default()
                }),
                (18, 0) => Control::Play(Command {
                    direction: Some(Direction::Down),
                    ..Command::default()
                }),
                (22, 0) => Control::Play(Command {
                    use_chip: true,
                    ..Command::default()
                }),
                (26, 1) => Control::Play(Command {
                    direction: Some(Direction::Up),
                    ..Command::default()
                }),
                (30, 1) => Control::Play(Command {
                    direction: Some(Direction::Down),
                    ..Command::default()
                }),
                (34, 1) => Control::Play(Command {
                    use_chip: true,
                    ..Command::default()
                }),
                // A flinch can cancel one player's earlier move. Regroup
                // on the top row before exchanging the remaining shots.
                (48 | 54 | 60, _) => Control::Play(Command {
                    direction: Some(Direction::Up),
                    ..Command::default()
                }),
                (t, 0) if t >= 66 && t % 12 == 0 => Control::Play(Command {
                    buster_held: true,
                    ..Command::default()
                }),
                (t, 1) if t >= 66 && t % 15 == 0 => Control::Play(Command {
                    buster_held: true,
                    ..Command::default()
                }),
                _ => Control::Wait,
            }
        };

        let mut setups: [Option<Setup>; 2] = [None, None];
        let mut recorded: [Vec<[Control; 2]>; 2] = [Vec::new(), Vec::new()];
        let mut rollbacks = [0usize; 2];
        let mut stalls = [0usize; 2];
        let mut none_bc: Option<spectate::Broadcast> = None;

        for step in 0u64..4000 {
            let now = t0 + Duration::from_millis(step * 62);
            for i in 0..2 {
                let mut urgent = false;
                for buf in lines[1 - i].receive(step) {
                    urgent |= cores[i].receive(&buf, now).unwrap();
                }
                let mut outgoing = Vec::new();
                if let Some(setup) = cores[i]
                    .maintain(now, urgent, &mut none_bc, &mut outgoing)
                    .unwrap()
                {
                    setups[i] = Some(setup);
                }
                for pkt in outgoing {
                    lines[i].send(step, pkt);
                }
                if let Some(game) = &cores[i].game
                    && !game.done()
                {
                    let frontier = game.sim.local_frontier();
                    let ctrl = scripted(frontier, i);
                    let (advanced, pkt) = cores[i].tick(ctrl, now, &mut none_bc).unwrap();
                    if let Some(pkt) = pkt {
                        lines[i].send(step, pkt);
                    }
                    let g = cores[i].game.as_mut().unwrap();
                    if advanced {
                        rollbacks[i] += usize::from(g.sim.last_misprediction_depth() > 0);
                    } else if g.result.is_none() {
                        stalls[i] += 1;
                    }
                    recorded[i].extend(std::mem::take(&mut g.confirmed));
                }
            }
            if cores.iter().all(RoomCore::done) {
                break;
            }
        }

        assert!(cores.iter().all(RoomCore::done));
        assert_eq!(setups[0], setups[1]);
        assert!(rollbacks.iter().all(|&n| n > 0), "rollbacks={rollbacks:?}");
        assert!(stalls.iter().all(|&n| n > 0), "stalls={stalls:?}");

        // Both peers drained the exact same confirmed pairs in canonical [host, guest] order.
        for i in 0..2 {
            let g = cores[i].game.as_mut().unwrap();
            recorded[i].extend(std::mem::take(&mut g.confirmed));
        }
        assert!(!recorded[0].is_empty());
        assert_eq!(recorded[0], recorded[1]);

        // Replay confirmed pairs from scratch and verify exact lockstep match.
        let setup = setups[0].clone().unwrap();
        let mut replay = rules.start(setup.builds.clone(), setup.seeds).unwrap();
        for (idx, &pair) in recorded[0].iter().enumerate() {
            assert_eq!(pair, [scripted(idx as u32, 0), scripted(idx as u32, 1)]);
            assert!(!matches!(replay.phase(), Phase::Finished(_)));
            replay.step(pair);
        }
        assert!(matches!(replay.phase(), Phase::Finished(_)));
        for c in &cores {
            let g = c.game.as_ref().unwrap();
            assert_eq!(g.display, replay);
            assert_eq!(g.sim.settled_state().session, replay);
        }

        // Spectating the host's confirmed stream reproduces the exact same final state.
        let spectated =
            spectate::Watch::replay_through_stream(&rules, &setup, &recorded[0]).unwrap();
        assert_eq!(spectated, replay);
    }

    #[test]
    fn prediction_uses_control_predict_and_canonicalizes_pick() {
        let rules = synthetic_rules("JP", 50, 0x00);
        let build = starter_build(&rules, 100, 1);
        let session = rules.start([build.clone(), build], [1, 2]).unwrap();
        let world = PonWorld {
            state: SimState::new(session),
            guest: false,
        };
        let held_move_chip = Control::Play(Command {
            direction: Some(Direction::Right),
            buster_held: true,
            use_chip: true,
        });
        assert_eq!(world.predict(&held_move_chip), held_move_chip.predict());
        assert_eq!(
            world.predict(&held_move_chip),
            Control::Play(Command {
                direction: None,
                buster_held: true,
                use_chip: false,
            })
        );
        for edge in [
            Control::Pick(0),
            Control::Undo,
            Control::Add,
            Control::Confirm,
            Control::Custom,
            Control::Play(Command {
                direction: Some(Direction::Up),
                buster_held: false,
                use_chip: true,
            }),
        ] {
            assert_eq!(world.predict(&edge), Control::Wait);
        }
        assert_eq!(canonical(Control::Pick(9)), Control::Pick(9));
        assert_eq!(canonical(Control::Pick(10)), Control::Wait);
        assert_eq!(canonical(Control::Pick(255)), Control::Wait);
    }

    #[test]
    fn speculative_finish_rolls_back_and_does_not_end_match() {
        let rules = synthetic_rules("JP", 50, 0x00);
        // Host has 40 HP, guest has 40 HP; cannon (id 2, power 50) one-shots if un-dodged!
        let host_build = starter_build(&rules, 40, 1);
        let guest_build = starter_build(&rules, 40, 1);
        let setup = Setup {
            builds: [host_build, guest_build],
            seeds: [101, 102],
        };
        let mut host = Match::new(&rules, setup.clone(), false, false).unwrap();
        let mut guest = Match::new(&rules, setup.clone(), true, false).unwrap();

        let exchange = |a: &mut Match, b: &mut Match, now: u64| {
            let mut pa = Vec::new();
            let mut pb = Vec::new();
            a.write(&mut pa, now);
            b.write(&mut pb, now);
            a.read(&pb, now).unwrap();
            b.read(&pa, now).unwrap();
        };

        // Tick 0..=2: both pick slot 0 (Cannon) and confirm synchronously -> Battle begins.
        for (t, (hc, gc)) in [
            (Control::Pick(0), Control::Pick(0)),
            (Control::Confirm, Control::Confirm),
            (Control::Wait, Control::Wait),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(host.tick(hc).unwrap());
            assert!(guest.tick(gc).unwrap());
            exchange(&mut host, &mut guest, t as u64 * 62);
        }
        assert_eq!(host.display.phase(), Phase::Battle);

        // The delayed guest input moves out of range on tick 3. Until
        // it arrives the host predicts a lethal hit on the starting row.
        let mut delayed_guest_packets: Vec<Vec<u8>> = Vec::new();
        let mut saw_speculative_finish = false;

        for t in 3u32..8 {
            let hc = if t == 3 {
                Control::Play(Command {
                    use_chip: true,
                    ..Command::default()
                })
            } else {
                Control::Wait
            };
            let gc = if t == 3 {
                Control::Play(Command {
                    direction: Some(Direction::Up),
                    ..Command::default()
                })
            } else {
                Control::Wait
            };
            assert!(host.tick(hc).unwrap());
            assert!(guest.tick(gc).unwrap());
            // Host sends to guest immediately; guest's packets are held back!
            let mut ph = Vec::new();
            host.write(&mut ph, u64::from(t) * 62);
            guest.read(&ph, u64::from(t) * 62).unwrap();

            let mut pg = Vec::new();
            guest.write(&mut pg, u64::from(t) * 62);
            delayed_guest_packets.push(pg);

            if matches!(host.display.phase(), Phase::Finished(Outcome::Left)) {
                saw_speculative_finish = true;
                // Speculative finish MUST NOT end the match or set a settled outcome!
                assert!(!host.done());
                assert_eq!(host.settled_outcome(), None);
                assert_eq!(host.result, None);
            }
        }
        assert!(
            saw_speculative_finish,
            "host must have speculated a lethal hit before guest dodge arrived"
        );

        // Deliver delayed guest packets -> host rolls back from speculative finish to Battle!
        for pkt in delayed_guest_packets {
            host.read(&pkt, 700).unwrap();
        }
        if !host.tick(Control::Wait).unwrap() {
            assert!(host.tick(Control::Wait).unwrap());
        }
        assert!(host.sim.last_misprediction_depth() > 0);
        assert_eq!(host.display.phase(), Phase::Battle);
        assert_eq!(host.display.duel().hp(), [40, 40]);
        assert!(!host.done());
        assert_eq!(host.result, None);

        // Now guest moves back Down and fires its Cannon to win legitimately!
        let mut host_rec = std::mem::take(&mut host.confirmed);
        let mut guest_rec = std::mem::take(&mut guest.confirmed);
        for step in 12u32..80 {
            let gc = match guest.sim.local_frontier() {
                12 => Control::Play(Command {
                    direction: Some(Direction::Down),
                    ..Command::default()
                }),
                15 => Control::Play(Command {
                    use_chip: true,
                    ..Command::default()
                }),
                _ => Control::Wait,
            };
            if !host.done() {
                host.tick(Control::Wait).unwrap();
            }
            if !guest.done() {
                guest.tick(gc).unwrap();
            }
            exchange(&mut host, &mut guest, u64::from(step) * 62);
            host_rec.extend(std::mem::take(&mut host.confirmed));
            guest_rec.extend(std::mem::take(&mut guest.confirmed));
            if host.done() && guest.done() {
                break;
            }
        }

        assert!(host.done() && guest.done());
        assert_eq!(host.settled_outcome(), Some(Outcome::Right));
        assert_eq!(guest.settled_outcome(), Some(Outcome::Right));
        assert_eq!(host_rec, guest_rec);

        let mut replay = rules.start(setup.builds, setup.seeds).unwrap();
        for pair in host_rec {
            replay.step(pair);
        }
        assert_eq!(replay.phase(), Phase::Finished(Outcome::Right));
        assert_eq!(host.display, replay);
        assert_eq!(guest.display, replay);
    }

    #[test]
    #[ignore = "needs SAITO_PON_SP"]
    fn real_pon_sp_two_peer_rollback_and_replay() {
        real_rollback("SAITO_PON_SP");
    }

    #[test]
    #[ignore = "needs SAITO_LON_SP"]
    fn real_lon_sp_two_peer_rollback_and_replay() {
        real_rollback("SAITO_LON_SP");
    }

    fn real_rollback(var: &str) {
        let path = std::env::var_os(var).unwrap();
        let data = std::fs::read(path).unwrap();
        let sp = ScratchPad::open(&data).unwrap();
        let bank = AnimationBank::read(&sp).unwrap();
        let rules = Arc::new(Rules::read(&sp, &bank).unwrap());
        let lon = rules.game() == doja_compat::Game::Lon;
        let mut folder = rules.catalog().starter().unwrap();
        if lon {
            let regular = folder.slots().iter().position(|c| c.id == 12);
            folder = Folder::new(
                rules.catalog(),
                *folder.slots(),
                regular,
                Limits {
                    memory: 99,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let build = Build {
            navicust: Default::default(),
            folder,
            hp: 40,
            attack_level: 1,
        };
        let setup = Setup {
            builds: [build.clone(), build],
            seeds: [721, 722],
        };
        let mut peers = [
            Match::new(&rules, setup.clone(), false, false).unwrap(),
            Match::new(&rules, setup.clone(), true, false).unwrap(),
        ];
        let mut cfg = NetworkConfig::lossy(1, 3, 80, 200, 60);
        cfg.outage = None;
        let mut lines = [Network::new(cfg, 7), Network::new(cfg, 8)];
        let mut rec = [Vec::new(), Vec::new()];
        for step in 0u64..1000 {
            for i in 0..2 {
                for buf in lines[1 - i].receive(step) {
                    peers[i].read(&buf, step * 62).unwrap();
                }
                if !peers[i].done() {
                    let f = peers[i].sim.local_frontier();
                    let ctrl = match (f, i) {
                        (0, 0) if lon => Control::Trance,
                        (1, 0) if lon => Control::Pick(0),
                        (2, 0) if lon => Control::Confirm,
                        (0, 0) => Control::Pick(0),
                        (1, 0) | (2, 1) => Control::Confirm,
                        (t, 0) if t >= 6 && t % 4 == 0 => Control::Play(Command {
                            use_chip: t == 6,
                            buster_held: t != 6,
                            ..Command::default()
                        }),
                        _ => Control::Wait,
                    };
                    peers[i].tick(ctrl).unwrap();
                    rec[i].extend(std::mem::take(&mut peers[i].confirmed));
                }
                let mut pkt = Vec::new();
                peers[i].write(&mut pkt, step * 62);
                lines[i].send(step, pkt);
            }
            if peers.iter().all(Match::done) {
                break;
            }
        }
        assert!(peers.iter().all(Match::done));
        assert_eq!(rec[0], rec[1]);
        let mut replay = rules.start(setup.builds, setup.seeds).unwrap();
        for pair in &rec[0] {
            replay.step(*pair);
        }
        if lon {
            assert_eq!(replay.duel().forms()[0].element, 1);
        }
        assert_eq!(peers[0].display, replay);
        assert_eq!(peers[1].display, replay);
    }
}
