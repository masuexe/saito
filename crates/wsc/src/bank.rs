//! Extracted WonderSwan Color sound bank data for *Rockman EXE N1 Battle*
//! (Capcom driver) and *Rockman EXE WS* (Bandai driver).

use std::collections::HashSet;

/// Index into a [`SoundBank`]'s song table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SongId(pub u16);

/// One pitch envelope definition for *Rockman EXE N1 Battle*
/// (steps of `(delay_ticks, signed_period_offset)` with optional loop).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PitchEnvelope {
    pub steps: Vec<(u8, i16)>,
    pub loop_to: Option<usize>,
}

/// One volume envelope definition for *Rockman EXE N1 Battle*
/// (steps of `(delay_ticks, attenuation_0_to_15)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VolumeEnvelope {
    pub steps: Vec<(u8, u8)>,
}

/// One parsed *Rockman EXE N1 Battle* song header pointing into `song_blob` or `drum_blob`.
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
pub struct N1BattleBank {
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

impl N1BattleBank {
    pub fn song(&self, id: SongId) -> Option<&Song> {
        self.songs.get(id.0 as usize)?.as_ref()
    }

    pub fn drum(&self, id: u8) -> Option<&Song> {
        self.drums.get(id as usize)?.as_ref()
    }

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

/// One track assignment inside a *Rockman EXE WS* song header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WsTrack {
    /// Sequencer channel slot (`0..4` = SFX, `4..8` = BGM).
    pub slot: u8,
    /// WonderSwan PSG hardware channel (`0..=3`).
    pub hw_ch: u8,
    /// Track byte offset inside `ExeWsBank::song_blob`.
    pub offset: usize,
}

/// One parsed *Rockman EXE WS* song header pointing into `ExeWsBank::song_blob`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WsSong {
    pub tracks: Vec<WsTrack>,
    pub looping: bool,
}

impl WsSong {
    pub fn is_looping(&self) -> bool {
        self.looping
    }
}

/// Complete extracted sound bank for *Rockman EXE WS* (WonderSwan Color, Bandai driver).
#[derive(Clone, Debug)]
pub struct ExeWsBank {
    /// 143-entry WonderSwan 11-bit period lookup table (`F000:3443`).
    pub pitch_table: [u16; 143],
    /// 160 WonderSwan 32×4-bit waveforms (`F000:29A1`, 16 bytes each).
    pub waveforms: Vec<[u8; 16]>,
    /// 10 volume envelopes × 16 steps (`F000:33A3`, high nibble = level `0..15`).
    pub volume_envelopes: [u8; 160],
    /// 256-entry `(env_high_nibble | base_vol)` -> scaled volume high nibble (`F000:3561`).
    pub vol_scale_table: [u8; 256],
    /// 16 vibrato tables × 16 signed period offsets (`F000:3661`).
    pub vibrato_table: [i8; 256],
    /// 15-entry Ch 3 signed sweep step table (`F000:2992`).
    pub sweep_table: [i8; 15],
    /// Contiguous Bank `0xC0` BGM bytecode blob (`0x000000..0x010000`).
    pub song_blob: Vec<u8>,
    /// Main BGM song table (`0x00..=0x17`).
    pub songs: Vec<Option<WsSong>>,
}

impl ExeWsBank {
    pub fn song(&self, id: SongId) -> Option<&WsSong> {
        self.songs.get(id.0 as usize)?.as_ref()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.waveforms.is_empty() {
            return Err("empty waveform table".into());
        }
        for (idx, song) in self.songs.iter().enumerate() {
            if let Some(song) = song {
                for tr in &song.tracks {
                    if tr.slot >= 8 || tr.hw_ch >= 4 || tr.offset + 4 > self.song_blob.len() {
                        return Err(format!("ws song 0x{idx:02x}: invalid track {tr:?}"));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Summary metadata for one playable song in any [`SoundBank`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongInfo {
    pub track_count: usize,
    pub looping: bool,
}

impl SongInfo {
    pub fn is_looping(self) -> bool {
        self.looping
    }
}

/// Unified WonderSwan Color sound bank supporting both *Rockman EXE N1 Battle* and *Rockman EXE WS*.
#[derive(Clone, Debug)]
pub enum SoundBank {
    N1Battle(N1BattleBank),
    ExeWs(ExeWsBank),
}

impl SoundBank {
    /// Look up summary metadata for song `id`.
    pub fn song_info(&self, id: SongId) -> Option<SongInfo> {
        match self {
            Self::N1Battle(b) => b.song(id).map(|s| SongInfo { track_count: s.tracks.len(), looping: s.looping }),
            Self::ExeWs(b) => b.song(id).map(|s| SongInfo { track_count: s.tracks.len(), looping: s.looping }),
        }
    }

    /// Whether `id` resolves to a playable song with at least one track.
    pub fn has_song(&self, id: SongId) -> bool {
        self.song_info(id).is_some_and(|s| s.track_count > 0)
    }

    /// Whether song `id` loops indefinitely.
    pub fn is_looping(&self, id: SongId) -> Option<bool> {
        Some(self.song_info(id)?.looping)
    }

    /// Verify internal invariants of the extracted bank.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::N1Battle(b) => b.validate(),
            Self::ExeWs(b) => b.validate(),
        }
    }
}

/// Detect whether an N1 Battle track starting at `start` in `blob` loops via a backward `0xF0` jump,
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

/// Detect whether a *Rockman EXE WS* track starting at `base` in `blob` loops indefinitely
/// via `0xB0 0xF?` (unconditional loop jump), deducting executed steps from `budget`.
pub(crate) fn ws_track_is_looping_budgeted(blob: &[u8], base: usize, budget: &mut usize) -> Result<bool, ()> {
    let mut pc: u16 = 2; // skip 4-byte track header
    let mut loops: [(u8, u16); 3] = [(0, 0); 3];
    let mut call_cnt: u8 = 0;
    let mut call_ret: u16 = 0;
    let mut branch_var: u8 = 0;
    let mut seen_jumps: HashSet<u16> = HashSet::new();

    for _ in 0..100_000 {
        if *budget == 0 {
            return Err(());
        }
        *budget -= 1;
        let addr = base + usize::from(pc) * 2;
        let Some(&[op, arg]) = blob.get(addr..addr + 2) else {
            return Ok(false);
        };
        let cur_pc = pc;
        pc = pc.wrapping_add(1);

        if op < 0xA0 {
            continue;
        }
        match op {
            0xFF => return Ok(false),
            0xFD => {
                if let Some(entry) = loops.get_mut(usize::from(arg & 0x0F)) {
                    entry.1 = pc;
                }
            }
            0xB0 => {
                if (arg & 0xF0) == 0xF0 {
                    let Some(&(_, target)) = loops.get(usize::from(arg & 0x0F)) else {
                        return Ok(false);
                    };
                    if target <= cur_pc || !seen_jumps.insert(cur_pc) {
                        return Ok(true);
                    }
                    pc = target;
                } else if let Some(entry) = loops.get_mut(usize::from(arg >> 4)) {
                    entry.0 = arg & 0x0F;
                }
            }
            0xB1..=0xBF => {
                let n = op & 0x0F;
                if let Some(entry) = loops.get_mut(usize::from(arg & 0x0F)) {
                    if entry.0 == 0 {
                        entry.0 = n + 1;
                    }
                    entry.0 = entry.0.wrapping_sub(1);
                    if entry.0 != 0 {
                        pc = entry.1;
                    }
                }
            }
            0xAC => {
                if call_cnt == 1 {
                    call_cnt = 0;
                    pc = pc.wrapping_add(1);
                } else {
                    call_cnt = if call_cnt == 0 { arg } else { call_cnt - 1 };
                    call_ret = pc.wrapping_sub(1);
                    let Some(tgt) = blob.get(addr + 2..addr + 4) else { return Ok(false) };
                    pc = u16::from_le_bytes([tgt[0], tgt[1]]) >> 1;
                }
            }
            0xAD => pc = call_ret,
            0xA9 => match arg {
                0xF0 => branch_var = branch_var.wrapping_add(1),
                0xF1 => branch_var = branch_var.wrapping_sub(1),
                0xFE | 0xFF => {
                    let tbl_off = addr + 2 + usize::from(branch_var) * 2;
                    let Some(bytes) = blob.get(tbl_off..tbl_off + 2) else { return Ok(false) };
                    let target = u16::from_le_bytes([bytes[0], bytes[1]]);
                    if target <= cur_pc || !seen_jumps.insert(cur_pc) {
                        return Ok(true);
                    }
                    pc = target;
                }
                _ => branch_var = arg,
            },
            _ => {}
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
