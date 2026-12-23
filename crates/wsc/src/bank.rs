//! Extracted WonderSwan Color sound bank data: lookup tables, waveforms,
//! pitch/volume envelopes, drum macros, and song bytecode blobs.

use std::collections::HashSet;

/// Index into a [`SoundBank`]'s song table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SongId(pub u16);

/// One pitch envelope definition (steps of `(delay_ticks, signed_period_offset)` with optional loop).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PitchEnvelope {
    pub steps: Vec<(u8, i16)>,
    pub loop_to: Option<usize>,
}

/// One volume envelope definition (steps of `(delay_ticks, attenuation_0_to_15)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeEnvelope {
    pub steps: Vec<(u8, u8)>,
}

/// One parsed song header pointing into either `SoundBank::song_blob` or `SoundBank::drum_blob`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    /// Track assignments `(cmd, start_offset)` from the song header (`cmd` in `1..=9`).
    pub tracks: Vec<(u8, usize)>,
    /// Whether any track in this song executes a backward `0xF0` jump (loops indefinitely).
    pub looping: bool,
}

impl Song {
    pub fn is_looping(&self) -> bool {
        self.looping
    }
}

/// Complete extracted sound bank for *Rockman EXE N1 Battle* (WonderSwan Color).
#[derive(Clone, Debug)]
pub struct SoundBank {
    /// 96-entry WonderSwan 11-bit period lookup table (`note 0x00..=0x5F`).
    pub pitch_table: [u16; 96],
    /// 48-entry drum note -> drum sub-song index map.
    pub drum_map: [u8; 48],
    /// 4-bit 32-sample WonderSwan waveforms (16 bytes each; low nibble = even sample, high nibble = odd).
    pub waveforms: Vec<[u8; 16]>,
    /// Pitch envelopes referenced by opcode `0xF5`.
    pub pitch_envelopes: Vec<PitchEnvelope>,
    /// Volume envelopes referenced by opcode `0xF7`.
    pub volume_envelopes: Vec<VolumeEnvelope>,
    /// 32-entry signed pan (`-16..=+15`) -> attenuation byte (`high=L`, `low=R`) table.
    pub pan_table: [u8; 32],
    /// Contiguous bytecode blob for drum sub-songs (segment `0x7E68`).
    pub drum_blob: Vec<u8>,
    /// Drum sub-song table (`0..6`).
    pub drums: Vec<Option<Song>>,
    /// Contiguous bytecode blob for main songs and SFX (segment `0x7E76`).
    pub song_blob: Vec<u8>,
    /// Main song & SFX table (`0x00..=0x66`).
    pub songs: Vec<Option<Song>>,
}

impl SoundBank {
    /// Look up song `id` in the main song table.
    pub fn song(&self, id: SongId) -> Option<&Song> {
        self.songs.get(id.0 as usize)?.as_ref()
    }

    /// Look up drum macro `id` in the drum sub-song table.
    pub fn drum(&self, id: u8) -> Option<&Song> {
        self.drums.get(id as usize)?.as_ref()
    }

    /// Verify internal invariants of the extracted bank.
    pub fn validate(&self) -> Result<(), String> {
        if self.waveforms.is_empty() {
            return Err("empty waveform table".into());
        }
        if self.pitch_envelopes.is_empty() || self.volume_envelopes.is_empty() {
            return Err("empty envelope table".into());
        }
        for (idx, song) in self.songs.iter().enumerate() {
            if let Some(song) = song {
                for &(cmd, off) in &song.tracks {
                    if !(1..=9).contains(&cmd) || off >= self.song_blob.len() {
                        return Err(format!("song 0x{idx:02x}: invalid track ({cmd}, {off})"));
                    }
                }
            }
        }
        for (idx, drum) in self.drums.iter().enumerate() {
            if let Some(drum) = drum {
                for &(cmd, off) in &drum.tracks {
                    if !(1..=9).contains(&cmd) || off >= self.drum_blob.len() {
                        return Err(format!("drum {idx}: invalid track ({cmd}, {off})"));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Detect whether a track starting at `start` in `blob` loops via a backward `0xF0` jump,
/// deducting executed steps from `budget` (`Err(())` if the global parse budget is exhausted).
pub(crate) fn track_is_looping_budgeted(blob: &[u8], cmd: u8, start: usize, budget: &mut usize) -> Result<bool, ()> {
    let is_drum = cmd == 9;
    let mut pc = start;
    let mut ret_addr: Option<usize> = None;
    let mut rep_start: Option<usize> = None;
    let mut rep_cnt: u16 = 0;
    let mut seen_jumps: HashSet<usize> = HashSet::new();

    for _ in 0..100_000 {
        if *budget == 0 {
            return Err(());
        }
        *budget -= 1;
        let Some(&b) = blob.get(pc) else { return Ok(false) };
        pc += 1;
        if b <= 0x7F {
            if pc >= blob.len() {
                return Ok(false);
            }
            pc += 1; // duration
            if !is_drum && b <= 0x5F && blob.get(pc) == Some(&0xF8) {
                pc += 1;
            }
            continue;
        }
        if is_drum {
            match b {
                0xF0 => {
                    let Some(rel) = read_i16(blob, pc) else { return Ok(false) };
                    let jump_at = pc - 1;
                    pc += 2;
                    let Some(next) = pc.checked_add_signed(rel as isize) else { return Ok(false) };
                    if rel < 0 || !seen_jumps.insert(jump_at) {
                        return Ok(true);
                    }
                    pc = next;
                }
                0xF1 => {
                    let Some(rel) = read_i16(blob, pc) else { return Ok(false) };
                    pc += 2;
                    ret_addr = Some(pc);
                    let Some(next) = pc.checked_add_signed(rel as isize) else { return Ok(false) };
                    pc = next;
                }
                0xF2 => {
                    let Some(ret) = ret_addr else { return Ok(false) };
                    pc = ret;
                }
                0xF3 => rep_start = Some(pc),
                0xF4 => {
                    let Some(&cnt) = blob.get(pc) else { return Ok(false) };
                    pc += 1;
                    if rep_cnt == 0 {
                        rep_cnt = u16::from(cnt);
                    }
                    rep_cnt = rep_cnt.wrapping_sub(1);
                    if rep_cnt != 0 {
                        let Some(rs) = rep_start else { return Ok(false) };
                        pc = rs;
                    }
                }
                0xF8 => {}
                0xF9 | 0xFD => pc += 1,
                0xF5..=0xF7 | 0xFA..=0xFC | 0xFE..=0xFF => return Ok(false),
                _ => return Ok(false),
            }
        } else {
            match b {
                0xEF | 0xF5..=0xF7 | 0xF9..=0xFD => pc += 1,
                0xF0 => {
                    let Some(rel) = read_i16(blob, pc) else { return Ok(false) };
                    let jump_at = pc - 1;
                    pc += 2;
                    let Some(next) = pc.checked_add_signed(rel as isize) else { return Ok(false) };
                    if rel < 0 || !seen_jumps.insert(jump_at) {
                        return Ok(true);
                    }
                    pc = next;
                }
                0xF1 => {
                    let Some(rel) = read_i16(blob, pc) else { return Ok(false) };
                    pc += 2;
                    ret_addr = Some(pc);
                    let Some(next) = pc.checked_add_signed(rel as isize) else { return Ok(false) };
                    pc = next;
                }
                0xF2 => {
                    let Some(ret) = ret_addr else { return Ok(false) };
                    pc = ret;
                }
                0xF3 => rep_start = Some(pc),
                0xF4 => {
                    let Some(&cnt) = blob.get(pc) else { return Ok(false) };
                    pc += 1;
                    if rep_cnt == 0 {
                        rep_cnt = u16::from(cnt);
                    }
                    rep_cnt = rep_cnt.wrapping_sub(1);
                    if rep_cnt != 0 {
                        let Some(rs) = rep_start else { return Ok(false) };
                        pc = rs;
                    }
                }
                0xF8 => {}
                0xFE | 0xFF => return Ok(false),
                _ => return Ok(false),
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
pub(crate) fn track_is_looping(blob: &[u8], cmd: u8, start: usize) -> bool {
    let mut budget = 100_000;
    track_is_looping_budgeted(blob, cmd, start, &mut budget).unwrap_or(false)
}

#[inline]
pub(crate) fn read_i16(blob: &[u8], off: usize) -> Option<i16> {
    let bytes: [u8; 2] = blob.get(off..off + 2)?.try_into().ok()?;
    Some(i16::from_le_bytes(bytes))
}
