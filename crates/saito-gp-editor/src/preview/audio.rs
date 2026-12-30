//! Optional Battle Chip GP M4A BGM and SFX playback for Battle Preview.
//! Never opens an audio device during construction or tests; playback starts
//! lazily only when the user enables audio in the desktop UI.
use saito_audio::{AudioOut, SoundCue, SoundId, Songs};
use saito_gp_battle::{Action, Impact, NaviOutcome, SlotOutcome};
use std::sync::Arc;

pub const BGM_NAVI_BATTLE: u16 = 12;
pub const BGM_RIVAL_BATTLE: u16 = 13;
pub const BGM_FINAL_BATTLE: u16 = 14;
pub const BGM_VICTORY: u16 = 15;

/// Verified Battle Chip GP M4A battle SFX IDs (`A89J` / `A89E`).
pub const SFX_SLOT_MISS: u16 = 108;
pub const SFX_SLOT_CUTIN: u16 = 110;
pub const SFX_SLOT_IN: u16 = 114;
pub const SFX_FIELD: u16 = 130;
pub const SFX_GUARD: u16 = 132;
pub const SFX_HIT: u16 = 155;
pub const SFX_DAMAGE: u16 = 159;
pub const SFX_RECOVER: u16 = 160;
pub const SFX_KO: u16 = 169;

const REQUIRED_SONGS: &[u16] = &[
    BGM_NAVI_BATTLE,
    BGM_RIVAL_BATTLE,
    BGM_FINAL_BATTLE,
    BGM_VICTORY,
    SFX_SLOT_CUTIN,
    SFX_SLOT_MISS,
    SFX_SLOT_IN,
    SFX_FIELD,
    SFX_GUARD,
    SFX_HIT,
    SFX_DAMAGE,
    SFX_RECOVER,
    SFX_KO,
];

fn prepare_bank(mut bank: m4a::SoundBank) -> Option<Arc<m4a::SoundBank>> {
    if bank.players.len() != 7 {
        return None;
    }
    if REQUIRED_SONGS
        .iter()
        .any(|&id| bank.song(m4a::SongId(id)).is_none())
    {
        return None;
    }
    let music = bank.players[0];
    let empty = m4a::bank::PlayerConfig {
        max_tracks: 0,
        ..music
    };
    bank.players.resize(32, empty);
    bank.players.swap(0, 31);
    for song in bank.songs.iter_mut().flatten() {
        if song.player == m4a::PlayerId(0) {
            song.player = m4a::PlayerId(31);
        }
    }
    Some(Arc::new(bank))
}

/// Extract the GP M4A sound bank from raw ROM bytes (A89J or A89E), remapping
/// GP's music player (0 -> 31) so music and SFX channels match `saito-audio`.
pub fn extract_bank(rom: &[u8]) -> Option<Arc<m4a::SoundBank>> {
    let (bank, _) = m4a::rom::extract(rom).ok()?;
    prepare_bank(bank)
}

/// Choose the authentic battle BGM track for the given opponent Navi ID.
pub fn battle_bgm(opponent_navi: u8, custom_rival: bool) -> u16 {
    if matches!(opponent_navi, 206 | 207) {
        BGM_FINAL_BATTLE
    } else if custom_rival {
        BGM_RIVAL_BATTLE
    } else {
        BGM_NAVI_BATTLE
    }
}

/// Map a resolved battle action to a GP M4A sound effect song ID (if any).
pub fn action_sfx(action: Action, ko: bool) -> Option<u16> {
    if ko {
        return Some(SFX_KO);
    }
    match action {
        Action::SlotIn {
            outcome: SlotOutcome::Insert,
            ..
        } => Some(SFX_SLOT_CUTIN),
        Action::SlotIn { outcome: SlotOutcome::Short, .. } => Some(SFX_SLOT_MISS),
        Action::Program(_, impact)
        | Action::SlotAttack { impact, .. }
        | Action::Defense { impact, .. } => match impact {
            Impact::Barrier | Impact::DefenseSet | Impact::Absorbed | Impact::Blocked => {
                Some(SFX_GUARD)
            }
            Impact::Recover | Impact::Buff { .. } | Impact::Gauge { .. } => Some(SFX_RECOVER),
            Impact::DefenseHit { destroyed: true }
            | Impact::Deleted { slot: Some(_) }
            | Impact::Jealousy { destroyed: 1.. }
            | Impact::Countered => Some(SFX_DAMAGE),
            Impact::Miss
            | Impact::FieldFailed
            | Impact::BuffFailed
            | Impact::Paralyzed
            | Impact::Deleted { slot: None }
            | Impact::Jealousy { destroyed: 0 } => None,
            _ => Some(SFX_HIT),
        },
        Action::Navi { outcome, .. } => match outcome {
            NaviOutcome::Hit => Some(SFX_HIT),
            NaviOutcome::Absorbed => Some(SFX_GUARD),
            NaviOutcome::Countered => Some(SFX_DAMAGE),
            NaviOutcome::Miss | NaviOutcome::Paralyzed => None,
        },
        Action::Field => Some(SFX_FIELD),
        _ => None,
    }
}

pub(crate) struct PreviewAudio {
    bank: Option<Arc<m4a::SoundBank>>,
    song_count: usize,
    out: Option<AudioOut>,
    enabled: bool,
    current_bgm: Option<u16>,
}

impl PreviewAudio {
    pub fn new(rom: &[u8]) -> Self {
        let bank = extract_bank(rom);
        let song_count = bank.as_ref().map_or(0, |b| b.songs.len());
        Self {
            bank,
            song_count,
            out: None,
            enabled: false,
            current_bgm: None,
        }
    }

    pub fn available(&self) -> bool {
        self.bank.is_some()
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) -> bool {
        if !enabled {
            self.enabled = false;
            self.stop();
            return false;
        }
        let Some(bank) = self.bank.as_ref() else {
            self.enabled = false;
            return false;
        };
        if self.out.is_none() {
            let songs = Songs::numbers(bank.songs.len());
            match AudioOut::new(Arc::clone(bank), songs) {
                Ok(out) => {
                    out.set_volume(0.65);
                    self.out = Some(out);
                }
                Err(_) => {
                    self.enabled = false;
                    return false;
                }
            }
        }
        self.enabled = true;
        true
    }

    pub fn play_bgm(&mut self, song_id: u16) {
        if !self.enabled
            || usize::from(song_id) >= self.song_count
            || self.current_bgm == Some(song_id)
        {
            return;
        }
        if let Some(out) = self.out.as_mut() {
            out.handle(&[SoundCue::Music(SoundId(song_id))]);
            self.current_bgm = Some(song_id);
        }
    }

    pub fn play_sfx(&mut self, song_id: u16) {
        if !self.enabled || usize::from(song_id) >= self.song_count {
            return;
        }
        if let Some(out) = self.out.as_mut() {
            out.handle(&[SoundCue::Effect(SoundId(song_id))]);
        }
    }

    pub fn stop(&mut self) {
        self.current_bgm = None;
        if let Some(out) = self.out.as_mut() {
            out.handle(&[SoundCue::StopMusic]);
        }
    }

    pub fn tick(&mut self) {
        if !self.enabled {
            return;
        }
        if let Some(out) = self.out.as_mut() {
            // Keep device buffer healthy without over-filling on high-refresh timers.
            if out.buffered() < 0.08 {
                out.tick();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_audio::BattleAudio;

    #[test]
    #[ignore = "local GP ROM"]
    fn extracts_exegp_sound_bank_and_renders_bgm_and_sfx() {
        for var in ["SAITO_EXEGP_ROM", "SAITO_EXEGP_US_ROM"] {
            let Some(path) = std::env::var_os(var) else {
                continue;
            };
            let rom = std::fs::read(path).unwrap();
            let bank = extract_bank(&rom).expect("valid GP M4A sound bank");
            let count = bank.songs.len();
            assert!(count > SFX_KO as usize);
            let mut audio = BattleAudio::new(bank, Songs::numbers(count));
            audio.handle(&[
                SoundCue::Music(SoundId(BGM_NAVI_BATTLE)),
                SoundCue::Effect(SoundId(SFX_SLOT_CUTIN)),
            ]);
            let mut samples = Vec::new();
            for _ in 0..10 {
                audio.tick(&mut samples);
            }
            assert!(!samples.is_empty());
            assert!(samples.iter().any(|&[l, r]| l.abs() > 1e-4 || r.abs() > 1e-4));

            // P1-5: An incomplete song table (truncated to 101 entries, missing SFX_KO = 169)
            // must be rejected so playback can never panic in BattleAudio::route().
            let (mut truncated, _) = m4a::rom::extract(&rom).unwrap();
            truncated.songs.truncate(101);
            assert!(prepare_bank(truncated).is_none());
        }
    }
}
