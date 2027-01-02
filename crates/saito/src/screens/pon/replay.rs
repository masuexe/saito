//! Every recorded tick contains both confirmed logical inputs, including
//! Custom Screen input. Nothing about the renderer or handset is persisted.
use doja_compat::pon::{
    session::{Build, Control, Phase, Rules, Session},
    wire::{BUILD_LEN, LEGACY_BUILD_LEN, LEGACY_VERSION, VERSION},
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use doja_compat::Game;
fn format_for(game: Game) -> (&'static str, &'static str, &'static [u8; 9]) {
    match game {
        Game::Pon => ("PoN", "saitoponreplay", b"SAITO-PON"),
        Game::Lon => ("LoN", "saitolonreplay", b"SAITO-LON"),
    }
}

const PREFIX: usize = 9 + 1 + 32;
const HEADER: usize = PREFIX + 2 * (8 + BUILD_LEN);
const MAX_TICKS: usize = 120_000;
const SUM: usize = 32;

#[derive(Clone)]
pub(super) struct Tape(Vec<u8>, Game);

impl Tape {
    pub fn new(rules: &Rules, builds: &[Build; 2], seeds: [u64; 2]) -> Self {
        let mut bytes = format_for(rules.game()).2.to_vec();
        bytes.push(VERSION);
        bytes.extend(rules.fingerprint());
        for (build, seed) in builds.iter().zip(seeds) {
            bytes.extend(seed.to_le_bytes());
            bytes.extend(build.encode());
        }
        Self(bytes, rules.game())
    }

    pub fn push(&mut self, pair: [Control; 2]) {
        if self.0.len() <= HEADER + MAX_TICKS * 2 {
            self.0.extend(pair.map(|c| c.encode() as u8));
        }
    }

    fn finish(mut self) -> Option<Vec<u8>> {
        if self.0.len() <= HEADER || self.0.len() > HEADER + MAX_TICKS * 2 {
            return None;
        }
        self.0.extend(Sha256::digest(&self.0));
        Some(self.0)
    }

    pub fn save(self, dir: &Path) -> std::io::Result<()> {
        let (label, ext, _) = format_for(self.1);
        let bytes = self.finish().ok_or(std::io::ErrorKind::InvalidData)?;
        fs::create_dir_all(dir)?;
        let time = chrono::Local::now()
            .format("%Y-%m-%d %H-%M-%S%.3f")
            .to_string();
        let path = dir.join(format!("{label} {time}.{ext}"));
        let mut file = File::create_new(&path)?;
        let result = file.write_all(&bytes).and_then(|()| file.sync_all());
        if result.is_err() {
            drop(file);
            let _ = fs::remove_file(path);
        }
        result
    }
}

pub(super) fn list(dir: &Path, game: Game) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(format_for(game).1))
        })
        .collect();
    paths.sort_unstable_by(|a, b| b.cmp(a));
    paths
}

pub(super) struct Playback {
    pub game: Session,
    pub cursor: usize,
    pub paused: bool,
    pub rows: Vec<[Control; 2]>,
    snapshots: Vec<Session>,
}

impl Playback {
    pub fn read(rules: &Rules, path: &Path) -> Option<Self> {
        let mut data = vec![];
        File::open(path)
            .ok()?
            .take((HEADER + MAX_TICKS * 2 + SUM + 1) as u64)
            .read_to_end(&mut data)
            .ok()?;
        Self::decode(rules, &data)
    }

    fn decode(rules: &Rules, bytes: &[u8]) -> Option<Self> {
        let version = *bytes.get(9)?;
        let (width, fingerprint) = match version {
            VERSION => (BUILD_LEN, rules.fingerprint()),
            LEGACY_VERSION => (LEGACY_BUILD_LEN, rules.legacy_fingerprint()),
            _ => return None,
        };
        let header = PREFIX + 2 * (8 + width);
        if !(header + SUM + 2..=header + SUM + 2 * MAX_TICKS).contains(&bytes.len()) {
            return None;
        }
        let (data, sum) = bytes.split_at(bytes.len() - SUM);
        if &Sha256::digest(data)[..] != sum {
            return None;
        }
        let rest = data
            .strip_prefix(format_for(rules.game()).2)?
            .strip_prefix(&[version])?
            .strip_prefix(&fingerprint[..])?;
        let mut fields = rest[..2 * (8 + width)].chunks_exact(8 + width);
        let mut read = || {
            let pair = fields.next()?;
            Some((
                u64::from_le_bytes(pair[..8].try_into().ok()?),
                Build::decode(rules, &pair[8..])?,
            ))
        };
        let (first, a) = read()?;
        let (second, b) = read()?;
        let game = rules.start([a, b], [first, second]).ok()?;
        let (inputs, tail) = data[header..].as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        let mut rows = Vec::with_capacity(inputs.len());
        for &[l, r] in inputs {
            rows.push([Control::decode(l.into())?, Control::decode(r.into())?]);
        }
        Some(Self {
            game: game.clone(),
            cursor: 0,
            paused: false,
            rows,
            snapshots: vec![game],
        })
    }

    pub fn advance(&mut self) {
        if self.paused {
            return;
        }
        self.game.step(self.rows[self.cursor]);
        self.cursor += 1;
        if self.cursor == self.snapshots.len() * 256 {
            self.snapshots.push(self.game.clone());
        }
        self.paused =
            self.cursor == self.rows.len() || matches!(self.game.phase(), Phase::Finished(_));
    }

    pub fn seek(&mut self, tick: usize) {
        let target = tick.min(self.rows.len());
        let checkpoint = (target / 256).min(self.snapshots.len() - 1);
        self.cursor = checkpoint * 256;
        self.game.clone_from(&self.snapshots[checkpoint]);
        // The UI requests short relative jumps. Never simulate unbounded input
        // from a file just to open it.
        let paused = self.paused;
        self.paused =
            self.cursor == self.rows.len() || matches!(self.game.phase(), Phase::Finished(_));
        while self.cursor < target && !self.paused {
            self.advance();
        }
        self.paused |= paused;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use doja_compat::{ScratchPad, animation::AnimationBank, pon::Command};

    #[test]
    #[ignore = "requires SAITO_PON_SP"]
    fn pon_recording_roundtrip_and_seek() {
        recording("SAITO_PON_SP");
    }
    #[test]
    #[ignore = "requires SAITO_LON_SP"]
    fn lon_recording_roundtrip_and_seek() {
        recording("SAITO_LON_SP");
    }
    fn recording(var: &str) {
        let bytes = fs::read(std::env::var_os(var).unwrap()).unwrap();
        let sp = ScratchPad::open(&bytes).unwrap();
        let rules = Rules::read(&sp, &AnimationBank::read(&sp).unwrap()).unwrap();
        let a = Build {
            navicust: Default::default(),
            folder: rules.catalog().starter().unwrap(),
            hp: 500,
            attack_level: 2,
        };
        let seeds: [u64; 2] = [18, 90];
        let mut old = format_for(rules.game()).2.to_vec();
        old.push(LEGACY_VERSION);
        old.extend(rules.legacy_fingerprint());
        for seed in seeds {
            old.extend(seed.to_le_bytes());
            old.extend(a.stored());
        }
        old.extend([12, 12]);
        old.extend(Sha256::digest(&old));
        let mut legacy = Playback::decode(&rules, &old).unwrap();
        legacy.advance();
        assert_eq!(legacy.game.phase(), Phase::Battle);
        assert_eq!(legacy.game.duel().hp(), [500, 500]);
        let mut equipped = a.clone();
        equipped.navicust = rules.navicust.equip(a.navicust, 0).unwrap();
        let builds = [equipped, a];
        let mut tape = Tape::new(&rules, &builds, seeds);
        let mut live = rules.start(builds, seeds).unwrap();
        for tick in 0..600 {
            let pair = match tick {
                0 => [Control::Pick(0), Control::Pick(1)],
                1 | 142 => [Control::Confirm; 2],
                2 => [
                    Control::Play(Command {
                        use_chip: true,
                        ..Default::default()
                    }),
                    Control::Wait,
                ],
                141 => [Control::Custom, Control::Wait],
                _ => [Control::Wait; 2],
            };
            tape.push(pair);
            live.step(pair);
        }
        let dir = tempfile::tempdir().unwrap();
        tape.save(dir.path()).unwrap();
        let files = list(dir.path(), rules.game());
        assert_eq!(files.len(), 1);
        let other = if rules.game() == Game::Pon {
            Game::Lon
        } else {
            Game::Pon
        };
        assert!(list(dir.path(), other).is_empty());
        let mut replay = Playback::read(&rules, &files[0]).unwrap();
        replay.seek(600);
        assert_eq!(replay.game, live);
        replay.seek(142);
        assert_eq!(replay.game.phase(), Phase::Custom);
        replay.seek(599);
        replay.paused = false;
        replay.advance();
        assert!(replay.paused);
        assert_eq!(replay.game, live);
        let mut bytes = fs::read(&files[0]).unwrap();
        for len in [0, HEADER, bytes.len() - 1] {
            assert!(Playback::decode(&rules, &bytes[..len]).is_none());
        }
        bytes[HEADER] = 255;
        assert!(Playback::decode(&rules, &bytes).is_none());
        let end = bytes.len() - SUM;
        let (raw, sum) = bytes.split_at_mut(end);
        sum.copy_from_slice(&Sha256::digest(raw));
        assert!(Playback::decode(&rules, &bytes).is_none());
    }
}
