//! Extract a [`SoundBank`] directly from a *Rockman EXE N1 Battle* or *Rockman EXE WS*
//! WonderSwan Color ROM image.

use crate::bank::{
    ExeWsBank, N1BattleBank, PitchEnvelope, Song, SoundBank, VolumeEnvelope, WsSong, WsTrack, read_i16,
    track_is_looping_budgeted, ws_track_is_looping_budgeted,
};
use std::collections::HashMap;
use std::fmt;

/// Global bytecode scan step budget across an entire ROM extraction so malformed images
/// cannot stall import or startup.
const MAX_ROM_SCAN_BUDGET: usize = 2_000_000;

/// Expected ROM size for *Rockman EXE N1 Battle* (4 MiB).
pub const N1_ROM_SIZE: usize = 4 * 1024 * 1024;
/// Expected ROM size for *Rockman EXE WS* (4 MiB).
pub const WS_ROM_SIZE: usize = 4 * 1024 * 1024;

// ---- Rockman EXE N1 Battle constants --------------------------------------------------------

/// Required BGM song ID range in *Rockman EXE N1 Battle* (`0x02..=0x11`).
const N1_REQUIRED_BGM_RANGE: std::ops::RangeInclusive<usize> = 0x02..=0x11;

/// WonderSwan footer fields for *Rockman EXE N1 Battle (J)*.
const PUBLISHER_CAPCOM: u8 = 0x36;
const COLOR_WSC: u8 = 0x01;
const GAME_ID_N1_BATTLE: u8 = 0x01;
const ROM_SIZE_CODE_4MB: u8 = 0x06;

/// Sound driver segment (`0x3E95:0000`, mapped via ROM1 bank `0xF3` -> physical `0x33E950`).
const DRV_OFFSET: usize = 0x33E950;
const DRV_SIZE: usize = 0x16B0;

/// Offsets inside the N1 Battle sound driver module (`0x3E95:xxxx`).
const PITCH_TABLE_OFF: usize = 0x0552;
const DRUM_MAP_OFF: usize = 0x0890;
const PENV_TABLE_OFF: usize = 0x08C0;
const WAVE_TABLE_OFF: usize = 0x097C;
const VENV_TABLE_OFF: usize = 0x0A1C;
const PAN_TABLE_OFF: usize = 0x0B27;
const SONG_TABLE_OFF: usize = 0x0B47;
const DRUM_TABLE_OFF: usize = 0x0CE3;

const PENV_COUNT: usize = 5;
const WAVE_COUNT: usize = 10;
const VENV_COUNT: usize = 11;
const SONG_COUNT: usize = 103;
const DRUM_COUNT: usize = 6;

/// Contiguous bytecode ranges in the N1 Battle ROM (linear bank `0xC0 = 0xFF` -> physical `0x300000 + linear`).
const DRUM_SEG: u16 = 0x7E68;
const SONG_SEG: u16 = 0x7E76;
const DRUM_BLOB_ROM: usize = 0x37E680;
const DRUM_BLOB_LEN: usize = 0x00E0; // 0x37E680..0x37E760
const SONG_BLOB_ROM: usize = 0x37E760;
const SONG_BLOB_LEN: usize = 0x98A0; // 0x37E760..0x388000 (covers all 103 songs cleanly)

// ---- Rockman EXE WS constants ---------------------------------------------------------------

/// Required BGM song ID range in *Rockman EXE WS* (`0x01..=0x10`).
const WS_REQUIRED_BGM_RANGE: std::ops::RangeInclusive<usize> = 0x01..=0x10;

/// WonderSwan footer fields for *Rockman EXE WS (J)*.
const PUBLISHER_BANDAI: u8 = 0x01;
const GAME_ID_EXE_WS: u8 = 0x35;

/// Fixed `F000:xxxx` segment physical base in the 4 MiB *Rockman EXE WS* ROM (`0x3F0000`).
const WS_F000_BASE: usize = 0x3F0000;
const WS_DIR_OFF: usize = 0x2980;
const WS_SWEEP_TABLE_OFF: usize = 0x2992;
const WS_WAVE_TABLE_OFF: usize = 0x29A1;
const WS_WAVE_COUNT: usize = 160;
const WS_VENV_DATA_OFF: usize = 0x33A3;
const WS_VENV_DATA_LEN: usize = 160;
const WS_PITCH_TABLE_OFF: usize = 0x3443;
const WS_PITCH_COUNT: usize = 143;
const WS_VOL_SCALE_OFF: usize = 0x3561;
const WS_VIBRATO_OFF: usize = 0x3661;
const WS_INIT_SIG_OFF: usize = 0x3894;
const WS_BGM_COUNT: usize = 24;
const WS_BANK_C0_LEN: usize = 0x10000; // Full 64 KiB ROM1 bank `0xC0` (`0x000000..0x010000`)

/// Extraction error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    NotN1BattleRom,
    NotExeWsRom,
    BadChecksum { expected: u16, actual: u16 },
    DriverSignatureMismatch,
    InvalidData(&'static str),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotN1BattleRom => write!(f, "not a Rockman EXE N1 Battle WonderSwan Color ROM"),
            Self::NotExeWsRom => write!(f, "not a Rockman EXE WS WonderSwan Color ROM"),
            Self::BadChecksum { expected, actual } => {
                write!(f, "WonderSwan ROM checksum mismatch (header 0x{expected:04x}, actual 0x{actual:04x})")
            }
            Self::DriverSignatureMismatch => write!(f, "unexpected WonderSwan sound driver layout"),
            Self::InvalidData(msg) => write!(f, "invalid WSC sound data: {msg}"),
        }
    }
}

impl std::error::Error for ExtractError {}

fn verify_wsc_checksum(rom: &[u8]) -> Result<(), ExtractError> {
    let footer = &rom[rom.len() - 16..];
    let expected = u16::from_le_bytes([footer[14], footer[15]]);
    let actual = rom[..rom.len() - 2]
        .iter()
        .fold(0u16, |acc, &b| acc.wrapping_add(u16::from(b)));
    if actual != expected {
        return Err(ExtractError::BadChecksum { expected, actual });
    }
    Ok(())
}

/// Fast structural check for whether `rom` is a valid *Rockman EXE N1 Battle* `.wsc` image.
pub fn is_n1_battle_rom(rom: &[u8]) -> Result<(), ExtractError> {
    if rom.len() != N1_ROM_SIZE {
        return Err(ExtractError::NotN1BattleRom);
    }
    let footer = &rom[rom.len() - 16..];
    if footer[0] != 0xEA
        || footer[6] != PUBLISHER_CAPCOM
        || footer[7] != COLOR_WSC
        || footer[8] != GAME_ID_N1_BATTLE
        || footer[10] != ROM_SIZE_CODE_4MB
    {
        return Err(ExtractError::NotN1BattleRom);
    }
    verify_wsc_checksum(rom)
}

/// Fast structural check for whether `rom` is a valid *Rockman EXE WS* `.wsc` image.
pub fn is_exe_ws_rom(rom: &[u8]) -> Result<(), ExtractError> {
    if rom.len() != WS_ROM_SIZE {
        return Err(ExtractError::NotExeWsRom);
    }
    let footer = &rom[rom.len() - 16..];
    if footer[0] != 0xEA
        || footer[6] != PUBLISHER_BANDAI
        || footer[7] != COLOR_WSC
        || footer[8] != GAME_ID_EXE_WS
        || footer[10] != ROM_SIZE_CODE_4MB
    {
        return Err(ExtractError::NotExeWsRom);
    }
    verify_wsc_checksum(rom)
}

/// Extract the full [`SoundBank`] from a *Rockman EXE N1 Battle* WonderSwan Color ROM.
pub fn extract(rom: &[u8]) -> Result<SoundBank, ExtractError> {
    is_n1_battle_rom(rom)?;

    let drv = rom
        .get(DRV_OFFSET..DRV_OFFSET + DRV_SIZE)
        .ok_or(ExtractError::DriverSignatureMismatch)?;

    // Verify driver entry signature (`0x3E95:0000` sets DS=0x0FC3 and writes to 0x013D,
    // and init at `0x0358` writes ports 0x90 / 0x91 / 0x8F).
    if &drv[0x08..0x0D] != &[0xBB, 0xC3, 0x0F, 0x8E, 0xDB]
        || &drv[0x358..0x35C] != &[0xE6, 0x90, 0xE6, 0x91]
        || &drv[0x363..0x365] != &[0xE6, 0x8F]
    {
        return Err(ExtractError::DriverSignatureMismatch);
    }

    let mut pitch_table = [0u16; 96];
    for (i, slot) in pitch_table.iter_mut().enumerate() {
        *slot = read_u16(drv, PITCH_TABLE_OFF + i * 2)?;
    }

    let mut drum_map = [0u8; 48];
    drum_map.copy_from_slice(&drv[DRUM_MAP_OFF..DRUM_MAP_OFF + 48]);

    let mut waveforms = Vec::with_capacity(WAVE_COUNT);
    for i in 0..WAVE_COUNT {
        let mut wave = [0u8; 16];
        let start = WAVE_TABLE_OFF + i * 16;
        wave.copy_from_slice(&drv[start..start + 16]);
        waveforms.push(wave);
    }

    let mut pitch_envelopes = Vec::with_capacity(PENV_COUNT);
    for i in 0..PENV_COUNT {
        let ptr_off = PENV_TABLE_OFF + i * 2;
        let rel = read_u16(drv, ptr_off)?;
        let target = (ptr_off + 2).wrapping_add(usize::from(rel)) & 0xFFFF;
        pitch_envelopes.push(parse_pitch_envelope(drv, target)?);
    }

    let mut volume_envelopes = Vec::with_capacity(VENV_COUNT);
    for i in 0..VENV_COUNT {
        let ptr_off = VENV_TABLE_OFF + i * 2;
        let rel = read_u16(drv, ptr_off)?;
        let target = (ptr_off + 2).wrapping_add(usize::from(rel)) & 0xFFFF;
        volume_envelopes.push(parse_volume_envelope(drv, target)?);
    }

    let mut pan_table = [0u8; 32];
    pan_table.copy_from_slice(&drv[PAN_TABLE_OFF..PAN_TABLE_OFF + 32]);

    let drum_blob = rom
        .get(DRUM_BLOB_ROM..DRUM_BLOB_ROM + DRUM_BLOB_LEN)
        .ok_or(ExtractError::InvalidData("drum blob out of range"))?
        .to_vec();
    let song_blob = rom
        .get(SONG_BLOB_ROM..SONG_BLOB_ROM + SONG_BLOB_LEN)
        .ok_or(ExtractError::InvalidData("song blob out of range"))?
        .to_vec();

    let mut scan_budget = MAX_ROM_SCAN_BUDGET;
    let drums = parse_song_table(drv, DRUM_TABLE_OFF, DRUM_COUNT, DRUM_SEG, &drum_blob, &mut scan_budget)?;
    let songs = parse_song_table(drv, SONG_TABLE_OFF, SONG_COUNT, SONG_SEG, &song_blob, &mut scan_budget)?;

    for id in N1_REQUIRED_BGM_RANGE {
        if songs.get(id).and_then(|s| s.as_ref()).is_none_or(|s| s.tracks.is_empty()) {
            return Err(ExtractError::InvalidData("missing required BGM track"));
        }
    }

    let bank = SoundBank::N1Battle(N1BattleBank {
        pitch_table,
        drum_map,
        waveforms,
        pitch_envelopes,
        volume_envelopes,
        pan_table,
        drum_blob,
        drums,
        song_blob,
        songs,
    });
    bank.validate()
        .map_err(|_| ExtractError::InvalidData("bank validation failed"))?;
    Ok(bank)
}

/// Extract the full [`SoundBank`] from a *Rockman EXE WS* WonderSwan Color ROM.
pub fn extract_exe_ws(rom: &[u8]) -> Result<SoundBank, ExtractError> {
    is_exe_ws_rom(rom)?;

    let f000 = rom
        .get(WS_F000_BASE..WS_F000_BASE + 0x10000)
        .ok_or(ExtractError::DriverSignatureMismatch)?;

    // Verify Bandai sound driver init signature (`F000:3894`: writes ports 0x90, 0x94, 0x91, 0x8E, 0x8F)
    // and song bank directory entry 0 (`24` BGM tracks at offset `0x0000` in ROM1 bank `0xC0`).
    const INIT_SIG: [u8; 21] = [
        0xB0, 0x47, 0xE6, 0x90, // mov al, 0x47; out 0x90, al
        0x33, 0xC0, 0xE6, 0x94, // xor ax, ax; out 0x94, al
        0xB0, 0x07, 0xE6, 0x91, // mov al, 0x07; out 0x91, al
        0xB0, 0x18, 0xE6, 0x8E, // mov al, 0x18; out 0x8E, al
        0xB8, 0x03, 0x00, 0xE6, 0x8F, // mov ax, 3; out 0x8F, al
    ];
    const DIR0_SIG: [u8; 6] = [0x18, 0x00, 0x00, 0x00, 0xC0, 0x00];
    if &f000[WS_INIT_SIG_OFF..WS_INIT_SIG_OFF + INIT_SIG.len()] != &INIT_SIG
        || &f000[WS_DIR_OFF..WS_DIR_OFF + DIR0_SIG.len()] != &DIR0_SIG
    {
        return Err(ExtractError::DriverSignatureMismatch);
    }

    let mut sweep_table = [0i8; 15];
    for (dst, &b) in sweep_table.iter_mut().zip(&f000[WS_SWEEP_TABLE_OFF..WS_SWEEP_TABLE_OFF + 15]) {
        *dst = b as i8;
    }

    let mut waveforms = Vec::with_capacity(WS_WAVE_COUNT);
    for i in 0..WS_WAVE_COUNT {
        let mut wave = [0u8; 16];
        let start = WS_WAVE_TABLE_OFF + i * 16;
        wave.copy_from_slice(&f000[start..start + 16]);
        waveforms.push(wave);
    }

    let mut volume_envelopes = [0u8; WS_VENV_DATA_LEN];
    volume_envelopes.copy_from_slice(&f000[WS_VENV_DATA_OFF..WS_VENV_DATA_OFF + WS_VENV_DATA_LEN]);

    let mut pitch_table = [0u16; WS_PITCH_COUNT];
    for (i, slot) in pitch_table.iter_mut().enumerate() {
        *slot = read_u16(f000, WS_PITCH_TABLE_OFF + i * 2)?;
    }

    let mut vol_scale_table = [0u8; 256];
    vol_scale_table.copy_from_slice(&f000[WS_VOL_SCALE_OFF..WS_VOL_SCALE_OFF + 256]);

    let mut vibrato_table = [0i8; 256];
    for (dst, &b) in vibrato_table.iter_mut().zip(&f000[WS_VIBRATO_OFF..WS_VIBRATO_OFF + 256]) {
        *dst = b as i8;
    }

    let song_blob = rom
        .get(0..WS_BANK_C0_LEN)
        .ok_or(ExtractError::InvalidData("WS bank C0 out of range"))?
        .to_vec();

    let mut scan_budget = MAX_ROM_SCAN_BUDGET;
    let mut track_loop_cache: HashMap<usize, bool> = HashMap::new();
    let mut songs = Vec::with_capacity(WS_BGM_COUNT);

    for sid in 0..WS_BGM_COUNT {
        let hdr_off = usize::from(read_u16(&song_blob, sid * 2)?);
        let first_end = usize::from(read_u16(&song_blob, hdr_off + 4)?);
        if first_end <= hdr_off || !(first_end - hdr_off).is_multiple_of(6) {
            return Err(ExtractError::InvalidData("invalid WS song header"));
        }
        let n_tracks = (first_end - hdr_off) / 6;
        if n_tracks == 0 || n_tracks > 8 {
            return Err(ExtractError::InvalidData("invalid WS song track count"));
        }
        let mut tracks = Vec::with_capacity(n_tracks);
        let mut seen_slots: u8 = 0;
        let mut looping = false;
        for t in 0..n_tracks {
            let entry = hdr_off + t * 6;
            let ch_off = read_u16(&song_blob, entry)?;
            let hw_raw = read_u16(&song_blob, entry + 2)?;
            let data_off = usize::from(read_u16(&song_blob, entry + 4)?);
            if ch_off % 0x34 != 0 || ch_off / 0x34 >= 8 || hw_raw >= 4 {
                return Err(ExtractError::InvalidData("invalid WS channel assignment"));
            }
            let slot = (ch_off / 0x34) as u8;
            if seen_slots & (1 << slot) != 0 {
                return Err(ExtractError::InvalidData("duplicate WS channel slot"));
            }
            seen_slots |= 1 << slot;
            if data_off + 4 > song_blob.len() {
                return Err(ExtractError::InvalidData("WS track offset OOB"));
            }
            let track_loops = match track_loop_cache.get(&data_off) {
                Some(&cached) => cached,
                None => {
                    let computed = ws_track_is_looping_budgeted(&song_blob, data_off, &mut scan_budget)
                        .map_err(|()| ExtractError::InvalidData("WS song scan budget exceeded"))?;
                    track_loop_cache.insert(data_off, computed);
                    computed
                }
            };
            if track_loops {
                looping = true;
            }
            tracks.push(WsTrack { slot, hw_ch: hw_raw as u8, offset: data_off });
        }
        songs.push(Some(WsSong { tracks, looping }));
    }

    for id in WS_REQUIRED_BGM_RANGE {
        if songs.get(id).and_then(|s| s.as_ref()).is_none_or(|s| s.tracks.is_empty()) {
            return Err(ExtractError::InvalidData("missing required WS BGM track"));
        }
    }

    let bank = SoundBank::ExeWs(ExeWsBank {
        pitch_table,
        waveforms,
        volume_envelopes,
        vol_scale_table,
        vibrato_table,
        sweep_table,
        song_blob,
        songs,
    });
    bank.validate()
        .map_err(|_| ExtractError::InvalidData("WS bank validation failed"))?;
    Ok(bank)
}

fn parse_pitch_envelope(drv: &[u8], start: usize) -> Result<PitchEnvelope, ExtractError> {
    let mut pc = start;
    let mut steps = Vec::new();
    let mut addr_to_step = HashMap::new();
    let mut loop_to = None;

    for _ in 0..256 {
        let &b = drv.get(pc).ok_or(ExtractError::InvalidData("pitch envelope OOB"))?;
        if b == 0 {
            break;
        }
        if b == 0xF0 {
            let rel = read_i16(drv, pc + 1).ok_or(ExtractError::InvalidData("pitch env jump OOB"))?;
            let target = (pc + 3)
                .checked_add_signed(rel as isize)
                .ok_or(ExtractError::InvalidData("pitch env jump underflow"))?;
            loop_to = Some(
                *addr_to_step
                    .get(&target)
                    .ok_or(ExtractError::InvalidData("pitch env loop target not visited"))?,
            );
            break;
        }
        addr_to_step.insert(pc, steps.len());
        let val = read_i16(drv, pc + 1).ok_or(ExtractError::InvalidData("pitch env step OOB"))?;
        steps.push((b, val));
        pc += 3;
    }

    Ok(PitchEnvelope { steps, loop_to })
}

fn parse_volume_envelope(drv: &[u8], start: usize) -> Result<VolumeEnvelope, ExtractError> {
    let mut pc = start;
    let mut steps = Vec::new();

    for _ in 0..256 {
        let &b = drv.get(pc).ok_or(ExtractError::InvalidData("volume envelope OOB"))?;
        if b == 0 {
            break;
        }
        let &atten = drv.get(pc + 1).ok_or(ExtractError::InvalidData("volume envelope step OOB"))?;
        steps.push((b, atten));
        pc += 2;
    }

    Ok(VolumeEnvelope { steps })
}

fn parse_song_table(
    drv: &[u8],
    table_off: usize,
    count: usize,
    expected_seg: u16,
    blob: &[u8],
    scan_budget: &mut usize,
) -> Result<Vec<Option<Song>>, ExtractError> {
    let mut out = Vec::with_capacity(count);
    let mut track_loop_cache: HashMap<(bool, usize), bool> = HashMap::new();
    for i in 0..count {
        let entry = table_off + i * 4;
        let seg = read_u16(drv, entry)?;
        let off = read_u16(drv, entry + 2)?;
        if seg != expected_seg {
            return Err(ExtractError::InvalidData("unexpected song segment"));
        }
        let mut p = usize::from(off);
        let mut tracks = Vec::new();
        let mut seen_cmds: u16 = 0;
        loop {
            let &cmd = blob.get(p).ok_or(ExtractError::InvalidData("song header OOB"))?;
            p += 1;
            if cmd == 0 {
                break;
            }
            if cmd > 9 {
                return Err(ExtractError::InvalidData("unknown track command in song header"));
            }
            let bit = 1u16 << cmd;
            if seen_cmds & bit != 0 {
                return Err(ExtractError::InvalidData("duplicate track command in song header"));
            }
            seen_cmds |= bit;
            let rel = read_u16(blob, p)?;
            p += 2;
            let start = p + usize::from(rel);
            if start >= blob.len() {
                return Err(ExtractError::InvalidData("track start OOB"));
            }
            tracks.push((cmd, start));
        }
        if tracks.is_empty() {
            out.push(None);
        } else {
            let mut looping = false;
            for &(cmd, start) in &tracks {
                let key = (cmd == 9, start);
                let track_loops = match track_loop_cache.get(&key) {
                    Some(&cached) => cached,
                    None => {
                        let computed = track_is_looping_budgeted(blob, cmd, start, scan_budget)
                            .map_err(|()| ExtractError::InvalidData("song scan budget exceeded"))?;
                        track_loop_cache.insert(key, computed);
                        computed
                    }
                };
                if track_loops {
                    looping = true;
                }
            }
            out.push(Some(Song { tracks, looping }));
        }
    }
    Ok(out)
}

#[inline]
fn read_u16(data: &[u8], off: usize) -> Result<u16, ExtractError> {
    let bytes: [u8; 2] = data
        .get(off..off + 2)
        .ok_or(ExtractError::InvalidData("unexpected EOF"))?
        .try_into()
        .map_err(|_| ExtractError::InvalidData("unexpected EOF"))?;
    Ok(u16::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_rom_with_driver() -> Vec<u8> {
        let mut rom = vec![0u8; N1_ROM_SIZE];
        let f = rom.len() - 16;
        rom[f] = 0xEA;
        rom[f + 6] = PUBLISHER_CAPCOM;
        rom[f + 7] = COLOR_WSC;
        rom[f + 8] = GAME_ID_N1_BATTLE;
        rom[f + 10] = ROM_SIZE_CODE_4MB;

        // Driver signature bytes
        let d = DRV_OFFSET;
        rom[d + 0x08..d + 0x0D].copy_from_slice(&[0xBB, 0xC3, 0x0F, 0x8E, 0xDB]);
        rom[d + 0x358..d + 0x35C].copy_from_slice(&[0xE6, 0x90, 0xE6, 0x91]);
        rom[d + 0x363..d + 0x365].copy_from_slice(&[0xE6, 0x8F]);

        // Point all pitch/vol envelope entries to a 0x00 terminator right after each table
        for i in 0..PENV_COUNT {
            let pos = PENV_TABLE_OFF + i * 2;
            let rel = ((PENV_COUNT - 1 - i) * 2) as u16;
            rom[d + pos..d + pos + 2].copy_from_slice(&rel.to_le_bytes());
        }
        for i in 0..VENV_COUNT {
            let pos = VENV_TABLE_OFF + i * 2;
            let rel = ((VENV_COUNT - 1 - i) * 2) as u16;
            rom[d + pos..d + pos + 2].copy_from_slice(&rel.to_le_bytes());
        }
        // Populate valid segments in drum and song tables (all pointing at offset 0 = 0x00 terminator)
        for i in 0..DRUM_COUNT {
            let pos = DRUM_TABLE_OFF + i * 4;
            rom[d + pos..d + pos + 2].copy_from_slice(&DRUM_SEG.to_le_bytes());
        }
        for i in 0..SONG_COUNT {
            let pos = SONG_TABLE_OFF + i * 4;
            rom[d + pos..d + pos + 2].copy_from_slice(&SONG_SEG.to_le_bytes());
        }
        rom
    }

    fn fix_checksum(rom: &mut [u8]) {
        let sum = rom[..rom.len() - 2]
            .iter()
            .fold(0u16, |acc, &b| acc.wrapping_add(u16::from(b)));
        let f = rom.len() - 2;
        rom[f..f + 2].copy_from_slice(&sum.to_le_bytes());
    }

    #[test]
    fn rejects_empty_bgm_catalog() {
        let mut rom = synthetic_rom_with_driver();
        fix_checksum(&mut rom);
        assert_eq!(extract(&rom).unwrap_err(), ExtractError::InvalidData("missing required BGM track"));
    }

    #[test]
    fn rejects_duplicate_track_commands_immediately() {
        let mut rom = synthetic_rom_with_driver();
        // Put duplicate cmd 5 entries at song offset 0
        rom[SONG_BLOB_ROM..SONG_BLOB_ROM + 7].copy_from_slice(&[5, 4, 0, 5, 1, 0, 0]);
        rom[SONG_BLOB_ROM + 7] = 0xFF;
        fix_checksum(&mut rom);
        assert_eq!(
            extract(&rom).unwrap_err(),
            ExtractError::InvalidData("duplicate track command in song header")
        );
    }

    #[test]
    fn rejects_invalid_exe_ws_roms() {
        assert_eq!(is_exe_ws_rom(&[]), Err(ExtractError::NotExeWsRom));
        let mut fake = vec![0u8; WS_ROM_SIZE];
        let f = fake.len() - 16;
        fake[f] = 0xEA;
        fake[f + 6] = PUBLISHER_BANDAI;
        fake[f + 7] = COLOR_WSC;
        fake[f + 8] = GAME_ID_EXE_WS;
        fake[f + 10] = ROM_SIZE_CODE_4MB;
        assert!(matches!(is_exe_ws_rom(&fake), Err(ExtractError::BadChecksum { .. })));
        fix_checksum(&mut fake);
        assert_eq!(is_exe_ws_rom(&fake), Ok(()));
        assert_eq!(extract_exe_ws(&fake).unwrap_err(), ExtractError::DriverSignatureMismatch);
    }
}
