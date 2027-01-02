//! GP uses the same RTC rooms, rennet input stream and getgud rollback as Play.
//! Only the two 12-slot decks travel, never save data. The host is always P1,
//! even on P2's screen: simultaneous Slot-Ins resolve in cartridge order.

pub(crate) mod spectate;

use exegp_compat::{Catalog, Deck};
use saito_gp_battle::{Side, Socket, Stop};
use saito_gp_render::{GpSession, Lang};
use saito_netplay::{
    getgud::{Confirmed, Session, SessionParams, World},
    link::{Delivery, InputLink},
    protocol::HORIZON,
};
use saito_rtc::Link;
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use web_time::{Duration, Instant};

// Bump for any change to simulation, input semantics, or the wire layout.
const MAGIC: &[u8; 4] = b"GP\0\x06";
const SETUP: u8 = 0;
const PLAY: u8 = 1;
const LEAVE: u8 = 2;
const MAX_LEAD: usize = 30; // half a second of speculation at 60 Hz
const CONFIRM: u32 = 4;
const AUTO: u32 = 8;
const SLOT: u32 = 3;
#[derive(Debug, PartialEq, Eq)]
pub enum NetError {
    Rtc(saito_rtc::Error),
    Signal(saito_signaling::Error),
    WatchClosed(bool),
    Incompatible,
    Invalid,
    Timeout,
    Desync,
    BadDeck,
    InvalidCode,
    Left,
    Unavailable,
}

impl From<saito_rtc::Error> for NetError {
    fn from(error: saito_rtc::Error) -> Self {
        Self::Rtc(error)
    }
}

/// All actions are edges. Repeating the last known input would register a
/// second press, advance another page, or immediately undo a toggle.
struct GpWorld {
    broadcast: Option<Vec<u8>>,
    game: GpSession,
    guest: bool,
}

impl World for GpWorld {
    type Input = u32;
    type State = GpSession;
    type Error = Infallible;

    fn predict(&self, _: &u32) -> u32 {
        0
    }

    fn save(&mut self) -> Result<GpSession, Infallible> {
        Ok(self.game.clone())
    }

    fn load(&mut self, state: &GpSession) -> Result<(), Infallible> {
        self.game.clone_from(state);
        Ok(())
    }

    fn step(&mut self, local: &u32, remote: &[u32]) -> Result<(), Infallible> {
        let mut pair = [*local, remote[0]];
        if self.guest {
            pair.swap(0, 1);
        }
        step_game(&mut self.game, pair);
        Ok(())
    }

    fn settled(&mut self, row: &Confirmed<'_, Self>) {
        // Only P1 broadcasts. No predictions, even during rollback.
        if let Some(bytes) = &mut self.broadcast {
            bytes.push((row.local | (row.remotes[0] << 4)) as u8);
        }
    }
}

fn step_game(g: &mut GpSession, pair: [u32; 2]) {
    g.take_cues();
    if g.outro_done() {
        return;
    }
    if g.route_open() {
        // Do not let one player's A/B dismiss the other player's question.
        for (side, input) in [Side::Left, Side::Right].into_iter().zip(pair) {
            if g.route_ready(side) {
                continue;
            }
            if input & SLOT == SLOT {
                g.request_path(side);
            } else if input & (AUTO | CONFIRM) != 0 {
                g.answer_route(side, input & AUTO == 0);
            }
        }
        g.tick();
        return;
    }
    let shared = pair[0] | pair[1];
    if shared & AUTO != 0 {
        g.set_auto_confirm(!g.auto_confirm());
    }
    if shared & CONFIRM != 0 {
        g.confirm();
    }
    for (side, input) in [Side::Left, Side::Right].into_iter().zip(pair) {
        match input & SLOT {
            1 => {
                g.press(side, Socket::R);
            }
            2 => {
                g.press(side, Socket::L);
            }
            _ => {}
        }
    }
    g.tick();
}

type Hash = [u8; 32];

// The same budget is imposed on both players, regardless of save upgrades.
fn standard(catalog: &Catalog, slots: &[u8]) -> Result<Deck, NetError> {
    if slots.len() != 12 {
        return Err(NetError::Invalid);
    }
    let mut deck = Deck::default();
    for (i, &chip) in slots.iter().enumerate() {
        deck = deck
            .replacing(catalog, i, chip)
            .map_err(|_| NetError::BadDeck)?;
    }
    Ok(deck)
}

fn commit(guest: bool, reveal: &[u8]) -> Hash {
    Sha256::new()
        .chain_update(MAGIC)
        .chain_update([u8::from(guest)])
        .chain_update(reveal)
        .finalize()
        .into()
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub decks: [Deck; 2],
    pub seed: u16,
}

struct Handshake {
    guest: bool,
    deck: Deck,
    reveal: [u8; 28],
    mine: Hash,
    theirs: Option<Hash>,
    setup: Option<Setup>,
}

impl Handshake {
    fn new(deck: Deck, guest: bool) -> Result<Self, NetError> {
        let mut reveal = [0; 28];
        reveal[..12].copy_from_slice(deck.slots());
        getrandom::fill(&mut reveal[12..]).map_err(|_| NetError::Unavailable)?;
        Ok(Self {
            guest,
            deck,
            reveal,
            mine: commit(guest, &reveal),
            theirs: None,
            setup: None,
        })
    }

    fn write(&self, packet: &mut Vec<u8>) {
        packet.extend(self.mine);
        if self.theirs.is_some() {
            packet.extend(self.reveal);
        }
    }

    fn read(&mut self, catalog: &Catalog, bytes: &[u8]) -> Result<(), NetError> {
        if !matches!(bytes.len(), 32 | 60) {
            return Err(NetError::Invalid);
        }
        let remote: Hash = bytes[..32].try_into().unwrap();
        if self.theirs.is_some_and(|old| remote != old) {
            return Err(NetError::Invalid);
        }
        self.theirs = Some(remote);
        let reveal = &bytes[32..];
        if reveal.is_empty() || self.setup.is_some() {
            return Ok(());
        }
        if commit(!self.guest, reveal) != remote {
            return Err(NetError::Invalid);
        }
        let mut decks = [self.deck, standard(catalog, &reveal[..12])?];
        // The seed must stay unknown until both players have committed.
        let mut reveals = [self.reveal.as_slice(), reveal];
        if self.guest {
            decks.reverse();
            reveals.reverse();
        }
        let digest = Sha256::new()
            .chain_update(reveals[0])
            .chain_update(reveals[1])
            .finalize();
        let seed = u16::from_le_bytes([digest[0], digest[1]]).max(1);
        self.setup = Some(Setup { decks, seed });
        Ok(())
    }
}

// Only settled gameplay contributes. Localized text, background and audio
// state do not belong to the result.
fn verdict(game: &GpSession) -> Result<Hash, NetError> {
    let winner = match game.finished() {
        Some(Stop::KnockedOut(loser)) => 1 - loser as u8,
        Some(Stop::Decided(d)) => 2 + d.winner as u8,
        _ => return Err(NetError::Unavailable),
    };
    let state = game.battle().state();
    let mut hash = Sha256::new();
    hash.update([winner, state.stage]);
    hash.update(game.seed().to_le_bytes());
    hash.update(game.step_index().to_le_bytes());
    hash.update(state.turn.to_le_bytes());
    hash.update(state.word.unwrap_or_default().to_le_bytes());
    for deck in game.decks() {
        hash.update(deck.slots());
    }
    for hp in state
        .health
        .navis
        .into_iter()
        .chain(state.health.programs.into_iter().flatten())
    {
        hash.update(hp.to_le_bytes());
    }
    for row in state.destroyed {
        hash.update(row.map(u8::from));
    }
    for press in game.recorded_inputs() {
        hash.update(press.step.to_le_bytes());
        hash.update([press.side as u8, press.socket.map_or(0, |s| s as u8)]);
    }
    Ok(hash.finalize().into())
}

struct Match {
    sim: Session<GpWorld>,
    stream: InputLink<u32>,
    drift: i32,
    stalled: bool,
    pending: u32,
    received: bool,
    result: Option<Hash>,
    peer_result: Option<Hash>,
    peer_ack: bool,
    rematch: bool,
    peer_rematch: bool,
}

impl Match {
    fn new(mut game: GpSession, guest: bool) -> Self {
        // Simulate one canonical text timeline. Local rendering only changes
        // the copy sent to the view, never the simulation or its snapshots.
        game.set_lang(Lang::Native);
        Self {
            sim: Session::new(SessionParams {
                initial_state: game.clone(),
                initial_remotes: vec![0],
                present_delay: 0,
                world: GpWorld {
                    game,
                    guest,
                    broadcast: None,
                },
            }),
            stream: InputLink::new(HORIZON),
            drift: 0,
            stalled: false,
            pending: 0,
            received: false,
            result: None,
            peer_result: None,
            peer_ack: false,
            rematch: false,
            peer_rematch: false,
        }
    }

    fn write(&mut self, packet: &mut Vec<u8>, now: u64) {
        // Keep sending the input tail even after reaching the result. The
        // other peer may still be missing the last decisive press.
        if let Some(digest) = self.result {
            packet.push(if self.rematch {
                3
            } else if self.peer_result.is_some() {
                2
            } else {
                1
            });
            packet.extend(digest);
        } else {
            packet.push(0);
        }
        packet.extend(self.stream.datagram(now));
    }

    fn read(&mut self, bytes: &[u8], now: u64) -> Result<(), NetError> {
        let (&flag, mut payload) = bytes.split_first().ok_or(NetError::Invalid)?;
        if flag > 3 {
            return Err(NetError::Invalid);
        }
        if flag != 0 {
            let (digest, rest) = payload.split_first_chunk::<32>().ok_or(NetError::Invalid)?;
            if self.peer_result.is_some_and(|d| d != *digest) {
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
            if input > 15
                || self.sim.remote_queue_length(0) >= HORIZON as usize
            {
                return Err(NetError::Invalid);
            }
            self.sim.add_remote_input(0, input, tick_advantage);
        }
        self.check_result()
    }

    fn check_result(&self) -> Result<(), NetError> {
        if let (Some(a), Some(b)) = (self.result, self.peer_result)
            && a != b
        {
            return Err(NetError::Desync);
        }
        Ok(())
    }

    fn done(&self) -> bool {
        self.result.is_some() && self.peer_ack
    }

    fn tick(&mut self, display: &mut GpSession) -> Result<bool, NetError> {
        if self.done()
            || (self.sim.local_queue_length() >= MAX_LEAD && self.sim.matchable() == 0)
            || self.stream.unacked() >= HORIZON / 2
        {
            return Ok(false);
        }
        // Follow the same clock correction as saito_netplay::Peer. A faster
        // client yields a tick occasionally but never twice in succession.
        if self.sim.speculation_balance() >= 0 {
            self.drift = self.drift.saturating_add(self.sim.skew()).max(0);
        }
        if !self.stalled && self.drift >= saito_netplay::peer::SKEW_PER_STALL {
            self.drift -= saito_netplay::peer::SKEW_PER_STALL;
            self.stalled = true;
            return Ok(false);
        }
        self.stalled = false;
        let input = std::mem::take(&mut self.pending);
        self.stream.push(&input, self.sim.local_tick_advantage());
        let frame = self.sim.advance(input).unwrap().frame;
        display.present_from(frame.state);
        let settled = self.sim.settled_state();
        if self.result.is_none() && settled.outro_done() {
            self.result = Some(verdict(settled)?);
        }
        self.check_result()?;
        Ok(true)
    }
}

pub struct Room {
    pub broadcast: Option<spectate::Broadcast>,
    link: Link,
    catalog: Catalog,
    handshake: Handshake,
    game: Option<Match>,
    round: u32,
    opened: Option<Instant>,
    last_setup: Option<Instant>,
    last_game: Option<Instant>,
    millis: u64,
    progress: Option<(Instant, u32)>,
}

impl Room {
    pub fn new(link: Link, catalog: Catalog, deck: Deck, guest: bool) -> Result<Self, NetError> {
        let deck = standard(&catalog, deck.slots())?;
        Ok(Self {
            broadcast: None,
            link,
            catalog,
            handshake: Handshake::new(deck, guest)?,
            game: None,
            round: 0,
            opened: None,
            last_setup: None,
            last_game: None,
            millis: 0,
            progress: None,
        })
    }

    pub fn guest(&self) -> bool {
        self.handshake.guest
    }
    pub fn code(&self) -> Option<&str> {
        self.link.code()
    }
    pub fn connected(&self) -> bool {
        self.link.is_open()
    }

    pub fn start(&mut self, game: GpSession) {
        let mut m = Match::new(game, self.guest());
        if let Some(host) = &mut self.broadcast
            && host.start(&self.catalog, m.sim.settled_state())
        {
            m.sim.world_mut().broadcast = Some(Vec::with_capacity(12));
        }
        self.game = Some(m);
    }

    pub fn press(&mut self, socket: Socket) -> bool {
        let Some(game) = self.game.as_mut() else {
            return false;
        };
        if game.pending & SLOT != 0 {
            return false;
        }
        game.pending |= if socket == Socket::R { 1 } else { 2 };
        true
    }

    pub fn request_path(&mut self) -> bool {
        let Some(game) = self.game.as_mut() else { return false };
        game.pending |= SLOT;
        true
    }

    pub fn confirm(&mut self) {
        if let Some(game) = &mut self.game {
            game.pending |= CONFIRM;
        }
    }

    pub fn toggle_auto(&mut self) {
        if let Some(game) = &mut self.game {
            game.pending |= AUTO;
        }
    }

    pub fn rematch(&mut self) {
        if let Some(game) = &mut self.game
            && game.done()
        {
            game.rematch = true;
        }
    }

    pub fn rematch_status(&self) -> (bool, bool) {
        self.game
            .as_ref()
            .map_or((false, false), |g| (g.rematch, g.peer_rematch))
    }

    pub fn done(&self) -> bool {
        self.game.as_ref().is_some_and(Match::done)
    }

    pub fn tick(&mut self, display: &mut GpSession, now: Instant) -> Result<bool, NetError> {
        let Some(game) = &mut self.game else {
            return Ok(false);
        };
        if game.done() {
            // Use only the settled state for the banner and the replay.
            display.clone_from(game.sim.settled_state());
            display.take_cues();
            return Ok(false);
        }
        let advanced = game.tick(display)?;
        if let Some(host) = &mut self.broadcast {
            let done = game.done();
            let card = spectate::Broadcast::card(game.sim.settled_state());
            if let Some(pending) = &mut game.sim.world_mut().broadcast {
                host.flush(pending, done, card);
            }
        }
        if advanced {
            self.send_game(now)?;
        }
        Ok(advanced)
    }

    fn send_game(&mut self, now: Instant) -> Result<(), NetError> {
        let mut buf = self.header(PLAY);
        if let Some(game) = &mut self.game {
            game.write(&mut buf, self.millis);
            self.link.send(&buf)?;
            self.last_game = Some(now);
        }
        Ok(())
    }

    pub fn info(&self) -> String {
        let seat = if self.guest() { "P2" } else { "P1" };
        let Some(g) = &self.game else {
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

    fn header(&self, kind: u8) -> Vec<u8> {
        let mut buf = Vec::with_capacity(128);
        buf.extend(MAGIC);
        buf.extend(self.catalog.region().code().as_bytes());
        buf.extend(self.round.to_le_bytes());
        buf.push(kind);
        buf
    }

    fn next_round(&mut self) -> Result<(), NetError> {
        self.round = self.round.checked_add(1).ok_or(NetError::Invalid)?;
        self.handshake = Handshake::new(self.handshake.deck, self.guest())?;
        self.game = None;
        self.progress = None;
        self.last_setup = None;
        self.last_game = None;
        Ok(())
    }

    fn receive(&mut self, data: &[u8], millis: u64) -> Result<(), NetError> {
        let (header, payload) = data
            .split_first_chunk::<13>()
            .ok_or(NetError::Incompatible)?;
        if &header[..4] != MAGIC || &header[4..8] != self.catalog.region().code().as_bytes() {
            return Err(NetError::Incompatible);
        }
        // Leaving ends the room even if only one peer has advanced to a rematch.
        if header[12] == LEAVE {
            return Err(NetError::Left);
        }
        let round = u32::from_le_bytes(header[8..12].try_into().unwrap());
        if round < self.round {
            return Ok(());
        }
        if round > self.round {
            // The peer saw our rematch request but its own request got lost.
            if round != self.round.saturating_add(1) || !self.rematch_status().0 {
                return Err(NetError::Invalid);
            }
            self.next_round()?;
        }
        match header[12] {
            SETUP => self.handshake.read(&self.catalog, payload)?,
            PLAY => {
                if let Some(game) = &mut self.game {
                    game.read(payload, millis)?;
                }
            }
            _ => return Err(NetError::Invalid),
        }
        Ok(())
    }

    pub fn poll(&mut self, now: Instant) -> Result<Option<Setup>, NetError> {
        if let Some(host) = &mut self.broadcast {
            host.poll(now);
        }
        self.link.poll()?;
        if self.opened.is_none() && !self.connected() {
            return Ok(None);
        }
        self.millis = now
            .saturating_duration_since(*self.opened.get_or_insert(now))
            .as_millis() as u64;
        while let Some(bytes) = self.link.recv()? {
            let packet = bytes.to_vec();
            self.receive(&packet, self.millis)?;
        }
        if let Some(game) = &mut self.game
            && game.done()
            && let Some(host) = &mut self.broadcast
        {
            let card = spectate::Broadcast::card(game.sim.settled_state());
            if let Some(bytes) = &mut game.sim.world_mut().broadcast {
                host.flush(bytes, true, card);
            }
        }
        if self.rematch_status() == (true, true) {
            self.next_round()?;
        }

        // A protocol mismatch or a silent peer must not leave a live but
        // permanently stalled match. An unoccupied invitation can wait.
        let tick = self.game.as_ref().map_or(0, |g| g.sim.settled_tick());
        let (since, previous) = *self.progress.get_or_insert((now, tick));
        if previous != tick || self.done() {
            self.progress = Some((now, tick));
        } else if now.saturating_duration_since(since) > Duration::from_secs(45) {
            return Err(NetError::Timeout);
        }
        // Keep revealing until an input packet proves the peer has also
        // received our reveal, even if the first few packets were lost.
        if self.game.as_ref().is_none_or(|g| !g.received)
            && self
                .last_setup
                .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(80))
        {
            let mut buf = self.header(SETUP);
            self.handshake.write(&mut buf);
            self.link.send(&buf)?;
            self.last_setup = Some(now);
        }
        // Active ticks are sent immediately. While stalled or on the result
        // screen keep the ack window and the rematch vote moving.
        if self.game.is_some()
            && self
                .last_game
                .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(40))
        {
            self.send_game(now)?;
        }
        Ok(if self.game.is_none() {
            self.handshake.setup
        } else {
            None
        })
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = self.link.send(&self.header(LEAVE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_netplay::network::{Network, NetworkConfig};

    pub(super) fn catalog() -> Catalog {
        let path = std::env::var_os("SAITO_EXEGP_ROM").unwrap();
        Catalog::read(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn online_battle_plays_music_with_effects_muted() {
        use crate::gp_runtime::{GpBattleAudio, GpRuntime, starter_deck};
        let rt = GpRuntime::load(std::env::var_os("SAITO_EXEGP_ROM").unwrap().into()).unwrap();
        let (bank, count) = rt.sound_bank.expect("battle sound bank");
        let deck = starter_deck(&rt.catalog);
        let initial = GpSession::new(rt.catalog, [deck; 2], 42, 0, 0, true, Lang::Native).unwrap();
        for delay in [0, 5] {
            let mut display = initial.clone();
            let mut peer = Match::new(initial.clone(), false);
            let mut audio = GpBattleAudio::new(bank.clone(), count, (1.0, 0.0));
            let mut samples = Vec::new();
            let mut starts = 0;
            for tick in 0..60 {
                // A delayed first packet makes the display skip the first simulated frame.
                if tick >= delay {
                    peer.sim.add_remote_input(0, 0, 0);
                }
                if !peer.tick(&mut display).unwrap() {
                    continue;
                }
                let cues = display.take_cues();
                starts += cues
                    .iter()
                    .filter(|c| matches!(c, saito_gp_render::AudioCue::Bgm(_)))
                    .count();
                audio.push_cues(&cues);
                audio.tick(&mut samples);
            }
            assert_eq!(starts, 1, "delay={delay}");
            assert!(
                samples.iter().flatten().any(|s| s.abs() > 0.01),
                "delay={delay}"
            );
        }
    }

    #[test]
    fn commitments_bind_the_seat_and_all_slots() {
        let mut a = Handshake::new(Deck::default(), false).unwrap();
        let mut first = vec![];
        a.write(&mut first);
        assert_eq!(first.len(), 32);
        assert_ne!(commit(true, &a.reveal), a.mine);
        a.reveal[11] ^= 1;
        assert_ne!(commit(false, &a.reveal), a.mine);
    }

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn both_seats_agree_despite_lost_or_reordered_setup() {
        let cat = catalog();
        let decks = [crate::gp_runtime::starter_deck(&cat), Deck::default()];
        let mut a = Handshake::new(decks[0], false).unwrap();
        let mut b = Handshake::new(decks[1], true).unwrap();
        let packet = |h: &Handshake| {
            let mut p = vec![];
            h.write(&mut p);
            p
        };
        let first = packet(&a);
        b.read(&cat, &first).unwrap();
        a.read(&cat, &packet(&b)).unwrap();
        let mut tampered = packet(&a);
        tampered[33] ^= 1;
        assert_eq!(b.read(&cat, &tampered), Err(NetError::Invalid));
        b.read(&cat, &packet(&a)).unwrap();
        b.read(&cat, &first).unwrap();
        assert_eq!(a.setup, b.setup);
        assert_eq!(a.setup.unwrap().decks, decks);
        let digest = Sha256::digest([a.reveal, b.reveal].as_flattened());
        assert_eq!(
            a.setup.unwrap().seed,
            u16::from_le_bytes([digest[0], digest[1]]).max(1)
        );
        assert_eq!(standard(&cat, &[255; 12]), Err(NetError::BadDeck));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn leave_ends_room_even_during_rematch_handoff() {
        let link = Link::host(0, Default::default()).unwrap();
        let mut room = Room::new(link, catalog(), Deck::default(), false).unwrap();
        let stale = room.header(PLAY);
        let leave = room.header(LEAVE);
        room.next_round().unwrap();
        assert_eq!(room.receive(&stale, 0), Ok(()));
        assert_eq!(room.receive(&leave, 0), Err(NetError::Left));
    }

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn two_peers_match_lockstep_and_replay_under_bursts_and_outage() {
        let cat = catalog();
        let left = crate::gp_runtime::starter_deck(&cat);
        let right = left.replacing(&cat, 1, 2).unwrap();
        let decks = [left, right];
        let mut initial = GpSession::new(cat.clone(), decks, 0xe2ea, 0, 0, true, Lang::Native).unwrap();
        initial.enable_route_input(true);
        let mut peers = [
            Match::new(initial.clone(), false),
            Match::new(initial.clone(), true),
        ];
        peers[0].sim.world_mut().broadcast = Some(Vec::new());
        let mut spectator = initial.clone();
        let mut screens = [initial.clone(), initial.clone()];
        let mut reference = GpWorld {
            game: initial,
            broadcast: None,
            guest: false,
        };
        // Keep confirming routes on both seats, including lost and late inputs.
        // Exercise simultaneous slot requests after the opening and redraw on later turns.
        let input = |tick: u32, seat: usize| match (tick, seat) {
            (t, _) if t >= 500 && t % 211 == 0 => 1,
            (t, _) if t >= 750 && t % 251 == 0 => 2,
            (t, _) if t % 29 == 0 => SLOT,
            (t, _) if t % 7 == 0 => CONFIRM,
            _ => 0,
        };
        let mut config = NetworkConfig::lossy(4, 6, 100, 400, 100);
        config.outage = Some((210, 305));
        let mut lines = [Network::new(config, 11), Network::new(config, 12)];
        let mut rollbacks = [0; 2];
        let mut stalls = [0; 2];
        let mut history = vec![];
        for now in 0..100_000 {
            for i in 0..2 {
                let peer = &mut peers[i];
                for buf in lines[1 - i].receive(now) {
                    peer.read(&buf, now).unwrap();
                }
                if peer.done() {
                    continue;
                }
                peer.pending = input(peer.sim.local_frontier(), i);
                if peer.tick(&mut screens[i]).unwrap() {
                    rollbacks[i] += usize::from(peer.sim.last_misprediction_depth() > 0);
                } else {
                    stalls[i] += 1;
                }
                let tick = peer.sim.settled_tick() as usize;
                while history.len() <= tick {
                    let t = history.len() as u32;
                    history.push((
                        reference.game.battle().state(),
                        reference.game.step_index(),
                        reference.game.auto_confirm(),
                    ));
                    reference.step(&input(t, 0), &[input(t, 1)]).unwrap();
                }
                let g = peer.sim.settled_state();
                assert_eq!(
                    (g.battle().state(), g.step_index(), g.auto_confirm()),
                    history[tick],
                    "seat {i} tick {tick}"
                );
            }
            for i in 0..2 {
                let mut packet = vec![];
                peers[i].write(&mut packet, now);
                lines[i].send(now, packet);
            }
            if peers.iter().all(Match::done) {
                break;
            }
        }
        assert!(peers.iter().all(Match::done));
        assert!(rollbacks.iter().all(|&n| n > 0));
        assert!(stalls.iter().all(|&n| n > 0));
        let a = peers[0].sim.settled_state();
        let b = peers[1].sim.settled_state();
        let frames = peers[0].sim.world().broadcast.as_ref().unwrap();
        assert_eq!(frames.len(), peers[0].sim.settled_tick() as usize);
        for (t, &packed) in frames.iter().enumerate() {
            let pair = [u32::from(packed & 15), u32::from(packed >> 4)];
            assert_eq!(pair, [input(t as u32, 0), input(t as u32, 1)]);
            step_game(&mut spectator, pair);
        }
        assert_eq!(spectator.battle().state(), a.battle().state());
        assert_eq!(spectator.recorded_inputs(), a.recorded_inputs());
        assert_eq!(a.recorded_inputs(), b.recorded_inputs());
        assert_eq!(a.recorded_inputs(), reference.game.recorded_inputs());
        for side in [Side::Left, Side::Right] {
            assert!(a.recorded_inputs().iter().any(|i| i.side == side));
        }
        let replay =
            saito_gp_render::summarize_replay(&cat, decks, a.seed(), 0, true, a.recorded_inputs())
                .unwrap();
        assert_eq!(replay.stop, a.finished());
        assert_eq!(a.finished(), b.finished());
        eprintln!(
            "ticks={} rollbacks={rollbacks:?} stalls={stalls:?} inputs={:?}",
            history.len(),
            a.recorded_inputs()
        );
    }
}
