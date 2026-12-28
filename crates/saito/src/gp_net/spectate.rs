//! GP uses the existing room relay. Its payload is a GP setup followed by
//! one byte per confirmed frame (P1 in the low nibble, P2 in the high one).
use super::{MAGIC, NetError, SLOT, Setup, standard, step_game};
use exegp_compat::Catalog;
use saito_gp_render::{AudioCue, GpSession, Lang};
use saito_signaling::spectate::{
    HostEvent, RoomMeta, RoomStage, RoomSummary, SpectateHost, SpectateWatcher, Visibility,
    WatcherEvent, base64_decode,
};
use std::collections::VecDeque;
use web_time::{Duration, Instant};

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
    if bytes.len() != 34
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

    pub(super) fn start(&mut self, catalog: &Catalog, game: &GpSession) -> bool {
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

    pub(super) fn flush(&mut self, bytes: &mut Vec<u8>, done: bool) {
        if self.meta.stage != RoomStage::Playing {
            return;
        }
        if bytes.len() >= 6 || done && !bytes.is_empty() {
            let count = bytes.len() as u32;
            self.socket.send_ticks(self.set, self.sent, count, bytes);
            self.sent += count;
            bytes.clear();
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
                    self.count = spectators
                }
                HostEvent::Refused { reason, message } => {
                    log::warn!("GP spectator relay refused: {reason:?} {message}")
                }
            }
        }
    }
}

#[derive(Default)]
struct Stream {
    set: u32,
    received: u32,
    frames: VecDeque<u8>,
    finished: bool,
}

impl Stream {
    fn append(&mut self, from: u32, count: u32, data: &str) -> Result<(), NetError> {
        if count == 0 || count > 4096 || data.len() > 5464 || from > self.received {
            return Err(NetError::Invalid);
        }
        let end = from.checked_add(count).ok_or(NetError::Invalid)?;
        if end <= self.received {
            return Ok(());
        }
        let bytes = base64_decode(data).map_err(|_| NetError::Invalid)?;
        if bytes.len() != count as usize
            || self.frames.len() + bytes.len() > 60 * 60 * 60
            || bytes.iter().any(|&b| {
                [b & 15, b >> 4]
                    .iter()
                    .any(|&v| u32::from(v) & SLOT == SLOT)
            })
        {
            return Err(NetError::Invalid);
        }
        self.frames
            .extend(&bytes[(self.received - from) as usize..]);
        self.received = end;
        Ok(())
    }

    // A close or rematch can arrive in the same batch as the delayed final
    // inputs. Never wait for more input, and honor privacy changes immediately.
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

    fn tick(&mut self, game: &mut GpSession, lang: Lang) -> Option<Vec<AudioCue>> {
        if self.finished || self.frames.is_empty() {
            return None;
        }
        game.set_lang(Lang::Native);
        let steps = if self.frames.len() > 90 { 30 } else { 1 };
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

pub struct Watch {
    socket: SpectateWatcher,
    stream: Stream,
    deferred: Option<Box<WatcherEvent>>,
    pub room: Option<RoomSummary>,
}

impl Watch {
    pub fn connect(server: &str, code: &str) -> Result<Self, NetError> {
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

    fn begin(
        &mut self,
        catalog: &Catalog,
        set: u32,
        data: &str,
    ) -> Result<Option<Setup>, NetError> {
        if set == 0 || data.len() > 48 {
            return Err(NetError::Incompatible);
        }
        let setup = decode(
            catalog,
            &base64_decode(data).map_err(|_| NetError::Invalid)?,
        )?;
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

    pub fn poll(&mut self, catalog: &Catalog, now: Instant) -> Result<Option<Setup>, NetError> {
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
                        setup = self.begin(catalog, s.set_id, &s.header_b64)?.or(setup);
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
                    setup = self.begin(catalog, set_id, &header_b64)?.or(setup)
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

    pub fn tick(&mut self, game: &mut GpSession, lang: Lang) -> Option<Vec<AudioCue>> {
        self.stream.tick(game, lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_signaling::spectate::base64_encode;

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
        assert!(stream.must_drain(&next));
        assert!(stream.must_drain(&close));
        assert!(!stream.must_drain(&WatcherEvent::Closed("disabled".into())));
        stream.frames.pop_front();
        assert!(!stream.must_drain(&close));
        assert!(!stream.must_drain(&next));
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
        for (from, count, bytes) in [(5, 1, 0), (4, 2, 0), (4, 1, 3), (4, 1, 0x30)] {
            assert_eq!(
                stream.append(from, count, &base64_encode(&[bytes])),
                Err(NetError::Invalid)
            );
        }
        assert_eq!(stream.received, 4);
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
