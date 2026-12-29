//! Read-only DoJa ScratchPad music. Only the sequenced, looping BGM slots
//! are exposed. The remaining MLDs include sampled effects and jingles.
use std::io::Read;
mod player;
pub(crate) use player::Driver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Pon,
    Lon,
}

impl Game {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pon => "exepon",
            Self::Lon => "exelon",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pon => "EXEPoN",
            Self::Lon => "EXELoN",
        }
    }

    fn layout(self) -> (usize, usize) {
        match self {
            Self::Pon => (511_900, 30),
            Self::Lon => (512_000, 28),
        }
    }
}

pub struct SoundBank {
    songs: Vec<Option<Song>>,
}

impl SoundBank {
    pub fn song_ids(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.songs.len() as u16).filter(|&id| self.has_song(id))
    }

    pub fn has_song(&self, id: u16) -> bool {
        self.songs.get(id as usize).is_some_and(Option::is_some)
    }

    pub fn read(game: Game, sp: &[u8]) -> Result<Self, &'static str> {
        let (size, count) = game.layout();
        let header = sp
            .len()
            .checked_sub(size)
            .filter(|&x| x == 0 || x == 64)
            .ok_or("unexpected ScratchPad size")?;
        let data = bundle(&sp[header + 420_624..]).ok_or("invalid ScratchPad audio archive")?;
        let mut input = data.as_slice();
        if word(&mut input) != Some(count) {
            return Err("incorrect MLD count");
        }
        let mut sizes = take(&mut input, count * 4).ok_or("short MLD table")?;
        let mut songs = Vec::with_capacity(count);
        for id in 0..count {
            let len = word(&mut sizes).ok_or("missing MLD size")?;
            let mut file = take(&mut input, len).ok_or("short MLD")?;
            if take(&mut file, 4) != Some(b"melo") || word(&mut file) != Some(file.len()) {
                return Err("invalid MLD");
            }
            let bgm = match game {
                Game::Pon => id <= 10 && id != 5,
                Game::Lon => id < 10,
            };
            songs.push(if bgm {
                Some(parse(file).ok_or("unsupported MFi sequence")?)
            } else {
                None
            });
        }
        if !input.is_empty() {
            return Err("trailing MLD bytes");
        }
        Ok(Self { songs })
    }
}

// One deflated data.dat with a ZIP data descriptor. Bound both input and
// expansion and check the descriptor before trusting the embedded directory.
fn bundle(zip: &[u8]) -> Option<Vec<u8>> {
    if zip.get(..4)? != b"PK\x03\x04"
        || zip.get(6..10)? != [8, 0, 8, 0]
        || zip.get(26..28)? != [8, 0]
        || zip.get(30..38)? != b"data.dat"
    {
        return None;
    }
    let offset = 38 + u16::from_le_bytes(zip[28..30].try_into().ok()?) as usize;
    let raw = zip.get(offset..)?;
    let mut stream = flate2::bufread::DeflateDecoder::new(raw);
    let mut data = Vec::new();
    stream.by_ref().take(131_073).read_to_end(&mut data).ok()?;
    let n = stream.total_in() as usize;
    let desc = raw.get(n..n + 16)?;
    if data.len() > 131_072
        || &desc[..4] != b"PK\x07\x08"
        || desc[4..8] != crc32fast::hash(&data).to_le_bytes()
        || desc[8..12] != (n as u32).to_le_bytes()
        || desc[12..] != (data.len() as u32).to_le_bytes()
    {
        return None;
    }
    Some(data)
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (part, rest) = input.split_at_checked(n)?;
    *input = rest;
    Some(part)
}
fn word(input: &mut &[u8]) -> Option<usize> {
    Some(u32::from_be_bytes(take(input, 4)?.try_into().ok()?) as usize)
}
fn short(input: &mut &[u8]) -> Option<usize> {
    Some(u16::from_be_bytes(take(input, 2)?.try_into().ok()?) as usize)
}

struct Song {
    events: Vec<(u32, Event)>,
    start: u32,
    end: u32,
    restart: usize,
}

#[derive(Clone, Copy)]
enum Event {
    Control(u8, u8, u8),
    Note {
        channel: u8,
        key: u8,
        velocity: u8,
        end: u32,
    },
}

fn parse(mut input: &[u8]) -> Option<Song> {
    let len = short(&mut input)?;
    let header = take(&mut input, len)?;
    if header.get(2) != Some(&4) || !header.windows(8).any(|v| v == b"note\0\x02\0\x01") {
        return None;
    }
    let mut raw = Vec::new();
    let mut times = std::collections::BTreeMap::new();
    let mut start = None;
    let mut end = 0;
    for track in 0..4 {
        if take(&mut input, 4)? != b"trac" {
            return None;
        }
        let len = word(&mut input)?;
        let mut bytes = take(&mut input, len)?;
        let mut tick = 0u32;
        while !bytes.is_empty() {
            let &[delta, status, cmd]: &[u8; 3] = take(&mut bytes, 3)?.try_into().ok()?;
            tick = tick.checked_add(delta as u32)?;
            if status == 0xff && cmd >= 0xf0 {
                let size = short(&mut bytes)?;
                take(&mut bytes, size)?;
                continue;
            }
            let arg = take(&mut bytes, 1)?[0];
            let event = if status == 0xff {
                match cmd {
                    0xdc => {
                        tick = tick.checked_add((arg as u32) * 256)?;
                        continue;
                    }
                    0xdd if arg == 0 => start = Some(tick),
                    0xdd if arg == 1 => end = tick,
                    _ => {}
                }
                Event::Control(track * 4 + (arg >> 6), cmd, arg)
            } else {
                if status & 63 == 63 {
                    return None;
                }
                if cmd == 0 || arg >> 2 == 0 {
                    continue;
                }
                let stop = tick.checked_add(cmd as u32)?;
                times.insert(stop, 0);
                let shift = [0, 12, -24, -12][(arg & 3) as usize];
                // Relative to the percussion base. Melodic voices add 10.
                let key = (35 + (status & 63) as i16 + shift) as u8;
                Event::Note {
                    channel: track * 4 + (status >> 6),
                    key,
                    velocity: arg >> 2,
                    end: stop,
                }
            };
            times.insert(tick, 0);
            raw.push((tick, event));
        }
    }
    let start = start?;
    if !input.is_empty() || end <= start {
        return None;
    }
    // Tempo is global, including changes during a note's gate.
    raw.sort_by_key(|&(tick, _)| tick);
    let mut tempo = raw
        .iter()
        .filter_map(|&(tick, e)| match e {
            Event::Control(_, 0xc3, bpm) if bpm > 0 => Some((tick, bpm)),
            _ => None,
        })
        .peekable();
    let mut previous = 0;
    let mut samples = 0.0;
    let mut bpm = 120;
    times.insert(start, 0);
    for (&tick, time) in &mut times {
        samples +=
            (tick - previous) as f64 * super::SAMPLE_RATE as f64 * 60.0 / (48.0 * bpm as f64);
        if samples > super::SAMPLE_RATE as f64 * 600.0 {
            return None;
        }
        *time = samples.round() as u32;
        previous = tick;
        while let Some((_, rate)) = tempo.next_if(|&(at, _)| at == tick) {
            bpm = rate;
        }
    }
    let (start, end) = (times[&start], times[&end]);
    if end < start + super::SAMPLE_RATE / 4 {
        return None;
    }
    let mut events = Vec::new();
    for (tick, mut event) in raw {
        if times[&tick] >= end {
            break;
        }
        if let Event::Note { end, .. } = &mut event {
            *end = times[end];
        }
        events.push((times[&tick], event));
    }
    let restart = events.partition_point(|&(time, _)| time < start);
    if !events[restart..]
        .iter()
        .any(|(_, e)| matches!(e, Event::Note { .. }))
    {
        return None;
    }
    Some(Song {
        events,
        start,
        end,
        restart,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioBank, BankId, BattleAudio, CueAction, Songs, SoundCue, SoundId};
    use std::sync::Arc;

    fn tone() -> Vec<u8> {
        // A single test tone with a tempo change halfway through the gate.
        let mut data = b"\0\x0b\x01\x01\x04note\0\x02\0\x01".to_vec();
        let track = [
            0, 255, 0xc3, 120, 0, 255, 0xdd, 0, 0, 24, 48, 252, 24, 255, 0xc3, 60, 24, 255, 0xdd, 1,
        ];
        for t in [track.as_slice(), &[], &[], &[]] {
            data.extend(b"trac");
            data.extend((t.len() as u32).to_be_bytes());
            data.extend(t);
        }
        data
    }

    fn fixture(game: Game, body: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let (size, count) = game.layout();
        let mut data = (count as u32).to_be_bytes().to_vec();
        data.extend(((body.len() as u32).to_be_bytes()).repeat(count));
        data.extend(body.repeat(count));
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&data).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut bytes = vec![0; 420_624];
        bytes.extend(b"PK\x03\x04\x14\0\x08\0\x08\0");
        bytes.extend([0; 16]);
        bytes.extend(b"\x08\0\0\0data.dat");
        bytes.extend(&compressed);
        bytes.extend(b"PK\x07\x08");
        bytes.extend(crc32fast::hash(&data).to_le_bytes());
        bytes.extend((compressed.len() as u32).to_le_bytes());
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.resize(size, 0);
        bytes
    }

    #[test]
    fn directory_and_bounds() {
        let data = tone();
        let mut file = b"melo".to_vec();
        file.extend((data.len() as u32).to_be_bytes());
        file.extend(data);
        for game in [Game::Pon, Game::Lon] {
            let sp = fixture(game, &file);
            let bank = SoundBank::read(game, &sp).unwrap();
            assert_eq!(bank.song_ids().count(), 10);
            assert_eq!(bank.has_song(5), game == Game::Lon);
            assert_eq!(bank.has_song(10), game == Game::Pon);
            assert!(SoundBank::read(game, &fixture(game, b"melo")).is_err());
            assert!(SoundBank::read(game, &sp[..sp.len() - 1]).is_err());
        }
    }

    #[test]
    fn timeline_and_mixer() {
        let data = tone();
        for len in 0..data.len() {
            assert!(parse(&data[..len]).is_none());
        }
        let song = parse(&data).unwrap();
        assert_eq!(song.end, 24576);
        assert!(
            song.events
                .iter()
                .any(|(_, e)| matches!(e, Event::Note { end: 24576, .. }))
        );
        let bank = AudioBank::Mfi(Arc::new(SoundBank {
            songs: vec![Some(song)],
        }));
        let mut audio = BattleAudio::new(bank, Songs::numbers(1));
        audio.handle_actions([CueAction::Play(SoundCue::Music(SoundId(0)))]);
        let mut out = vec![];
        for _ in 0..100 {
            audio.tick(&mut out);
        }
        assert_eq!(audio.playing_music_of(BankId(0)), Some(0));
        for chunk in out.chunks(12000) {
            assert!(chunk.iter().any(|frame| frame[0].abs() > 0.005));
        }
        let mut copy = audio.clone();
        let (mut a, mut b) = (vec![], vec![]);
        audio.tick(&mut a);
        copy.tick(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    #[ignore = "requires local SAITO_PON_SP and SAITO_LON_SP files"]
    fn scratchpads() {
        for (game, var) in [(Game::Pon, "SAITO_PON_SP"), (Game::Lon, "SAITO_LON_SP")] {
            let bytes = std::fs::read(std::env::var_os(var).unwrap()).unwrap();
            let data = &bytes[bytes.len() - game.layout().0..];
            let mut padded = vec![0; 64];
            padded.extend(data);
            for sp in [data, padded.as_slice()] {
                let bank = SoundBank::read(game, sp).unwrap();
                assert_eq!(bank.songs.iter().flatten().count(), 10);
                if sp.len() == data.len() {
                    let bank = Arc::new(bank);
                    for id in bank.song_ids() {
                        let mut driver = Driver::new(bank.clone());
                        driver.apply(crate::Request::Start(m4a::SongId(id)));
                        let mut frames = vec![];
                        driver.render(Some(crate::SAMPLE_RATE as usize * 3), &mut frames);
                        assert!(frames.iter().flatten().all(|x| x.is_finite()));
                        assert!(
                            frames.iter().flatten().any(|x| x.abs() > 0.005),
                            "{game:?} {id}"
                        );
                    }
                }
                assert!(
                    SoundBank::read(
                        if game == Game::Pon {
                            Game::Lon
                        } else {
                            Game::Pon
                        },
                        sp
                    )
                    .is_err()
                );
            }
            padded[421000] ^= 1;
            assert!(SoundBank::read(game, &padded).is_err());
        }
    }
}
