//! GP uses the existing room relay. Its payload is a GP setup followed by
//! one byte per confirmed frame (P1 in the low nibble, P2 in the high one).
use super::{MAGIC, NetError, Setup, standard, step_game};
use crate::spectate::fixed::{self, Format, WatchError};
use exegp_compat::Catalog;
use saito_gp_render::{AudioCue, GpSession, Lang};
use saito_signaling::spectate::{
    HostEvent, RoomCard, RoomFace, RoomMeta, RoomStage, SpectateHost, Visibility,
};
use web_time::Instant;

pub const GAME: &str = "exegp";

fn header(region: &str, setup: Setup) -> Vec<u8> {
    let mut buf = MAGIC.to_vec();
    buf.extend(region.as_bytes());
    buf.extend(setup.seed.to_le_bytes());
    for deck in setup.decks {
        buf.extend(deck.slots());
    }
    buf
}

fn decode(catalog: &Catalog, bytes: &[u8]) -> Result<Setup, NetError> {
    if bytes.len() != Catalog::HEADER_BYTES
        || &bytes[..4] != MAGIC
        || &bytes[4..8] != catalog.region().code().as_bytes()
    {
        return Err(NetError::Incompatible);
    }
    let seed = u16::from_le_bytes([bytes[8], bytes[9]]);
    if seed == 0 {
        return Err(NetError::Invalid);
    }
    Ok(Setup {
        decks: [
            standard(catalog, &bytes[10..22])?,
            standard(catalog, &bytes[22..])?,
        ],
        seed,
    })
}

pub struct Broadcast {
    socket: SpectateHost,
    meta: RoomMeta,
    set: u32,
    sent: u32,
    pub count: u32,
}

impl Broadcast {
    pub fn new(
        server: &str,
        code: &str,
        name: &str,
        region: &str,
        visibility: Visibility,
        delay: u16,
    ) -> Self {
        let peer = format!("host-{:016x}", saito_rtc::random_u64());
        let mut host = Self {
            socket: SpectateHost::connect(server, code, &peer),
            meta: RoomMeta {
                game: GAME.into(),
                engine: saito_frontend::replay::ENGINE.into(),
                rules: format!("{region} · 1×"),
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

    pub fn configure(&mut self, visibility: Visibility, delay: u16) {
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

    pub(crate) fn start(&mut self, catalog: &Catalog, game: &GpSession) -> bool {
        if self.meta.visibility == Visibility::Off {
            return false;
        }
        self.meta.names[1] = "P2".into();
        self.meta.stage = RoomStage::Playing;
        self.socket.update_meta(self.meta.clone());
        self.set = self.set.wrapping_add(1).max(1);
        self.sent = 0;
        self.socket.start_set(
            self.set,
            &header(
                catalog.region().code(),
                Setup {
                    seed: game.seed(),
                    decks: game.decks(),
                },
            ),
        );
        true
    }

    pub(super) fn card(game: &GpSession) -> RoomCard {
        let state = game.battle().state();
        RoomCard {
            hp: state.health.navis,
            round: Some(state.turn.max(1)),
            faces: Some(game.decks().map(|deck| RoomFace {
                navi: deck.slots()[0].into(),
                ..Default::default()
            })),
            score: None,
        }
    }

    pub(super) fn flush(&mut self, bytes: &mut Vec<u8>, done: bool, card: RoomCard) {
        if self.meta.stage != RoomStage::Playing {
            return;
        }
        if bytes.len() >= 6 || done && !bytes.is_empty() {
            let count = bytes.len() as u32;
            self.socket
                .send_ticks_with_card(self.set, self.sent, count, bytes, Some(card));
            self.sent += count;
            bytes.clear();
        }
        if done {
            self.socket.end_set(self.set, "reopen");
            self.meta.stage = RoomStage::Lobby;
            self.socket.update_meta(self.meta.clone());
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn finish_test_match(&mut self, game: &mut GpSession) {
        let mut bytes = Vec::new();
        for i in 0..60000 {
            let input = match i {
                t if t % 29 == 0 => super::SLOT,
                t if t % 211 == 0 => 1,
                t if t % 7 == 0 => super::CONFIRM,
                _ => 0,
            };
            step_game(game, [input, input]);
            bytes.push(input as u8 * 17);
            if bytes.len() == 1024 || game.outro_done() {
                self.flush(&mut bytes, game.outro_done(), Self::card(game));
            }
            if game.outro_done() {
                break;
            }
        }
        assert!(game.outro_done());
    }

    pub(crate) fn poll(&mut self, now: Instant) {
        while let Some(event) = self.socket.poll(now) {
            match event {
                HostEvent::Connected { spectators } | HostEvent::Spectators(spectators) => {
                    self.count = spectators
                }
                HostEvent::Refused { reason, message } => {
                    log::warn!("GP spectator relay refused: {reason:?} {message}")
                }
            }
        }
    }
}

type Stream = fixed::Stream<Catalog>;
pub(crate) type Watch = fixed::Watch<Catalog>;

impl From<WatchError> for NetError {
    fn from(error: WatchError) -> Self {
        match error {
            WatchError::Signal(e) => Self::Signal(e),
            WatchError::Closed(disabled) => Self::WatchClosed(disabled),
            WatchError::Invalid => Self::Invalid,
            WatchError::Incompatible => Self::Incompatible,
        }
    }
}

impl Format for Catalog {
    type Frame = u8;
    type Setup = Setup;
    type Error = NetError;

    const HEADER_BYTES: usize = 34;
    const FRAME_BYTES: usize = 1;
    const MAX_BUFFERED: usize = 60 * 60 * 60;
    const CATCHUP_THRESHOLD: usize = 90;

    fn game_id(&self) -> &str {
        GAME
    }

    fn header(&self, bytes: &[u8]) -> Result<Setup, NetError> {
        decode(self, bytes)
    }

    fn frame(bytes: &[u8]) -> Option<Self::Frame> {
        Some(bytes[0])
    }
}

impl Stream {
    fn tick(&mut self, game: &mut GpSession, lang: Lang) -> Option<Vec<AudioCue>> {
        if self.finished || self.frames.is_empty() {
            return None;
        }
        game.set_lang(Lang::Native);
        let steps = if self.catching_up() { 30 } else { 1 };
        let mut music = None;
        let mut cues = Vec::new();
        for b in self.frames.drain(..steps) {
            step_game(game, [u32::from(b & 15), u32::from(b >> 4)]);
            cues = game.take_cues();
            // Skip transient sounds during catch-up, but keep the active track.
            if let Some(&cue) = cues.iter().rev().find(|c| !matches!(c, AudioCue::Sfx(_))) {
                music = Some(cue);
            }
            if game.outro_done() {
                self.finished = true;
                break;
            }
        }
        game.set_lang(lang);
        if let Some(cue) = music
            && cues.iter().all(|c| matches!(c, AudioCue::Sfx(_)))
        {
            cues.insert(0, cue);
        }
        Some(cues)
    }
}

impl Watch {
    pub fn tick(&mut self, game: &mut GpSession, lang: Lang) -> Option<Vec<AudioCue>> {
        self.stream.tick(game, lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_signaling::spectate::{SpectateDirectory, WatcherEvent, base64_encode};

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn relay_resume_rematch_and_disable_with_unplayed_ticks() {
        use web_time::Duration;

        fn wait(mut ready: impl FnMut(Instant) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !ready(Instant::now()) {
                assert!(Instant::now() < deadline, "timed out waiting for GP relay");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        let cat = super::super::tests::catalog();
        let deck = crate::gp_runtime::starter_deck(&cat);
        let game =
            |seed| GpSession::new(cat.clone(), [deck; 2], seed, 0, 0, true, Lang::Native).unwrap();
        let mut first = game(7);
        let server = saito_signaling::testing::Server::start();
        let url = server.url();
        let mut dir = SpectateDirectory::connect(&url);
        let mut host = Broadcast::new(
            &url,
            "ABC234",
            "P1",
            cat.region().code(),
            Visibility::Public,
            0,
        );
        assert!(host.start(&cat, &first));
        host.flush(&mut vec![1; 6], false, Broadcast::card(&first));
        wait(|now| {
            host.poll(now);
            dir.poll(now).unwrap().is_some_and(|rooms| {
                rooms.iter().any(|r| {
                    r.meta.stage == RoomStage::Playing && r.card == Some(Broadcast::card(&first))
                })
            })
        });
        let mut watch = Watch::connect(&url, "ABC234").unwrap();
        let mut seeds = Vec::new();
        wait(|now| {
            if let Some(setup) = watch.poll(&cat, now).unwrap() {
                seeds.push(setup.seed);
            }
            watch.stream.received == 6
        });
        assert_eq!(seeds, [7]);
        // Leaving a GP screen drops its watcher. The host and the other
        // viewer must stay in the same set and keep receiving updates.
        let mut other = Watch::connect(&url, "ABC234").unwrap();
        wait(|now| {
            other.poll(&cat, now).unwrap();
            host.poll(now);
            host.count == 2 && other.stream.received == 6
        });
        drop(other);
        wait(|now| {
            host.poll(now);
            host.count == 1
        });
        assert_eq!(watch.poll(&cat, Instant::now()).unwrap(), None);
        watch.tick(&mut first, Lang::Native).unwrap();
        watch.force_reconnect(Instant::now());
        assert!(watch.is_reconnecting());
        host.flush(&mut vec![2; 6], false, Broadcast::card(&first));
        wait(|now| {
            assert_eq!(watch.poll(&cat, now).unwrap(), None);
            watch.stream.received == 12
        });
        assert!(!watch.is_reconnecting());
        assert_eq!(watch.stream.frames, [1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2]);

        host.flush(&mut Vec::new(), true, Broadcast::card(&first));
        assert!(host.start(&cat, &game(8)));
        host.flush(&mut vec![3; 6], false, Broadcast::card(&game(8)));
        for _ in 0..11 {
            assert_eq!(watch.poll(&cat, Instant::now()).unwrap(), None);
            watch.tick(&mut first, Lang::Native).unwrap();
        }
        wait(|now| {
            if let Some(setup) = watch.poll(&cat, now).unwrap() {
                seeds.push(setup.seed);
            }
            watch.stream.received == 6
        });
        assert_eq!(seeds, [7, 8]);
        assert_eq!(watch.stream.frames, [3; 6]);
        host.flush(&mut Vec::new(), true, Broadcast::card(&first));
        assert!(host.start(&cat, &game(9)));
        host.configure(Visibility::Off, 0);
        wait(|now| match watch.poll(&cat, now) {
            Ok(None) => false,
            Err(NetError::WatchClosed(true)) => true,
            other => panic!("unexpected watch result {other:?}"),
        });
    }

    #[test]
    fn delayed_tail_precedes_rematch_and_close_but_not_disable() {
        let mut stream = Stream {
            set: 1,
            ..Default::default()
        };
        stream.append(0, 1, &base64_encode(&[1])).unwrap();
        let next = WatcherEvent::SetStart {
            set_id: 2,
            header_b64: String::new(),
        };
        let close = WatcherEvent::Closed("host-left".into());
        assert!(stream.tail().holds(&next));
        assert!(stream.tail().holds(&close));
        assert!(
            !stream
                .tail()
                .holds(&WatcherEvent::Closed("disabled".into()))
        );
        stream.frames.pop_front();
        assert!(!stream.tail().holds(&close));
        assert!(!stream.tail().holds(&next));
    }

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn mid_match_catch_up_starts_music_once() {
        let cat = super::super::tests::catalog();
        let deck = crate::gp_runtime::starter_deck(&cat);
        let mut game = GpSession::new(cat, [deck; 2], 7, 0, 0, true, Lang::Native).unwrap();
        let mut stream = Stream::default();
        stream.append(0, 150, &base64_encode(&[0; 150])).unwrap();
        for count in [1, 0] {
            let cues = stream.tick(&mut game, Lang::Native).unwrap();
            assert_eq!(
                cues.iter()
                    .filter(|c| matches!(c, AudioCue::Bgm(_)))
                    .count(),
                count
            );
        }
        assert_eq!(stream.frames.len(), 90);
    }

    #[test]
    fn reconnect_history_does_not_repeat_presses_or_skip_missing_ticks() {
        let mut stream = Stream::default();
        stream.append(0, 3, &base64_encode(&[1, 0x80, 4])).unwrap();
        assert_eq!(stream.frames.pop_front(), Some(1));
        stream.append(1, 3, &base64_encode(&[0x80, 4, 2])).unwrap();
        assert_eq!(stream.frames, [0x80, 4, 2]);
        for (from, count, bytes) in [(5, 1, 0), (4, 2, 0)] {
            assert_eq!(
                stream.append(from, count, &base64_encode(&[bytes])),
                Err(NetError::Invalid)
            );
        }
        assert_eq!(stream.received, 4);
        stream.append(4, 2, &base64_encode(&[3, 0x30])).unwrap();
    }

    #[test]
    #[ignore = "needs SAITO_EXEGP_ROM"]
    fn spectator_setup_checks_version_region_and_decks() {
        let cat = super::super::tests::catalog();
        let deck = crate::gp_runtime::starter_deck(&cat);
        let setup = Setup {
            decks: [deck, deck],
            seed: 7,
        };
        let encoded = header(cat.region().code(), setup);
        assert_eq!(decode(&cat, &encoded), Ok(setup));
        for i in [3, 4, 10, 22] {
            let mut bad = encoded.clone();
            bad[i] = 255;
            assert!(decode(&cat, &bad).is_err());
        }
    }
}
