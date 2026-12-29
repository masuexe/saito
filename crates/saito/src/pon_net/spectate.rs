//! Live spectating for PoN online rooms over Saito's signaling spectator relay.
//!
//! The host publishes a PoN-specific set header (rules fingerprint, both seeds,
//! and both validated builds — never names, ScratchPads, or saves) followed by
//! two bytes per confirmed tick (`[host_control, guest_control]`, fixed slots 0
//! and 1). Watchers validate every chunk, reject gaps or invalid controls, and
//! catch up smoothly in bounded batches when joining mid-match.

use super::{MAGIC, NetError, Setup};
use doja_compat::pon::{
    session::{Build, Control, Phase, Rules, Session as PonSession},
    wire,
};
use saito_signaling::spectate::{
    HostEvent, RoomMeta, RoomStage, RoomSummary, SpectateHost, SpectateWatcher, Visibility,
    WatcherEvent, base64_decode,
};
use std::collections::VecDeque;
use web_time::{Duration, Instant};

/// Game identifier registered with Saito's spectator directory and rooms.
pub(crate) const GAME: &str = "exepon";

/// Binary header size: 4-byte magic + 1-byte wire version + 32-byte rules
/// fingerprint + two 8-byte seeds + two 64-byte builds.
const HEADER_LEN: usize = 4 + 1 + 32 + 8 + 8 + wire::BUILD_LEN * 2;
/// Base64 length of [`HEADER_LEN`] bytes (`ceil(181 / 3) * 4 = 244`).
const MAX_HEADER_B64: usize = HEADER_LEN.div_ceil(3) * 4;

/// Two canonical control bytes per confirmed tick (`[slot0_host, slot1_guest]`).
const BYTES_PER_TICK: usize = 2;
/// Confirmed ticks batched per relay upload (~124 ms at 62 ms/tick).
const BATCH_TICKS: usize = 2;
/// Maximum ticks accepted in a single spectator chunk (~2 minutes at 62 ms/tick).
const MAX_CHUNK_TICKS: u32 = 2048;
/// Base64 length of [`MAX_CHUNK_TICKS`] ticks (`ceil(4096 / 3) * 4 = 5464`).
const MAX_CHUNK_B64: usize = ((MAX_CHUNK_TICKS as usize) * BYTES_PER_TICK).div_ceil(3) * 4;
/// Maximum buffered ticks retained on a watcher (~62 minutes at 62 ms/tick).
const MAX_BUFFERED_TICKS: usize = 60_000;

/// When more than this many ticks (~1.5 s) are buffered ahead of playback,
/// [`Watch::tick`] advances in catch-up batches of [`CATCHUP_STEPS`] ticks.
const CATCHUP_THRESHOLD: usize = 24;
const CATCHUP_STEPS: usize = 8;

pub(super) fn encode_header(rules: &Rules, setup: &Setup) -> Vec<u8> {
    let mut buf = Vec::with_capacity(HEADER_LEN);
    buf.extend_from_slice(MAGIC);
    buf.push(wire::VERSION);
    buf.extend_from_slice(&rules.fingerprint());
    for seed in setup.seeds {
        buf.extend_from_slice(&seed.to_le_bytes());
    }
    for build in &setup.builds {
        buf.extend_from_slice(&build.encode());
    }
    debug_assert_eq!(buf.len(), HEADER_LEN);
    buf
}

pub(super) fn decode_header(rules: &Rules, bytes: &[u8]) -> Result<Setup, NetError> {
    if bytes.len() != HEADER_LEN
        || &bytes[..4] != MAGIC
        || bytes[4] != wire::VERSION
        || bytes[5..37] != rules.fingerprint()
    {
        return Err(NetError::Incompatible);
    }
    let seeds = [
        u64::from_le_bytes(bytes[37..45].try_into().unwrap()),
        u64::from_le_bytes(bytes[45..53].try_into().unwrap()),
    ];
    let build0 =
        Build::decode(rules, &bytes[53..53 + wire::BUILD_LEN]).ok_or(NetError::BadBuild)?;
    let build1 = Build::decode(
        rules,
        &bytes[53 + wire::BUILD_LEN..53 + wire::BUILD_LEN * 2],
    )
    .ok_or(NetError::BadBuild)?;
    Ok(Setup {
        builds: [build0, build1],
        seeds,
    })
}

/// Host-side publisher attached to [`super::Room::broadcast`] to stream confirmed
/// ticks to live spectators.
pub(crate) struct Broadcast {
    socket: SpectateHost,
    meta: RoomMeta,
    set: u32,
    sent: u32,
    /// Current live spectator count reported by the relay.
    pub(crate) count: u32,
}

impl Broadcast {
    /// Connect to the signaling server's host spectate endpoint for `code`.
    pub(crate) fn new(
        server: &str,
        code: &str,
        name: &str,
        visibility: Visibility,
        delay: u16,
    ) -> Self {
        let peer = format!("host-{:016x}", saito_rtc::random_u64());
        let mut host = Self {
            socket: SpectateHost::connect(server, code, &peer),
            meta: RoomMeta {
                game: GAME.into(),
                engine: saito_frontend::replay::ENGINE.into(),
                rules: doja_compat::Game::Pon.label().into(),
                names: [name.into(), String::new()],
                ..Default::default()
            },
            set: 0,
            sent: 0,
            count: 0,
        };
        host.configure(visibility, delay);
        host
    }

    /// Update spectator visibility and anti-ghosting delay.
    pub(crate) fn configure(&mut self, visibility: Visibility, delay: u16) {
        self.meta.visibility = visibility;
        self.meta.delay_secs = delay;
        self.socket.update_meta(if visibility == Visibility::Off {
            RoomMeta {
                visibility,
                ..Default::default()
            }
        } else {
            self.meta.clone()
        });
    }

    /// Gracefully close the spectator host socket.
    pub(crate) fn close(&mut self) {
        self.socket.close();
    }

    pub(super) fn start(&mut self, rules: &Rules, setup: &Setup) -> bool {
        if self.meta.visibility == Visibility::Off {
            return false;
        }
        self.meta.names[1] = "P2".into();
        self.meta.stage = RoomStage::Playing;
        self.socket.update_meta(self.meta.clone());
        self.set = self.set.wrapping_add(1).max(1);
        self.sent = 0;
        self.socket
            .start_set(self.set, &encode_header(rules, setup));
        true
    }

    pub(super) fn flush(&mut self, pairs: &mut Vec<[Control; 2]>, settled_end: bool, done: bool) {
        if self.meta.visibility == Visibility::Off || self.meta.stage != RoomStage::Playing {
            pairs.clear();
            return;
        }
        if pairs.len() >= BATCH_TICKS || ((settled_end || done) && !pairs.is_empty()) {
            let count = pairs.len() as u32;
            let mut bytes = Vec::with_capacity(pairs.len() * BYTES_PER_TICK);
            for &[p0, p1] in pairs.iter() {
                bytes.push(p0.encode() as u8);
                bytes.push(p1.encode() as u8);
            }
            self.socket.send_ticks(self.set, self.sent, count, &bytes);
            self.sent += count;
            pairs.clear();
        }
        if done {
            self.socket.end_set(self.set, "reopen");
            self.meta.stage = RoomStage::Lobby;
            self.socket.update_meta(self.meta.clone());
        }
    }

    pub(super) fn poll(&mut self, now: Instant) {
        while let Some(event) = self.socket.poll(now) {
            match event {
                HostEvent::Connected { spectators } | HostEvent::Spectators(spectators) => {
                    self.count = spectators;
                }
                HostEvent::Refused { reason, message } => {
                    log::warn!("PoN spectator relay refused: {reason:?} {message}");
                }
            }
        }
    }
}

#[derive(Default)]
struct Stream {
    set: u32,
    received: u32,
    frames: VecDeque<[Control; 2]>,
    finished: bool,
}

impl Stream {
    fn append(&mut self, from: u32, count: u32, data: &str) -> Result<(), NetError> {
        if count == 0
            || count > MAX_CHUNK_TICKS
            || data.len() > MAX_CHUNK_B64
            || from > self.received
        {
            return Err(NetError::Invalid);
        }
        let end = from.checked_add(count).ok_or(NetError::Invalid)?;
        let bytes = base64_decode(data).map_err(|_| NetError::Invalid)?;
        if bytes.len() != (count as usize) * BYTES_PER_TICK {
            return Err(NetError::Invalid);
        }
        let mut decoded = Vec::with_capacity(count as usize);
        for pair in bytes.chunks_exact(BYTES_PER_TICK) {
            let c0 = Control::decode(u32::from(pair[0])).ok_or(NetError::Invalid)?;
            let c1 = Control::decode(u32::from(pair[1])).ok_or(NetError::Invalid)?;
            decoded.push([c0, c1]);
        }
        if end <= self.received {
            return Ok(());
        }
        let skip = (self.received - from) as usize;
        let fresh = &decoded[skip..];
        if self.frames.len().saturating_add(fresh.len()) > MAX_BUFFERED_TICKS {
            return Err(NetError::Invalid);
        }
        self.frames.extend(fresh.iter().copied());
        self.received = end;
        Ok(())
    }

    // A close or rematch can arrive in the same batch as the delayed final
    // inputs. Finish playing buffered ticks first, except when the host
    // disables spectating (which must take effect immediately).
    fn must_drain(&self, event: &WatcherEvent) -> bool {
        !self.finished
            && !self.frames.is_empty()
            && match event {
                WatcherEvent::Closed(reason) => {
                    matches!(reason.as_str(), "host-left" | "host-disconnected")
                }
                WatcherEvent::SetStart { set_id, .. } => *set_id != self.set,
                WatcherEvent::Snapshot { set: Some(s), .. } => s.set_id != self.set,
                _ => false,
            }
    }

    fn tick(&mut self, game: &mut PonSession) -> bool {
        if self.finished || self.frames.is_empty() {
            return false;
        }
        if matches!(game.phase(), Phase::Finished(_)) {
            self.finished = true;
            self.frames.clear();
            return false;
        }
        let steps = if self.frames.len() > CATCHUP_THRESHOLD {
            self.frames.len().min(CATCHUP_STEPS)
        } else {
            1
        };
        for _ in 0..steps {
            let Some(pair) = self.frames.pop_front() else {
                break;
            };
            game.step(pair);
            if matches!(game.phase(), Phase::Finished(_)) {
                self.finished = true;
                self.frames.clear();
                break;
            }
        }
        true
    }
}

/// Spectator-side client watching a live PoN room.
pub(crate) struct Watch {
    socket: SpectateWatcher,
    stream: Stream,
    deferred: Option<Box<WatcherEvent>>,
    /// Latest room summary reported by the relay.
    pub(crate) room: Option<RoomSummary>,
}

impl Watch {
    /// Connect to `server` as a spectator for room `code`.
    pub(crate) fn connect(server: &str, code: &str) -> Result<Self, NetError> {
        let peer = format!("watch-{:016x}", saito_rtc::random_u64());
        let socket = SpectateWatcher::connect(server, code, &peer, Duration::from_secs(30))
            .map_err(NetError::Signal)?;
        Ok(Self {
            socket,
            stream: Stream::default(),
            deferred: None,
            room: None,
        })
    }

    /// Gracefully close the spectator connection.
    pub(crate) fn close(&mut self) {
        self.socket.close();
    }

    /// Number of confirmed ticks currently buffered ahead of playback.
    pub(crate) fn buffered(&self) -> usize {
        self.stream.frames.len()
    }

    /// Whether playback of the current set reached [`Phase::Finished`].
    pub(crate) fn finished(&self) -> bool {
        self.stream.finished
    }

    fn begin(&mut self, rules: &Rules, set: u32, data: &str) -> Result<Option<Setup>, NetError> {
        if set == 0 || data.len() > MAX_HEADER_B64 {
            return Err(NetError::Incompatible);
        }
        let bytes = base64_decode(data).map_err(|_| NetError::Invalid)?;
        let setup = decode_header(rules, &bytes)?;
        if set == self.stream.set {
            return Ok(None);
        }
        self.stream = Stream {
            set,
            ..Default::default()
        };
        Ok(Some(setup))
    }

    fn update(&mut self, room: RoomSummary) -> Result<(), NetError> {
        if room.meta.game != GAME {
            return Err(NetError::Incompatible);
        }
        self.room = Some(room);
        Ok(())
    }

    /// Poll the spectator socket. Returns `Ok(Some(setup))` when a new match
    /// starts (including late-join snapshots), at which point the caller should
    /// construct a fresh [`PonSession`] via `rules.start(setup.builds, setup.seeds)`
    /// and drive it with [`Watch::tick`] every [`super::TICK`] (62 ms).
    pub(crate) fn poll(&mut self, rules: &Rules, now: Instant) -> Result<Option<Setup>, NetError> {
        let mut setup = None;
        loop {
            let event = match self.deferred.take() {
                Some(event) => *event,
                None => match self.socket.poll(now).map_err(NetError::Signal)? {
                    Some(event) => event,
                    None => break,
                },
            };
            if self.stream.must_drain(&event) {
                self.deferred = Some(Box::new(event));
                break;
            }
            match event {
                WatcherEvent::Snapshot { room, set } => {
                    self.update(room)?;
                    if let Some(s) = set {
                        if s.checkpoint.is_some() {
                            return Err(NetError::Incompatible);
                        }
                        setup = self.begin(rules, s.set_id, &s.header_b64)?.or(setup);
                        for c in s.chunks {
                            self.stream.append(c.from_tick, c.count, &c.data_b64)?;
                        }
                    }
                }
                WatcherEvent::RoomUpdate(room) => self.update(room)?,
                WatcherEvent::Spectators(count) => {
                    if let Some(r) = &mut self.room {
                        r.spectators = count;
                    }
                }
                WatcherEvent::SetStart { set_id, header_b64 } => {
                    setup = self.begin(rules, set_id, &header_b64)?.or(setup);
                }
                WatcherEvent::Ticks {
                    set_id,
                    from_tick,
                    count,
                    data_b64,
                } if set_id == self.stream.set && set_id != 0 => {
                    self.stream.append(from_tick, count, &data_b64)?;
                }
                WatcherEvent::Closed(reason) => {
                    return Err(NetError::WatchClosed(reason == "disabled"));
                }
                _ => {}
            }
        }
        self.socket.set_resume_cursor(
            (self.stream.set != 0).then_some((self.stream.set, self.stream.received)),
        );
        Ok(setup)
    }

    #[cfg(test)]
    pub(super) fn replay_through_stream(
        rules: &Rules,
        setup: &Setup,
        pairs: &[[Control; 2]],
    ) -> Result<PonSession, NetError> {
        let header = encode_header(rules, setup);
        let decoded = decode_header(rules, &header)?;
        let mut session = rules
            .start(decoded.builds, decoded.seeds)
            .map_err(|_| NetError::BadBuild)?;
        let mut stream = Stream {
            set: 1,
            ..Default::default()
        };
        let mut offset = 0u32;
        for chunk in pairs.chunks(BATCH_TICKS) {
            let mut bytes = Vec::with_capacity(chunk.len() * BYTES_PER_TICK);
            for &[a, b] in chunk {
                bytes.push(a.encode() as u8);
                bytes.push(b.encode() as u8);
            }
            stream.append(
                offset,
                chunk.len() as u32,
                &saito_signaling::spectate::base64_encode(&bytes),
            )?;
            offset += chunk.len() as u32;
        }
        while stream.tick(&mut session) {}
        Ok(session)
    }

    /// Advance `game` by one tick (or a bounded catch-up batch when behind).
    /// Returns `true` if at least one confirmed tick was stepped.
    pub(crate) fn tick(&mut self, game: &mut PonSession) -> bool {
        self.stream.tick(game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pon_net::tests as parent_tests;
    use doja_compat::pon::{Command, Direction};
    use saito_signaling::spectate::base64_encode;

    fn pack(pairs: &[[Control; 2]]) -> String {
        let mut bytes = Vec::with_capacity(pairs.len() * BYTES_PER_TICK);
        for &[a, b] in pairs {
            bytes.push(a.encode() as u8);
            bytes.push(b.encode() as u8);
        }
        base64_encode(&bytes)
    }

    #[test]
    fn header_validates_signature_rules_and_builds() {
        assert_eq!(GAME, doja_compat::Game::Pon.id());
        let rules = parent_tests::synthetic_rules("JP", 50, 0x11);
        let alt_names = parent_tests::synthetic_rules("EN", 50, 0x22);
        let diff_rules = parent_tests::synthetic_rules("JP", 80, 0x11);
        let build = parent_tests::starter_build(&rules, 500, 1);
        let setup = Setup {
            builds: [build.clone(), build],
            seeds: [0x1122_3344_5566_7788, 0x99aa_bbcc_ddee_ff00],
        };
        let raw = encode_header(&rules, &setup);
        assert_eq!(raw.len(), HEADER_LEN);
        assert_eq!(decode_header(&rules, &raw), Ok(setup.clone()));
        // Names and audio differences must still match the same rules fingerprint.
        assert_eq!(decode_header(&alt_names, &raw), Ok(setup));
        assert_eq!(
            decode_header(&diff_rules, &raw),
            Err(NetError::Incompatible)
        );

        // Corrupt magic, wire version, fingerprint -> Incompatible.
        for idx in [0, 3, 4, 5, 36] {
            let mut bad = raw.clone();
            bad[idx] ^= 0xff;
            assert_eq!(decode_header(&rules, &bad), Err(NetError::Incompatible));
        }
        // Corrupt build HP to 0 -> BadBuild.
        let mut bad_build = raw.clone();
        bad_build[53] = 0;
        bad_build[54] = 0;
        assert_eq!(decode_header(&rules, &bad_build), Err(NetError::BadBuild));
        // Wrong length -> Incompatible.
        assert_eq!(
            decode_header(&rules, &raw[..raw.len() - 1]),
            Err(NetError::Incompatible)
        );
    }

    #[test]
    fn delayed_tail_precedes_rematch_and_close_but_not_disable() {
        let mut stream = Stream {
            set: 1,
            ..Default::default()
        };
        stream
            .append(0, 1, &pack(&[[Control::Pick(0), Control::Wait]]))
            .unwrap();
        let next = WatcherEvent::SetStart {
            set_id: 2,
            header_b64: String::new(),
        };
        let close = WatcherEvent::Closed("host-left".into());
        let drop_close = WatcherEvent::Closed("host-disconnected".into());
        let disable = WatcherEvent::Closed("disabled".into());
        assert!(stream.must_drain(&next));
        assert!(stream.must_drain(&close));
        assert!(stream.must_drain(&drop_close));
        assert!(!stream.must_drain(&disable));
        stream.frames.pop_front();
        assert!(!stream.must_drain(&close));
        assert!(!stream.must_drain(&next));
    }

    #[test]
    fn reconnect_overlap_deduplicates_and_rejects_invalid_chunks() {
        let mut stream = Stream::default();
        let p0 = [Control::Pick(0), Control::Wait];
        let p1 = [Control::Confirm, Control::Pick(1)];
        let p2 = [
            Control::Play(Command {
                direction: Some(Direction::Right),
                buster_held: true,
                use_chip: false,
            }),
            Control::Confirm,
        ];
        let p3 = [Control::Wait, Control::Custom];
        stream.append(0, 3, &pack(&[p0, p1, p2])).unwrap();
        assert_eq!(stream.frames.pop_front(), Some(p0));
        // Overlapping chunk from tick 1..4 only appends p3.
        stream.append(1, 3, &pack(&[p1, p2, p3])).unwrap();
        assert_eq!(stream.frames, VecDeque::from([p1, p2, p3]));
        assert_eq!(stream.received, 4);

        // Gap rejected.
        assert_eq!(
            stream.append(5, 1, &pack(&[[Control::Wait; 2]])),
            Err(NetError::Invalid)
        );
        // Zero count or over-cap count rejected.
        assert_eq!(stream.append(4, 0, ""), Err(NetError::Invalid));
        assert_eq!(
            stream.append(4, MAX_CHUNK_TICKS + 1, &pack(&[[Control::Wait; 2]])),
            Err(NetError::Invalid)
        );
        // Wrong byte length for declared count rejected.
        assert_eq!(
            stream.append(4, 2, &pack(&[[Control::Wait; 2]])),
            Err(NetError::Invalid)
        );
        // Invalid control byte (15 is undefined; 37 has invalid direction 5) rejected.
        assert_eq!(
            stream.append(4, 1, &base64_encode(&[15, 0])),
            Err(NetError::Invalid)
        );
        assert_eq!(
            stream.append(4, 1, &base64_encode(&[0, 37])),
            Err(NetError::Invalid)
        );
        // Invalid base64 rejected.
        assert_eq!(stream.append(4, 1, "%%%"), Err(NetError::Invalid));
        assert_eq!(stream.received, 4);
    }

    #[test]
    fn late_join_catchup_steps_in_bounded_batches_and_matches_reference() {
        let rules = parent_tests::synthetic_rules("JP", 50, 0x11);
        let build = parent_tests::starter_build(&rules, 40, 1);
        let seeds = [701, 702];
        let mut reference = rules.start([build.clone(), build.clone()], seeds).unwrap();
        let mut watcher = rules.start([build.clone(), build], seeds).unwrap();

        let mut recorded = Vec::new();
        // Enter battle and run enough ticks (> CATCHUP_THRESHOLD) to test
        // bounded catch-up before a lethal chip finishes the match.
        let plan = |t: usize| -> [Control; 2] {
            match t {
                0 => [Control::Pick(0), Control::Wait],
                1 => [Control::Confirm, Control::Confirm],
                50 => [
                    Control::Play(Command {
                        use_chip: true,
                        ..Command::default()
                    }),
                    Control::Wait,
                ],
                _ => [Control::Wait; 2],
            }
        };
        for t in 0..80 {
            let pair = plan(t);
            reference.step(pair);
            recorded.push(pair);
            if matches!(reference.phase(), Phase::Finished(_)) {
                break;
            }
        }
        assert!(matches!(reference.phase(), Phase::Finished(_)));
        assert!(recorded.len() > CATCHUP_THRESHOLD + CATCHUP_STEPS);

        let mut stream = Stream {
            set: 1,
            ..Default::default()
        };
        stream
            .append(0, recorded.len() as u32, &pack(&recorded))
            .unwrap();
        let before = stream.frames.len();
        assert!(stream.tick(&mut watcher));
        assert_eq!(before - stream.frames.len(), CATCHUP_STEPS);
        assert!(!stream.finished);

        while stream.tick(&mut watcher) {}
        assert!(stream.finished);
        assert!(stream.frames.is_empty());
        assert_eq!(watcher, reference);
    }

    #[test]
    fn buffer_cap_rejects_unbounded_stream() {
        let mut stream = Stream {
            set: 1,
            ..Default::default()
        };
        let chunk = pack(&vec![[Control::Wait; 2]; MAX_CHUNK_TICKS as usize]);
        let full_chunks = MAX_BUFFERED_TICKS / (MAX_CHUNK_TICKS as usize);
        for i in 0..full_chunks {
            stream
                .append((i as u32) * MAX_CHUNK_TICKS, MAX_CHUNK_TICKS, &chunk)
                .unwrap();
        }
        let rem = (MAX_BUFFERED_TICKS - stream.frames.len()) as u32;
        if rem > 0 {
            let tail = pack(&vec![[Control::Wait; 2]; rem as usize]);
            stream.append(stream.received, rem, &tail).unwrap();
        }
        assert_eq!(stream.frames.len(), MAX_BUFFERED_TICKS);
        assert_eq!(
            stream.append(stream.received, 1, &pack(&[[Control::Wait; 2]])),
            Err(NetError::Invalid)
        );
    }
}
