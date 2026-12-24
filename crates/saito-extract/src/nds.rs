//! NitroFS reader, ARM9 overlays, and optional EXE5DS assets for the GBA game.
//!
//! When an optional EXE5DS ROM (`A5TJ`, `A5TE`, or `A5TP`) is configured via
//! [`set_exe5ds_rom_path`] or the `SAITO_EXE5DS_ROM` environment variable, this
//! module extracts the DS-exclusive Sol Cross battle sprites, Sol Cross corner
//! sun, Sol Cross emotion-window faces, and Danger (Critical) faces for MegaMan
//! and all 12 Team Navis directly from the ROM's NitroFS filesystem.
//!
//! When no DS ROM is provided (or if reading it fails), clean GBA fallback
//! assets are synthesized in memory from the extracted GBA EXE5 bundle so
//! Sol Cross and 5DS Danger HUD rendering always work seamlessly.

pub(crate) mod overlay;

use crate::{sprite, Error};
use saito_assets::{
    Bundle, FRAME_LAST, FRAME_LOOP, NaviDangerFace, Palette, SpriteFrame, SpritePart, SpriteSheet, Tiles,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// Supported EXE5DS / BN5DS NDS header game codes (JP / US / EU).
const VALID_GAME_CODES: [&[u8; 4]; 3] = [b"A5TJ", b"A5TE", b"A5TP"];

/// Regional edition of a Mega Man Battle Network 5: Double Team DS / Rockman
/// EXE 5 DS: Twin Leaders ROM (`A5TJ`, `A5TE`, or `A5TP`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exe5DsRegion {
    /// Japanese (`A5TJ` — Japanese battle voices).
    Jp,
    /// North American (`A5TE` — English battle voices).
    Us,
    /// European (`A5TP` — English battle voices).
    Eu,
}

impl Exe5DsRegion {
    pub fn from_game_code(code: &[u8; 4]) -> Option<Self> {
        match code {
            b"A5TJ" => Some(Self::Jp),
            b"A5TE" => Some(Self::Us),
            b"A5TP" => Some(Self::Eu),
            _ => None,
        }
    }

    /// Short voice-language badge for UI display (`"JP"` or `"EN"`).
    pub fn voice_tag(self) -> &'static str {
        match self {
            Self::Jp => "JP",
            Self::Us | Self::Eu => "EN",
        }
    }
}

/// Minimum NDS header length required to validate game code and FNT/FAT fields.
const NDS_HEADER_MIN_LEN: usize = 0x200;

/// Pinned sprite IDs for EXE5DS assets (must match `content/exe5/compat/assets.toml`).
pub const SOLCROSS_MEGAMAN_SPRITE: (u8, u8) = (0x00, 0x0d);
pub const BUSTER_ARM_SPRITE: (u8, u8) = (0x0c, 0x03);
pub const SOL_SUN_SPRITE: (u8, u8) = (0x10, 0x00);

/// Animation index for Sol Cross's buster arm inside `buster-arm` (`0c-03`).
pub const SOLCROSS_BUSTER_ARM_ANIM: usize = 0x0E;

/// Number of GBA EXE5 mugshots before the appended EXE5DS slots (`0x00..=0x26`).
pub const GBA_EXE5_MUGSHOT_COUNT: usize = 0x27;

/// Number of appended EXE5DS mugshot slots (`0x27..=0x2F`).
pub const DS_MUGSHOT_SLOTS: usize = 9;

/// Number of Team Navis in EXE5 (`0x80..=0x8B`: 6 Team ProtoMan + 6 Team Colonel).
pub const TEAM_NAVI_COUNT: usize = 12;

/// NitroFS paths inside EXE5DS ROMs.
const PATH_PL0D: &str = "data/rom/a/pl0d.bin";
const PATH_PSHL03: &str = "data/rom/a/pshl03.bin";
const PATH_SHL00: &str = "data/rom/a/shl00.bin";
const PATH_KOKORO_PIX: &str = "data/rom/a/kokoro_pix.bin";
const PATH_KOKORO_NAVI: &str = "data/rom/a/kokoro_navi.bin";
const PATH_KOKORO_CLT: &str = "data/rom/a/kokoro_clt.bin";
const PATH_SOUND_DATA: &str = "data/rom/ds/sound_data.sdat";

/// EXE5DS battle music tracks extracted from `data/rom/ds/sound_data.sdat`.
///
/// Each tuple is `(theme_key, sdat_seq_id, gba_counterpart)` where
/// `gba_counterpart` is the GBA EXE5 battle theme replaced when EXE5DS battle
/// music is active.
pub const EXE5DS_BATTLE_THEMES: &[(&str, u16, Option<&str>)] = &[
    ("ds-virus-battle", 21, Some("virus-battle")),
    ("ds-boss-battle", 22, Some("boss-battle")),
    ("ds-final-battle", 23, Some("final-battle")),
    ("ds-you-are-not-alone", 14, None),
    ("ds-liberate", 34, None),
    ("ds-exe1-battle", 37, None),
    ("ds-exe2-battle", 38, None),
    ("ds-exe3-battle", 39, None),
    ("ds-exe4-battle", 40, None),
    ("ds-exe45-battle", 41, None),
];

/// One EXE5DS `SDAT` BGM track entry (`S-135`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DsBgmTrack {
    pub key: &'static str,
    pub seq_id: u16,
    pub looping: bool,
    pub gba_counterpart: Option<&'static str>,
}

/// Synthetic `sdat::SoundBank::streams` slot used for the JP EXE5DS (`A5TJ`)
/// opening stream `STRM[0] OPdemo` (*Be Somewhere* by Buzy, 32.24s stereo).
pub const EXE5DS_BE_SOMEWHERE_SLOT: u16 = 42;
/// Synthetic `sdat::SoundBank::streams` slot used for the US/EU BN5DS (`A5TE`/`A5TP`)
/// opening stream `STRM[0] OPdemo` (26.66s stereo).
pub const EXE5DS_OPENING_STREAM_SLOT: u16 = 43;

/// Complete EXE5DS `sound_data.sdat` BGM catalog (`SEQ 01..=09`, `11..=41`, plus
/// regional `STRM[0] OPdemo` at slot `42` for JP *Be Somewhere* or `43` for
/// US/EU opening; `SEQ 00` is silent `BGM_NO` and `SEQ 10` duplicates `SEQ 01`),
/// ordered to match Legacy Collection's EXE5 tracklist followed by DS-exclusive tracks.
pub const EXE5DS_BGM_TRACKS: &[DsBgmTrack] = &[
    DsBgmTrack { key: "ds-title-screen", seq_id: 1, looping: true, gba_counterpart: Some("title-screen") },
    DsBgmTrack { key: "ds-nebula-theme", seq_id: 2, looping: true, gba_counterpart: Some("nebula-theme") },
    DsBgmTrack { key: "ds-acdc-town", seq_id: 3, looping: true, gba_counterpart: Some("acdc-town") },
    DsBgmTrack { key: "ds-indoors", seq_id: 4, looping: true, gba_counterpart: Some("indoors") },
    DsBgmTrack { key: "ds-scilab", seq_id: 5, looping: true, gba_counterpart: Some("scilab") },
    DsBgmTrack { key: "ds-crises", seq_id: 12, looping: true, gba_counterpart: Some("crises") },
    DsBgmTrack { key: "ds-transmission", seq_id: 15, looping: false, gba_counterpart: Some("transmission") },
    DsBgmTrack { key: "ds-main-comp", seq_id: 16, looping: true, gba_counterpart: Some("main-comp") },
    DsBgmTrack { key: "ds-virus-battle", seq_id: 21, looping: true, gba_counterpart: Some("virus-battle") },
    DsBgmTrack { key: "ds-winner-0", seq_id: 25, looping: true, gba_counterpart: Some("winner-0") },
    DsBgmTrack { key: "ds-oran-island", seq_id: 6, looping: true, gba_counterpart: Some("oran-island") },
    DsBgmTrack { key: "ds-event-occurance", seq_id: 11, looping: true, gba_counterpart: Some("event-occurance") },
    DsBgmTrack { key: "ds-drill-comp", seq_id: 17, looping: true, gba_counterpart: Some("drill-comp") },
    DsBgmTrack { key: "ds-network", seq_id: 19, looping: true, gba_counterpart: Some("network") },
    DsBgmTrack { key: "ds-boss-prelude", seq_id: 28, looping: true, gba_counterpart: Some("boss-prelude") },
    DsBgmTrack { key: "ds-liberate", seq_id: 34, looping: true, gba_counterpart: Some("liberate") },
    DsBgmTrack { key: "ds-boss-battle", seq_id: 22, looping: true, gba_counterpart: Some("boss-battle") },
    DsBgmTrack { key: "ds-liberate-boss-fanfare", seq_id: 24, looping: false, gba_counterpart: Some("liberate-boss-fanfare") },
    DsBgmTrack { key: "ds-navi-customizer", seq_id: 30, looping: true, gba_counterpart: Some("navi-customizer") },
    DsBgmTrack { key: "ds-queen-bohemia", seq_id: 7, looping: true, gba_counterpart: Some("queen-bohemia") },
    DsBgmTrack { key: "ds-ship-comp", seq_id: 32, looping: true, gba_counterpart: Some("ship-comp") },
    DsBgmTrack { key: "ds-end-city", seq_id: 8, looping: true, gba_counterpart: Some("end-city") },
    DsBgmTrack { key: "ds-castle-comp", seq_id: 33, looping: true, gba_counterpart: Some("castle-comp") },
    DsBgmTrack { key: "ds-undernet", seq_id: 20, looping: true, gba_counterpart: Some("undernet") },
    DsBgmTrack { key: "ds-sad", seq_id: 13, looping: true, gba_counterpart: Some("sad") },
    DsBgmTrack { key: "ds-you-are-not-alone", seq_id: 14, looping: true, gba_counterpart: Some("you-are-not-alone") },
    DsBgmTrack { key: "ds-dark-chip-factory", seq_id: 9, looping: true, gba_counterpart: Some("dark-chip-factory") },
    DsBgmTrack { key: "ds-factory-comp", seq_id: 18, looping: true, gba_counterpart: Some("factory-comp") },
    DsBgmTrack { key: "ds-trial", seq_id: 35, looping: true, gba_counterpart: Some("trial") },
    DsBgmTrack { key: "ds-1turn-delete", seq_id: 36, looping: false, gba_counterpart: Some("1turn-delete") },
    DsBgmTrack { key: "ds-game-over", seq_id: 27, looping: false, gba_counterpart: Some("game-over") },
    DsBgmTrack { key: "ds-loser", seq_id: 26, looping: true, gba_counterpart: Some("loser") },
    DsBgmTrack { key: "ds-final-battle", seq_id: 23, looping: true, gba_counterpart: Some("final-battle") },
    DsBgmTrack { key: "ds-credits", seq_id: 29, looping: true, gba_counterpart: Some("credits") },
    DsBgmTrack { key: "ds-winner-1", seq_id: 31, looping: false, gba_counterpart: Some("winner-1") },
    DsBgmTrack { key: "ds-exe1-battle", seq_id: 37, looping: true, gba_counterpart: None },
    DsBgmTrack { key: "ds-exe2-battle", seq_id: 38, looping: true, gba_counterpart: None },
    DsBgmTrack { key: "ds-exe3-battle", seq_id: 39, looping: true, gba_counterpart: None },
    DsBgmTrack { key: "ds-exe4-battle", seq_id: 40, looping: true, gba_counterpart: None },
    DsBgmTrack { key: "ds-exe45-battle", seq_id: 41, looping: true, gba_counterpart: None },
    DsBgmTrack { key: "ds-be-somewhere", seq_id: EXE5DS_BE_SOMEWHERE_SLOT, looping: false, gba_counterpart: None },
    DsBgmTrack { key: "ds-opening", seq_id: EXE5DS_OPENING_STREAM_SLOT, looping: false, gba_counterpart: None },
];

/// Minimum expected sizes for the `kokoro_*` files in EXE5DS.
const KOKORO_PIX_MIN_LEN: usize = 0x2C80;
const KOKORO_NAVI_MIN_LEN: usize = 0x2880;
const KOKORO_CLT_MIN_LEN: usize = 0x600;

/// Global optional EXE5DS ROM path configured by the host/settings.
static EXE5DS_ROM_PATH: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Configure the optional EXE5DS `.nds` ROM path used during `"exe5"` asset
/// extraction. Pass `None` to clear (reverting to `SAITO_EXE5DS_ROM` if set,
/// or GBA fallback).
pub fn set_exe5ds_rom_path(path: Option<PathBuf>) {
    let mut guard = EXE5DS_ROM_PATH.write().unwrap_or_else(|e| e.into_inner());
    *guard = path;
}

/// Currently configured EXE5DS `.nds` ROM path, falling back to the
/// `SAITO_EXE5DS_ROM` environment variable if unset.
pub fn exe5ds_rom_path() -> Option<PathBuf> {
    if let Some(p) = EXE5DS_ROM_PATH.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return Some(p);
    }
    std::env::var_os("SAITO_EXE5DS_ROM")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Validate an NDS header slice and total ROM size, returning
/// `(fnt_off, fnt_len, fat_off, fat_len)` when the ROM is a valid EXE5DS image
/// (`A5TJ`, `A5TE`, or `A5TP`) with in-bounds FNT and FAT tables.
fn validate_header_and_bounds(header: &[u8], file_len: u64) -> Option<(usize, usize, usize, usize)> {
    let code: &[u8; 4] = header.get(0x0C..0x10)?.try_into().ok()?;
    if !VALID_GAME_CODES.contains(&code) {
        return None;
    }
    nitro_tables(header, file_len)
}

fn nitro_tables(header: &[u8], file_len: u64) -> Option<(usize, usize, usize, usize)> {
    if file_len < NDS_HEADER_MIN_LEN as u64 || header.len() < 0x50 {
        return None;
    }
    let rd32 = |off: usize| u32::from_le_bytes(header[off..off + 4].try_into().unwrap()) as u64;
    let fnt_off = rd32(0x40);
    let fnt_len = rd32(0x44);
    let fat_off = rd32(0x48);
    let fat_len = rd32(0x4C);
    if fnt_len < 8 || fat_len < 8 {
        return None;
    }
    if fnt_off.checked_add(fnt_len)? > file_len || fat_off.checked_add(fat_len)? > file_len {
        return None;
    }
    Some((
        usize::try_from(fnt_off).ok()?,
        usize::try_from(fnt_len).ok()?,
        usize::try_from(fat_off).ok()?,
        usize::try_from(fat_len).ok()?,
    ))
}

/// Header-only discovery. A game code alone at 0x0C would match arbitrary
/// text files. Check the ARM9 binary and both NitroFS tables as well.
pub(crate) fn has_nitro_header(header: &[u8]) -> bool {
    let Some((fnt, _, fat, fat_len)) = nitro_tables(header, u32::MAX.into()) else { return false };
    let arm9 = u32::from_le_bytes(header[0x20..0x24].try_into().unwrap());
    let size = u32::from_le_bytes(header[0x2C..0x30].try_into().unwrap());
    header[0x0C..0x10].iter().all(u8::is_ascii_alphanumeric)
        && arm9 as usize >= NDS_HEADER_MIN_LEN && size > 0 && arm9.checked_add(size).is_some()
        && fnt >= NDS_HEADER_MIN_LEN && fat >= NDS_HEADER_MIN_LEN && fat_len % 8 == 0
}

/// Reject truncated images before the folder picker remembers a path or
/// makes a persistent copy of a sandboxed file.
pub(crate) fn image_fits(header: &[u8], len: u64) -> bool {
    if !has_nitro_header(header) || nitro_tables(header, len).is_none() {
        return false;
    }
    let offset = u32::from_le_bytes(header[0x20..0x24].try_into().unwrap());
    let size = u32::from_le_bytes(header[0x2C..0x30].try_into().unwrap());
    u64::from(offset) + u64::from(size) <= len
}

/// Return the regional edition (`Jp`, `Us`, `Eu`) if `path` points to a
/// readable EXE5DS / BN5DS NDS ROM (`A5TJ`, `A5TE`, or `A5TP`) with valid
/// FNT/FAT bounds.
pub fn exe5ds_rom_region(path: &Path) -> Option<Exe5DsRegion> {
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() < NDS_HEADER_MIN_LEN as u64 {
        return None;
    }
    let mut header = [0u8; NDS_HEADER_MIN_LEN];
    file.read_exact(&mut header).ok()?;
    validate_header_and_bounds(&header, meta.len())?;
    let code: &[u8; 4] = header[0x0C..0x10].try_into().ok()?;
    Exe5DsRegion::from_game_code(code)
}

/// Return `true` if `path` points to a readable EXE5DS / BN5DS NDS ROM (`A5TJ`,
/// `A5TE`, or `A5TP`) whose FNT and FAT tables are within file bounds.
pub fn is_exe5ds_rom(path: &Path) -> bool {
    exe5ds_rom_region(path).is_some()
}

/// Read-only view of an NDS ROM's NitroFS filesystem.
pub struct NitroFs<'a> {
    rom: &'a [u8],
    fnt_off: usize,
    fnt_len: usize,
    fat_off: usize,
    fat_len: usize,
}

impl<'a> NitroFs<'a> {
    /// Validate an EXE5DS ROM image in memory and construct a [`NitroFs`] reader.
    pub fn parse(rom: &'a [u8]) -> Option<Self> {
        let (fnt_off, fnt_len, fat_off, fat_len) = validate_header_and_bounds(rom, rom.len() as u64)?;
        Some(Self { rom, fnt_off, fnt_len, fat_off, fat_len })
    }

    /// For an NDS recipe whose own game code has already been matched.
    pub fn for_recipe(rom: &'a [u8]) -> Option<Self> {
        let (fnt_off, fnt_len, fat_off, fat_len) = nitro_tables(rom, rom.len() as u64)?;
        has_nitro_header(rom).then_some(Self { rom, fnt_off, fnt_len, fat_off, fat_len })
    }

    /// Look up a file inside NitroFS by slash-separated path (case-insensitive).
    pub fn read_file(&self, path: &str) -> Option<&'a [u8]> {
        let mut parts = path.split('/').filter(|s| !s.is_empty()).peekable();
        let mut dir_id: u16 = 0xF000;
        let mut depth = 0usize;
        while let Some(segment) = parts.next() {
            depth += 1;
            if depth > 32 {
                return None;
            }
            let want_dir = parts.peek().is_some();
            let dir_idx = (dir_id & 0x0FFF) as usize;
            let main_off = dir_idx.checked_mul(8)?;
            if main_off.checked_add(8)? > self.fnt_len {
                return None;
            }
            let entry = &self.rom[self.fnt_off + main_off..self.fnt_off + main_off + 8];
            let sub_off = u32::from_le_bytes(entry[0..4].try_into().unwrap()) as usize;
            let mut fid = u16::from_le_bytes(entry[4..6].try_into().unwrap()) as usize;
            if sub_off >= self.fnt_len {
                return None;
            }
            let mut pos = sub_off;
            let mut matched_dir = None;
            let mut matched_file = None;
            loop {
                if pos >= self.fnt_len {
                    return None;
                }
                let hdr = self.rom[self.fnt_off + pos];
                pos += 1;
                if hdr == 0 {
                    break;
                }
                let is_dir = (hdr & 0x80) != 0;
                let name_len = (hdr & 0x7F) as usize;
                let name_end = pos.checked_add(name_len)?;
                if name_end > self.fnt_len {
                    return None;
                }
                let name_bytes = &self.rom[self.fnt_off + pos..self.fnt_off + name_end];
                pos = name_end;
                let name_matches = std::str::from_utf8(name_bytes)
                    .is_ok_and(|n| n.eq_ignore_ascii_case(segment));
                if is_dir {
                    let id_end = pos.checked_add(2)?;
                    if id_end > self.fnt_len {
                        return None;
                    }
                    let sub_dir = u16::from_le_bytes(
                        self.rom[self.fnt_off + pos..self.fnt_off + id_end].try_into().unwrap(),
                    );
                    pos = id_end;
                    if want_dir && name_matches {
                        matched_dir = Some(sub_dir);
                        break;
                    }
                } else {
                    if !want_dir && name_matches {
                        matched_file = Some(fid);
                        break;
                    }
                    fid = fid.checked_add(1)?;
                }
            }
            if want_dir {
                dir_id = matched_dir?;
            } else {
                let file_id = matched_file?;
                return self.read_fat_entry(file_id);
            }
        }
        None
    }

    /// Look up `preferred` by exact NitroFS path, falling back to a recursive
    /// case-insensitive filename scan so regional ROMs (`A5TJ` / `A5TE` /
    /// `A5TP`) that relocate files under `data/rom_usa/` or `data/rom_eur/`
    /// still resolve cleanly.
    pub fn read_file_or_find(&self, preferred: &str, filename: &str) -> Option<&'a [u8]> {
        if let Some(bytes) = self.read_file(preferred) {
            return Some(bytes);
        }
        self.find_file_in_dir(0xF000, filename, 0)
    }

    fn read_fat_entry(&self, file_id: usize) -> Option<&'a [u8]> {
        let fat_entry_off = file_id.checked_mul(8)?;
        if fat_entry_off.checked_add(8)? > self.fat_len {
            return None;
        }
        let fat_entry = &self.rom[self.fat_off + fat_entry_off..self.fat_off + fat_entry_off + 8];
        let start = u32::from_le_bytes(fat_entry[0..4].try_into().unwrap()) as usize;
        let end = u32::from_le_bytes(fat_entry[4..8].try_into().unwrap()) as usize;
        if start > end || end > self.rom.len() {
            return None;
        }
        Some(&self.rom[start..end])
    }

    fn find_file_in_dir(&self, dir_id: u16, filename: &str, depth: usize) -> Option<&'a [u8]> {
        if depth > 16 {
            return None;
        }
        let dir_idx = (dir_id & 0x0FFF) as usize;
        let main_off = dir_idx.checked_mul(8)?;
        if main_off.checked_add(8)? > self.fnt_len {
            return None;
        }
        let entry = &self.rom[self.fnt_off + main_off..self.fnt_off + main_off + 8];
        let sub_off = u32::from_le_bytes(entry[0..4].try_into().unwrap()) as usize;
        let mut fid = u16::from_le_bytes(entry[4..6].try_into().unwrap()) as usize;
        if sub_off >= self.fnt_len {
            return None;
        }
        let mut pos = sub_off;
        let mut subdirs = Vec::new();
        loop {
            if pos >= self.fnt_len {
                break;
            }
            let hdr = self.rom[self.fnt_off + pos];
            pos += 1;
            if hdr == 0 {
                break;
            }
            let is_dir = (hdr & 0x80) != 0;
            let name_len = (hdr & 0x7F) as usize;
            let name_end = pos.checked_add(name_len)?;
            if name_end > self.fnt_len {
                break;
            }
            let name_bytes = &self.rom[self.fnt_off + pos..self.fnt_off + name_end];
            pos = name_end;
            if is_dir {
                let id_end = pos.checked_add(2)?;
                if id_end > self.fnt_len {
                    break;
                }
                let sub_dir = u16::from_le_bytes(
                    self.rom[self.fnt_off + pos..self.fnt_off + id_end].try_into().unwrap(),
                );
                pos = id_end;
                subdirs.push(sub_dir);
            } else {
                if std::str::from_utf8(name_bytes).is_ok_and(|n| n.eq_ignore_ascii_case(filename)) {
                    return self.read_fat_entry(fid);
                }
                fid = fid.checked_add(1)?;
            }
        }
        for sub_dir in subdirs {
            if let Some(found) = self.find_file_in_dir(sub_dir, filename, depth + 1) {
                return Some(found);
            }
        }
        None
    }
}

/// Extracted EXE5DS sprites and emotion-window assets ready to merge into an
/// EXE5 [`Bundle`].
#[derive(Clone, Debug)]
pub struct Exe5DsAssets {
    /// Sol Cross MegaMan battle sprite (`00-0d`, from `data/rom/a/pl0d.bin`).
    pub solcross_megaman: SpriteSheet,
    /// Extended buster arm sprite (`0c-03`, 15 animations including `0x0E` for
    /// Sol Cross, from `data/rom/a/pshl03.bin`).
    pub buster_arm: SpriteSheet,
    /// Sol Cross corner sun sprite (`10-00`, from `data/rom/a/shl00.bin`).
    pub sol_sun: SpriteSheet,
    /// Nine appended emotion-window mugshots (`0x27..=0x2F`):
    /// `(face_tiles, box_tiles, palette)`.
    pub mugshots: [(Tiles, Tiles, Palette); DS_MUGSHOT_SLOTS],
    /// Twelve Team Navi Danger faces (`0x80..=0x8B`).
    pub navi_danger_mugshots: Vec<Option<NaviDangerFace>>,
    /// EXE5DS battle music bank extracted from `data/rom/ds/sound_data.sdat`.
    pub sound: Option<sdat::SoundBank>,
    /// EXE5DS battle voice bank extracted from `SEQARC[0]` inside `sound_data.sdat`.
    pub voices: Option<sdat::VoiceBank>,
}

/// Mask off bit 15 of every BGR555 palette color (consistent with GBA `hud.palette`).
fn mask_palette(p: Palette) -> Palette {
    p.map(|c| c & 0x7FFF)
}

fn mask_sheet_palettes(sheet: &mut SpriteSheet) {
    for set in &mut sheet.palette_sets {
        for pal in set {
            *pal = mask_palette(*pal);
        }
    }
}

fn read_palette(data: &[u8], off: usize) -> Option<Palette> {
    let slice = data.get(off..off + 32)?;
    let pal = std::array::from_fn(|i| u16::from_le_bytes([slice[2 * i], slice[2 * i + 1]]) & 0x7FFF);
    Some(pal)
}

fn read_face_and_box(data: &[u8], off: usize) -> Option<(Tiles, Tiles)> {
    let face = Tiles::from_4bpp(data.get(off..off + 0x100)?);
    let box_tiles = Tiles::from_4bpp(data.get(off + 0x100..off + 0x180)?);
    Some((face, box_tiles))
}

/// Extract all EXE5DS assets from an in-memory `.nds` ROM image.
pub fn extract_from_bytes(rom: &[u8]) -> Result<Exe5DsAssets, Error> {
    let fs = NitroFs::parse(rom).ok_or_else(|| Error("not a valid EXE5DS ROM (expected A5TJ/A5TE/A5TP)".into()))?;

    let pl0d = fs
        .read_file_or_find(PATH_PL0D, "pl0d.bin")
        .ok_or_else(|| Error(format!("missing {PATH_PL0D} in EXE5DS ROM")))?;
    let mut solcross_megaman = sprite::sheet(pl0d, SOLCROSS_MEGAMAN_SPRITE.0, SOLCROSS_MEGAMAN_SPRITE.1)
        .ok_or_else(|| Error(format!("failed to decode {PATH_PL0D}")))?;
    mask_sheet_palettes(&mut solcross_megaman);

    let pshl03 = fs
        .read_file_or_find(PATH_PSHL03, "pshl03.bin")
        .ok_or_else(|| Error(format!("missing {PATH_PSHL03} in EXE5DS ROM")))?;
    let mut buster_arm = sprite::sheet(pshl03, BUSTER_ARM_SPRITE.0, BUSTER_ARM_SPRITE.1)
        .ok_or_else(|| Error(format!("failed to decode {PATH_PSHL03}")))?;
    mask_sheet_palettes(&mut buster_arm);
    if buster_arm.animations.len() <= SOLCROSS_BUSTER_ARM_ANIM {
        return Err(Error(format!(
            "{PATH_PSHL03} has {} animations (expected at least {})",
            buster_arm.animations.len(),
            SOLCROSS_BUSTER_ARM_ANIM + 1
        )));
    }

    let shl00 = fs
        .read_file_or_find(PATH_SHL00, "shl00.bin")
        .ok_or_else(|| Error(format!("missing {PATH_SHL00} in EXE5DS ROM")))?;
    let mut sol_sun = sprite::sheet(shl00, SOL_SUN_SPRITE.0, SOL_SUN_SPRITE.1)
        .ok_or_else(|| Error(format!("failed to decode {PATH_SHL00}")))?;
    mask_sheet_palettes(&mut sol_sun);
    // EXE5DS `shl00.bin` is sized for the 256x192 DS top screen (112x72); scale uniformly to 70%
    // (78x50, anchored to the top-right corner) so GBA 240x160 battle clearance matches NDS.
    scale_sol_sun_sprite(&mut sol_sun, 7, 10);

    let pix = fs
        .read_file_or_find(PATH_KOKORO_PIX, "kokoro_pix.bin")
        .ok_or_else(|| Error(format!("missing {PATH_KOKORO_PIX} in EXE5DS ROM")))?;
    let clt = fs
        .read_file_or_find(PATH_KOKORO_CLT, "kokoro_clt.bin")
        .ok_or_else(|| Error(format!("missing {PATH_KOKORO_CLT} in EXE5DS ROM")))?;
    let navi = fs
        .read_file_or_find(PATH_KOKORO_NAVI, "kokoro_navi.bin")
        .ok_or_else(|| Error(format!("missing {PATH_KOKORO_NAVI} in EXE5DS ROM")))?;

    if pix.len() < KOKORO_PIX_MIN_LEN || clt.len() < KOKORO_CLT_MIN_LEN || navi.len() < KOKORO_NAVI_MIN_LEN {
        return Err(Error("truncated kokoro_* emotion window files in EXE5DS ROM".into()));
    }

    // Verified against A5TJ `exe5ds.nds`:
    // - `kokoro_pix.bin` layout:
    //   - `0x0000 + pic * 0x180` (pic 0..=5): Base MegaMan (normal, angry, worried, full_synchro, evil, danger)
    //   - `0x0900` (12 * 0x100): 12 Double Souls
    //   - `0x1500` (11 * 0x80 = 0x580): 11 count boxes (10 down to 0)
    //   - `0x1A80 + (pic - 18) * 0x180` (pic 18..=23): BassCross (normal..danger)
    //   - `0x2380 + (pic - 24) * 0x180` (pic 24..=29): SolCross (normal..danger)
    // - `kokoro_clt.bin` layout (48 palettes x 32 bytes):
    //   - 0..=5: Base MegaMan (5 = danger)
    //   - 6..=17: 12 Double Souls normal
    //   - 18..=23: BassCross Gold (23 = danger)
    //   - 24..=29: SolCross (29 = danger)
    //   - 30..=41: 12 Double Souls Chaos Unison
    //   - 42..=46: BassCross Silver (normal..evil); slot 47 is all-zero in ROM
    //     because BassCross Gold & Silver share palette 23 for Danger.
    let mugshot_specs: [(usize, usize); DS_MUGSHOT_SLOTS] = [
        (0x2380, 24),             // 0x27: megaman-sol
        (0x2380 + 0x180, 25),     // 0x28: megaman-sol-angry
        (0x2380 + 2 * 0x180, 26), // 0x29: megaman-sol-worried
        (0x2380 + 3 * 0x180, 27), // 0x2a: megaman-sol-full-synchro
        (0x2380 + 4 * 0x180, 28), // 0x2b: megaman-sol-dark
        (5 * 0x180, 5),           // 0x2c: megaman-danger
        (0x1A80 + 5 * 0x180, 23), // 0x2d: megaman-hub-danger (BassCross Gold)
        (0x1A80 + 5 * 0x180, 23), // 0x2e: megaman-hub-colonel-danger (BassCross Silver shares pal 23)
        (0x2380 + 5 * 0x180, 29), // 0x2f: megaman-sol-danger
    ];
    let mut mugshots_vec = Vec::with_capacity(DS_MUGSHOT_SLOTS);
    for (pix_off, clt_idx) in mugshot_specs {
        let (face, box_tiles) = read_face_and_box(pix, pix_off)
            .ok_or_else(|| Error(format!("out-of-bounds kokoro_pix offset {pix_off:#x}")))?;
        let pal = read_palette(clt, clt_idx * 32)
            .ok_or_else(|| Error(format!("out-of-bounds kokoro_clt index {clt_idx}")))?;
        mugshots_vec.push((face, box_tiles, pal));
    }
    let mugshots: [(Tiles, Tiles, Palette); DS_MUGSHOT_SLOTS] = mugshots_vec.try_into().unwrap();

    // `kokoro_navi.bin` layout:
    // - `0x0000 + i * 0x180`: 12 Team Navis normal (face + box)
    // - `0x1200 + i * 0x180`: 12 Team Navis Danger (face + box)
    // - `0x2400 + i * 0x40`: normal + Full Synchro palettes
    // - `0x2700 + i * 0x20`: 12 Team Navis Danger palettes
    let mut navi_danger_mugshots = Vec::with_capacity(TEAM_NAVI_COUNT);
    for i in 0..TEAM_NAVI_COUNT {
        let (tiles, box_tiles) = read_face_and_box(navi, 0x1200 + i * 0x180)
            .ok_or_else(|| Error(format!("out-of-bounds kokoro_navi danger face {i}")))?;
        let palette = read_palette(navi, 0x2700 + i * 0x20)
            .ok_or_else(|| Error(format!("out-of-bounds kokoro_navi danger palette {i}")))?;
        navi_danger_mugshots.push(Some(NaviDangerFace { tiles, box_tiles, palette }));
    }

    let region = rom
        .get(0x0C..0x10)
        .and_then(|c| c.try_into().ok())
        .and_then(Exe5DsRegion::from_game_code);
    let (sound, voices) = match fs.read_file_or_find(PATH_SOUND_DATA, "sound_data.sdat") {
        Some(sdat_bytes) => {
            let seq_ids: Vec<u16> = EXE5DS_BGM_TRACKS
                .iter()
                .map(|t| t.seq_id)
                .filter(|&id| !matches!(id, EXE5DS_BE_SOMEWHERE_SLOT | EXE5DS_OPENING_STREAM_SLOT))
                .collect();
            let mut sound = sdat::parse::extract_sdat(sdat_bytes, &seq_ids).ok();
            if let Some(region) = region
                && let Some(bank) = sound.as_mut()
                && let Ok(Some(stream)) = sdat::parse::extract_sdat_strm(sdat_bytes, 0)
            {
                let slot = match region {
                    Exe5DsRegion::Jp => EXE5DS_BE_SOMEWHERE_SLOT,
                    Exe5DsRegion::Us | Exe5DsRegion::Eu => EXE5DS_OPENING_STREAM_SLOT,
                };
                bank.streams.insert(slot, stream);
            }
            let voices = sdat::parse::extract_ssar_voices(sdat_bytes).ok().filter(|v| !v.is_empty());
            (sound, voices)
        }
        None => (None, None),
    };

    Ok(Exe5DsAssets {
        solcross_megaman,
        buster_arm,
        sol_sun,
        mugshots,
        navi_danger_mugshots,
        sound,
        voices,
    })
}

/// Read an EXE5DS `.nds` ROM from disk and extract its assets.
pub fn extract_from_path(path: &Path) -> Result<Exe5DsAssets, Error> {
    if !is_exe5ds_rom(path) {
        return Err(Error(format!("{} is not a valid EXE5DS ROM", path.display())));
    }
    let bytes = std::fs::read(path)?;
    extract_from_bytes(&bytes)
}

/// Apply EXE5DS assets to an extracted EXE5 [`Bundle`]: uses the configured
/// EXE5DS ROM if set and valid, otherwise seamlessly synthesizes GBA fallback
/// assets. Returns the optional EXE5DS `SDAT` battle music bank, optional
/// `SSAR` battle voice bank, and any non-fatal warnings.
pub fn apply_exe5_ds_assets(graphics: &mut Bundle) -> (Option<sdat::SoundBank>, Option<sdat::VoiceBank>, Vec<String>) {
    let configured = exe5ds_rom_path();
    apply_exe5_ds_assets_from_path(graphics, configured.as_deref())
}

/// Like [`apply_exe5_ds_assets`], taking an explicit optional ROM path (useful
/// for deterministic testing without touching global state).
pub fn apply_exe5_ds_assets_from_path(
    graphics: &mut Bundle,
    rom_path: Option<&Path>,
) -> (Option<sdat::SoundBank>, Option<sdat::VoiceBank>, Vec<String>) {
    let mut warnings = Vec::new();
    if let Some(path) = rom_path {
        match extract_from_path(path) {
            Ok(mut ds) => {
                let sound = ds.sound.take();
                let voices = ds.voices.take();
                merge_ds_assets(graphics, ds);
                return (sound, voices, warnings);
            }
            Err(e) => {
                warnings.push(format!("exe5ds ROM fallback ({e}); using synthesized GBA assets"));
            }
        }
    }
    apply_gba_fallback(graphics);
    (None, None, warnings)
}

fn upsert_sprite(sprites: &mut Vec<SpriteSheet>, sheet: SpriteSheet) {
    let key = (sheet.category, sheet.index);
    if let Some(existing) = sprites.iter_mut().find(|s| (s.category, s.index) == key) {
        *existing = sheet;
    } else {
        sprites.push(sheet);
    }
    sprites.sort_by_key(|s| (s.category, s.index));
}

fn ensure_mugshot_slots(graphics: &mut Bundle, entries: [(Tiles, Tiles, Palette); DS_MUGSHOT_SLOTS]) {
    let target_len = GBA_EXE5_MUGSHOT_COUNT + DS_MUGSHOT_SLOTS;
    if graphics.hud.mugshots.len() < GBA_EXE5_MUGSHOT_COUNT {
        graphics.hud.mugshots.resize(GBA_EXE5_MUGSHOT_COUNT, (Tiles::default(), [0u16; 16]));
    }
    if graphics.hud.mugshot_boxes.len() < graphics.hud.mugshots.len() {
        graphics.hud.mugshot_boxes.resize(graphics.hud.mugshots.len(), Tiles::default());
    }
    if graphics.hud.mugshots.len() < target_len {
        graphics.hud.mugshots.resize(target_len, (Tiles::default(), [0u16; 16]));
        graphics.hud.mugshot_boxes.resize(target_len, Tiles::default());
    }
    for (offset, (face, box_tiles, pal)) in entries.into_iter().enumerate() {
        let slot = GBA_EXE5_MUGSHOT_COUNT + offset;
        graphics.hud.mugshots[slot] = (face, pal);
        graphics.hud.mugshot_boxes[slot] = box_tiles;
    }
}

fn merge_ds_assets(graphics: &mut Bundle, ds: Exe5DsAssets) {
    upsert_sprite(&mut graphics.sprites, ds.solcross_megaman);
    upsert_sprite(&mut graphics.sprites, ds.buster_arm);
    upsert_sprite(&mut graphics.sprites, ds.sol_sun);
    ensure_mugshot_slots(graphics, ds.mugshots);
    graphics.hud.navi_danger_mugshots = ds.navi_danger_mugshots;
}

// ---- GBA Fallback Synthesis -------------------------------------------------

/// Remap a GBA BGR555 palette into a warm Sol Cross palette (gold/amber/crimson
/// armor highlights while keeping skin tones, dark karma shading, and outlines crisp).
fn remap_solar_palette(pal: Palette) -> Palette {
    let mut out = [0u16; 16];
    for (i, &c) in pal.iter().enumerate() {
        if i == 0 || c == 0 {
            out[i] = c & 0x7FFF;
            continue;
        }
        let r = c & 31;
        let g = (c >> 5) & 31;
        let b = (c >> 10) & 31;
        let (nr, ng, nb) = if b > r && b >= g {
            // Blue/cyan armor -> layered Sol Cross gold (bright) to crimson-bronze (shadow).
            if b >= 18 {
                // Bright armor highlights -> sunlit gold.
                let nr = (b + 6).min(31);
                let ng = ((b * 3) / 4 + g / 4).min(28);
                let nb = (r / 2 + 3).min(12);
                (nr, ng, nb)
            } else {
                // Deep blue shadows & dark karma tones -> deep amber/crimson without washing out.
                let nr = (b + 5).min(24);
                let ng = ((b * 2) / 5 + g / 3).min(16);
                let nb = (r / 3 + 1).min(8);
                (nr, ng, nb)
            }
        } else if r >= 22 && g >= 22 && b >= 22 {
            // Bright white highlights -> warm sunlit cream/white.
            (31, g.min(30), b.saturating_sub(4))
        } else {
            // Skin/outlines/accents -> subtle warm shift.
            ((r + 2).min(31), (g + 1).min(31), b.saturating_sub(1))
        };
        out[i] = nr | (ng << 5) | (nb << 10);
    }
    out
}

/// Remap a GBA BGR555 palette into a high-contrast crimson/rose Danger palette
/// inspired by EXE5DS `kokoro_clt.bin` slots 5 / 23 / 29.
fn remap_danger_palette(pal: Palette) -> Palette {
    let mut out = [0u16; 16];
    for (i, &c) in pal.iter().enumerate() {
        if i == 0 || c == 0 {
            out[i] = c & 0x7FFF;
            continue;
        }
        let r = c & 31;
        let g = (c >> 5) & 31;
        let b = (c >> 10) & 31;
        let lum = (r * 3 + g * 5 + b * 2) / 10;
        let nr = (lum + 11).min(31);
        let ng = ((lum * 2) / 5).min(22);
        let nb = ((lum * 3) / 5 + 4).min(27);
        out[i] = nr | (ng << 5) | (nb << 10);
    }
    out
}

/// Uniformly downscale a top-right corner `sol-sun` sprite sheet by `num / den`
/// (nearest-neighbor in indexed 4bpp color space, preserving the original palette
/// and pinning the scaled pixels flush against the sprite's top-right edge).
fn scale_sol_sun_sprite(sheet: &mut SpriteSheet, num: usize, den: usize) {
    if num == 0 || den == 0 || num == den {
        return;
    }
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for list in &sheet.part_lists {
        for p in list {
            min_x = min_x.min(p.x as i32);
            min_y = min_y.min(p.y as i32);
            max_x = max_x.max(p.x as i32 + p.width as i32);
            max_y = max_y.max(p.y as i32 + p.height as i32);
        }
    }
    if min_x >= max_x || min_y >= max_y {
        return;
    }
    let src_w = (max_x - min_x) as usize;
    let src_h = (max_y - min_y) as usize;
    let dst_w = ((src_w * num + den / 2) / den).max(1);
    let dst_h = ((src_h * num + den / 2) / den).max(1);
    let grid_w = dst_w.div_ceil(8) * 8;
    let grid_h = dst_h.div_ceil(8) * 8;
    let pad_x = grid_w - dst_w;

    // Decompose a multiple-of-8 span into valid GBA OAM dimensions (32, 16, 8).
    fn chunk_oam(mut total: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for sz in [32usize, 16, 8] {
            while total >= sz {
                out.push(sz);
                total -= sz;
            }
        }
        out
    }
    let col_chunks = chunk_oam(grid_w);
    let row_chunks = chunk_oam(grid_h);

    let mut new_tilesets: Vec<Tiles> = Vec::new();
    let mut new_part_lists: Vec<Vec<SpritePart>> = Vec::new();
    let mut cache: std::collections::HashMap<(u16, u16), (u16, u16)> = std::collections::HashMap::new();

    for anim in &mut sheet.animations {
        for frame in anim.iter_mut() {
            let key = (frame.tileset, frame.parts);
            if let Some(&(t_idx, p_idx)) = cache.get(&key) {
                frame.tileset = t_idx;
                frame.parts = p_idx;
                continue;
            }
            let mut src = vec![0u8; src_w * src_h];
            if let (Some(tiles), Some(parts)) = (
                sheet.tilesets.get(frame.tileset as usize),
                sheet.part_lists.get(frame.parts as usize),
            ) {
                // Draw back-to-front so earlier OAM parts take priority on overlap.
                for part in parts.iter().rev() {
                    let pw = part.width as usize;
                    let ph = part.height as usize;
                    let tw = pw / 8;
                    for py in 0..ph {
                        let sy = if part.vflip { ph - 1 - py } else { py };
                        for px in 0..pw {
                            let sx = if part.hflip { pw - 1 - px } else { px };
                            let ti = part.tile as usize + (sy / 8) * tw + (sx / 8);
                            let ci = tiles.get(ti).map_or(0, |t| t[(sy % 8) * 8 + (sx % 8)]);
                            if ci == 0 {
                                continue;
                            }
                            let gx = part.x as i32 + px as i32 - min_x;
                            let gy = part.y as i32 + py as i32 - min_y;
                            if gx >= 0 && gy >= 0 && (gx as usize) < src_w && (gy as usize) < src_h {
                                src[gy as usize * src_w + gx as usize] = ci;
                            }
                        }
                    }
                }
            }

            let mut dst = vec![0u8; grid_w * grid_h];
            for dy in 0..dst_h {
                let sy = (((2 * dy + 1) * src_h) / (2 * dst_h)).min(src_h - 1);
                for dx in 0..dst_w {
                    let sx = (((2 * dx + 1) * src_w) / (2 * dst_w)).min(src_w - 1);
                    dst[dy * grid_w + (pad_x + dx)] = src[sy * src_w + sx];
                }
            }

            let mut pixels: Vec<u8> = Vec::new();
            let mut parts_out: Vec<SpritePart> = Vec::new();
            let mut y_off = 0usize;
            for &ch in &row_chunks {
                let mut right_off = 0usize;
                for &cw in &col_chunks {
                    let x_start = grid_w - right_off - cw;
                    let mut has_ink = false;
                    'scan: for py in 0..ch {
                        for px in 0..cw {
                            if dst[(y_off + py) * grid_w + (x_start + px)] != 0 {
                                has_ink = true;
                                break 'scan;
                            }
                        }
                    }
                    if has_ink {
                        let first_tile = (pixels.len() / Tiles::TILE) as u16;
                        for ty in 0..(ch / 8) {
                            for tx in 0..(cw / 8) {
                                for py in 0..8 {
                                    for px in 0..8 {
                                        let gy = y_off + ty * 8 + py;
                                        let gx = x_start + tx * 8 + px;
                                        pixels.push(dst[gy * grid_w + gx]);
                                    }
                                }
                            }
                        }
                        parts_out.push(SpritePart {
                            tile: first_tile,
                            x: (max_x - (right_off + cw) as i32) as i8,
                            y: (min_y + y_off as i32) as i8,
                            width: cw as u8,
                            height: ch as u8,
                            hflip: false,
                            vflip: false,
                            palette: 0,
                        });
                    }
                    right_off += cw;
                }
                y_off += ch;
            }
            if parts_out.is_empty() {
                pixels.resize(Tiles::TILE, 0);
                parts_out.push(SpritePart {
                    tile: 0,
                    x: (max_x - 8) as i8,
                    y: min_y as i8,
                    width: 8,
                    height: 8,
                    hflip: false,
                    vflip: false,
                    palette: 0,
                });
            }

            let t_idx = new_tilesets.len() as u16;
            let p_idx = new_part_lists.len() as u16;
            new_tilesets.push(Tiles { pixels });
            new_part_lists.push(parts_out);
            cache.insert(key, (t_idx, p_idx));
            frame.tileset = t_idx;
            frame.parts = p_idx;
        }
    }

    sheet.tilesets = new_tilesets;
    sheet.part_lists = new_part_lists;
}

/// Synthesize a clean 64x32 golden corner sun sprite sheet (`10-00`) anchored
/// at `(x = -32, y = 0)` + `(x = -64, y = 0)` matching EXE5DS `shl00.bin`'s top-right corner layout.
fn synthesize_sol_sun_sprite() -> SpriteSheet {
    // Two 4x4 tile (32x32) parts side by side: right part (tiles 0..16) holds the sun core near the
    // top-right corner, left part (tiles 16..32) extends soft diagonal rays inward.
    let mut tiles = Tiles { pixels: vec![0u8; 32 * Tiles::TILE] };
    let mut set_px = |x: usize, y: usize, color: u8| {
        if x < 64 && y < 32 {
            let (part_tile_base, lx) = if x >= 32 { (0usize, x - 32) } else { (16usize, x) };
            let tile_idx = part_tile_base + (y / 8) * 4 + (lx / 8);
            tiles.pixels[tile_idx * Tiles::TILE + (y % 8) * 8 + (lx % 8)] = color;
        }
    };
    let cx: i32 = 52;
    let cy: i32 = 10;
    for y in 0..32usize {
        for x in 0..64usize {
            let dx = x as i32 - cx;
            let dy = y as i32 - cy;
            let d2 = dx * dx + dy * dy;
            let color = if d2 <= 20 {
                5 // white-hot core
            } else if d2 <= 52 {
                4 // bright sun yellow
            } else if d2 <= 96 {
                3 // rich solar gold
            } else if d2 <= 148 {
                2 // warm orange corona
            } else if d2 <= 620
                && dx <= 8
                && dy >= -6
                && ((dx.abs() <= 1 && dy > 0)
                    || (dy.abs() <= 1 && dx < 0)
                    || (dx + dy).abs() <= 2
                    || (dx + 2 * dy).abs() <= 2
                    || (2 * dx + dy).abs() <= 2)
            {
                // Alternating soft rays extending down and left into the arena.
                if (x + y) % 2 == 0 || d2 <= 280 { 1 } else { 0 }
            } else {
                0
            };
            if color != 0 {
                set_px(x, y, color);
            }
        }
    }
    let pal_a: Palette = [
        0x0000,
        saito_assets::bgr555([0xE8, 0x80, 0x18]),
        saito_assets::bgr555([0xF8, 0xA8, 0x20]),
        saito_assets::bgr555([0xFF, 0xD0, 0x38]),
        saito_assets::bgr555([0xFF, 0xF0, 0x78]),
        saito_assets::bgr555([0xFF, 0xFF, 0xD8]),
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let pal_b: Palette = [
        0x0000,
        saito_assets::bgr555([0xF8, 0x98, 0x20]),
        saito_assets::bgr555([0xFF, 0xC0, 0x30]),
        saito_assets::bgr555([0xFF, 0xE0, 0x58]),
        saito_assets::bgr555([0xFF, 0xF8, 0xA0]),
        saito_assets::bgr555([0xFF, 0xFF, 0xF0]),
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let parts = vec![
        SpritePart {
            tile: 0,
            x: -32,
            y: 0,
            width: 32,
            height: 32,
            hflip: false,
            vflip: false,
            palette: 0,
        },
        SpritePart {
            tile: 16,
            x: -64,
            y: 0,
            width: 32,
            height: 32,
            hflip: false,
            vflip: false,
            palette: 0,
        },
    ];
    SpriteSheet {
        category: SOL_SUN_SPRITE.0,
        index: SOL_SUN_SPRITE.1,
        tilesets: vec![tiles],
        palette_sets: vec![vec![pal_a], vec![pal_b]],
        part_lists: vec![parts],
        animations: vec![vec![
            SpriteFrame { tileset: 0, palette_set: 0, parts: 0, duration: 15, flags: 0 },
            SpriteFrame { tileset: 0, palette_set: 1, parts: 0, duration: 15, flags: FRAME_LAST | FRAME_LOOP },
        ]],
    }
}

fn minimal_fallback_sprite(category: u8, index: u8) -> SpriteSheet {
    let tiles = Tiles { pixels: vec![1u8; Tiles::TILE] };
    let pal: Palette = [
        0x0000,
        saito_assets::bgr555([0xFF, 0xC8, 0x30]),
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    SpriteSheet {
        category,
        index,
        tilesets: vec![tiles],
        palette_sets: vec![vec![pal]],
        part_lists: vec![vec![SpritePart { tile: 0, x: -4, y: -4, width: 8, height: 8, ..Default::default() }]],
        animations: vec![vec![SpriteFrame { duration: 1, flags: FRAME_LAST, ..Default::default() }]],
    }
}

/// Synthesize GBA fallback EXE5DS sprites & emotion-window mugshots directly
/// from the already-extracted GBA EXE5 bundle.
pub fn apply_gba_fallback(graphics: &mut Bundle) {
    // 1. `solcross-megaman` (`00-0d`): clone GBA `megaman` (`00-00`) with solar palette remap.
    let solcross_sheet = match graphics.sprite(0x00, 0x00).cloned() {
        Some(mut sheet) => {
            sheet.category = SOLCROSS_MEGAMAN_SPRITE.0;
            sheet.index = SOLCROSS_MEGAMAN_SPRITE.1;
            for set in &mut sheet.palette_sets {
                for pal in set {
                    *pal = remap_solar_palette(*pal);
                }
            }
            sheet
        }
        None => minimal_fallback_sprite(SOLCROSS_MEGAMAN_SPRITE.0, SOLCROSS_MEGAMAN_SPRITE.1),
    };
    upsert_sprite(&mut graphics.sprites, solcross_sheet);

    // 2. `sol-sun` (`10-00`): dedicated synthesized corner solar icon.
    upsert_sprite(&mut graphics.sprites, synthesize_sol_sun_sprite());

    // 3. `buster-arm` (`0c-03`): ensure animation `0x0E` exists with zeroed part palette
    //    offsets (matching EXE5DS `pshl03.bin` anim `0x0E`) and palette slots `0x21` (normal)
    //    and `0x22` (no_charge). Without zeroing `part.palette`, cloning GBA anim `0x0D`
    //    (whose `parts[0].palette == 13`) causes `0x21 + 13 = 46` to index out of bounds and
    //    render as a solid black silhouette.
    if let Some(arm) = graphics.sprites.iter_mut().find(|s| (s.category, s.index) == BUSTER_ARM_SPRITE) {
        if arm.animations.len() <= SOLCROSS_BUSTER_ARM_ANIM {
            let src_anim_idx = arm.animations.len().saturating_sub(1);
            let template_anim = arm.animations.get(src_anim_idx).cloned().unwrap_or_default();
            let mut remapped_sets = std::collections::HashMap::<u16, u16>::new();
            let mut zeroed_parts = std::collections::HashMap::<u16, u16>::new();
            let mut sol_anim = template_anim.clone();
            for frame in &mut sol_anim {
                let new_ps = *remapped_sets.entry(frame.palette_set).or_insert_with(|| {
                    let mut cloned: Vec<Palette> = arm
                        .palette_sets
                        .get(frame.palette_set as usize)
                        .cloned()
                        .unwrap_or_default();
                    let base = cloned.first().copied().unwrap_or([0u16; 16]);
                    let sol_normal = remap_solar_palette(base);
                    let sol_dark = remap_danger_palette(base);
                    if cloned.len() <= 0x22 {
                        cloned.resize(0x23, sol_normal);
                    }
                    cloned[0x21] = sol_normal;
                    cloned[0x22] = sol_dark;
                    arm.palette_sets.push(cloned);
                    (arm.palette_sets.len() - 1) as u16
                });
                let new_parts = *zeroed_parts.entry(frame.parts).or_insert_with(|| {
                    let mut cloned_parts = arm
                        .part_lists
                        .get(frame.parts as usize)
                        .cloned()
                        .unwrap_or_default();
                    for part in &mut cloned_parts {
                        part.palette = 0;
                    }
                    arm.part_lists.push(cloned_parts);
                    (arm.part_lists.len() - 1) as u16
                });
                frame.palette_set = new_ps;
                frame.parts = new_parts;
            }
            while arm.animations.len() < SOLCROSS_BUSTER_ARM_ANIM {
                arm.animations.push(template_anim.clone());
            }
            arm.animations.push(sol_anim);
        }
    }

    // 4. Mugshots `0x27..=0x2F`:
    //    - `0x27..=0x2B`: SolCross (normal, angry, worried, full_synchro, dark)
    //      cloned from MegaMan `0x00..=0x04` with warm solar palette remap.
    //    - `0x2C..=0x2F`: Danger faces cloned from each variant's worried face
    //      (`0x02` MegaMan, `0x0D` Hub Gold, `0x24` Hub Colonel, `0x29` SolCross)
    //      with crimson/rose Danger palette remap.
    let get_mug = |idx: usize| -> (Tiles, Tiles, Palette) {
        let (face, pal) = graphics.hud.mugshots.get(idx).cloned().unwrap_or_default();
        let box_tiles = graphics.hud.mugshot_boxes.get(idx).cloned().unwrap_or_default();
        (face, box_tiles, pal)
    };
    let mut sol_entries: Vec<(Tiles, Tiles, Palette)> = Vec::with_capacity(DS_MUGSHOT_SLOTS);
    for base_idx in 0..5usize {
        let (face, box_tiles, pal) = get_mug(base_idx);
        sol_entries.push((face, box_tiles, remap_solar_palette(pal)));
    }
    // 0x2C: MegaMan Danger (from worried `0x02`)
    {
        let (face, box_tiles, pal) = get_mug(0x02);
        sol_entries.push((face, box_tiles, remap_danger_palette(pal)));
    }
    // 0x2D: BassCross Gold Danger (from worried `0x0D`)
    {
        let (face, box_tiles, pal) = get_mug(0x0d);
        sol_entries.push((face, box_tiles, remap_danger_palette(pal)));
    }
    // 0x2E: BassCross Silver / Colonel Danger (from worried `0x24`)
    {
        let (face, box_tiles, pal) = get_mug(0x24);
        sol_entries.push((face, box_tiles, remap_danger_palette(pal)));
    }
    // 0x2F: SolCross Danger (from synthesized SolCross worried `0x29` = `sol_entries[2]`)
    {
        let (face, box_tiles, pal) = sol_entries[2].clone();
        sol_entries.push((face, box_tiles, remap_danger_palette(pal)));
    }
    let arr: [(Tiles, Tiles, Palette); DS_MUGSHOT_SLOTS] = sol_entries.try_into().unwrap();
    ensure_mugshot_slots(graphics, arr);

    // 5. Team Navi Danger faces stay empty in GBA fallback (saito-render draws a
    //    red-tinted pulsing Danger palette over the normal Team Navi face).
    graphics.hud.navi_danger_mugshots.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_exe5ds_rom_path() -> Option<PathBuf> {
        std::env::var_os("SAITO_EXE5DS_ROM")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.exists())
    }

    fn sample_gba_exe5_bundle() -> Bundle {
        let mut b = Bundle::default();
        // MegaMan `00-00` with blue armor palette
        let blue_pal: Palette = [
            0x0000,
            saito_assets::bgr555([0x20, 0x50, 0xF0]),
            saito_assets::bgr555([0x40, 0x90, 0xFF]),
            saito_assets::bgr555([0xF8, 0xD0, 0x98]),
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        b.sprites.push(SpriteSheet {
            category: 0x00,
            index: 0x00,
            tilesets: vec![Tiles { pixels: vec![1; 4 * Tiles::TILE] }],
            palette_sets: vec![vec![blue_pal]],
            part_lists: vec![vec![SpritePart { tile: 0, x: -8, y: -16, width: 16, height: 16, ..Default::default() }]],
            animations: vec![vec![SpriteFrame { duration: 4, flags: FRAME_LAST, ..Default::default() }]],
        });
        // Buster arm `0c-03` with 14 animations (`0x00..=0x0D`); anim 0x0D mirrors real GBA
        // EXE5 by carrying a non-zero `part.palette` (13) on its part list.
        let arm_anims = (0..14)
            .map(|i| vec![SpriteFrame { tileset: 0, palette_set: 0, parts: if i == 13 { 1 } else { 0 }, duration: 2, flags: FRAME_LAST }])
            .collect();
        b.sprites.push(SpriteSheet {
            category: BUSTER_ARM_SPRITE.0,
            index: BUSTER_ARM_SPRITE.1,
            tilesets: vec![Tiles { pixels: vec![2; Tiles::TILE] }],
            palette_sets: vec![vec![blue_pal]],
            part_lists: vec![
                vec![SpritePart { tile: 0, x: 0, y: 0, width: 8, height: 8, palette: 0, ..Default::default() }],
                vec![SpritePart { tile: 0, x: 0, y: 0, width: 8, height: 8, palette: 13, ..Default::default() }],
            ],
            animations: arm_anims,
        });
        // 39 GBA mugshots (`0x00..=0x26`) + boxes
        for i in 0..GBA_EXE5_MUGSHOT_COUNT {
            let mut pal = blue_pal;
            pal[4] = saito_assets::bgr555([(i as u8 * 6).min(248), 0x60, 0xD0]);
            b.hud.mugshots.push((Tiles { pixels: vec![(i % 15 + 1) as u8; 8 * Tiles::TILE] }, pal));
            b.hud.mugshot_boxes.push(Tiles { pixels: vec![(i % 15 + 1) as u8; 4 * Tiles::TILE] });
        }
        b
    }

    #[test]
    fn header_validation_checks_code_and_table_bounds() {
        let mut rom = vec![0u8; 0x1000];
        // Missing game code -> rejected
        assert!(NitroFs::parse(&rom).is_none());
        // Wrong game code -> rejected
        rom[0x0C..0x10].copy_from_slice(b"BRBE");
        rom[0x40..0x44].copy_from_slice(&0x200u32.to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&0x100u32.to_le_bytes());
        rom[0x48..0x4C].copy_from_slice(&0x300u32.to_le_bytes());
        rom[0x4C..0x50].copy_from_slice(&0x100u32.to_le_bytes());
        assert!(NitroFs::parse(&rom).is_none());
        // Valid game codes A5TJ / A5TE / A5TP -> accepted
        for code in VALID_GAME_CODES {
            rom[0x0C..0x10].copy_from_slice(code);
            assert!(NitroFs::parse(&rom).is_some(), "expected {code:?} to parse");
        }
        // Out-of-bounds FAT -> rejected
        rom[0x4C..0x50].copy_from_slice(&0x2000u32.to_le_bytes());
        assert!(NitroFs::parse(&rom).is_none());
    }

    #[test]
    fn gba_fallback_synthesizes_all_solcross_and_danger_assets() {
        let mut bundle = sample_gba_exe5_bundle();
        let (ds_sound, ds_voices, warnings) = apply_exe5_ds_assets_from_path(&mut bundle, None);
        assert!(ds_sound.is_none(), "GBA fallback should not provide DS sound bank");
        assert!(ds_voices.is_none(), "GBA fallback should not provide DS voice bank");
        assert!(warnings.is_empty(), "silent fallback should not warn: {warnings:?}");

        // Sprites: `solcross-megaman` (`00-0d`), `sol-sun` (`10-00`), `buster-arm` (`0c-03`) anim `0x0E`
        let sol = bundle.sprite(0x00, 0x0d).expect("solcross-megaman synthesized");
        let base = bundle.sprite(0x00, 0x00).unwrap();
        assert_eq!(sol.animations.len(), base.animations.len());
        assert_ne!(sol.palette_sets[0][0], base.palette_sets[0][0], "SolCross palette should differ from base MegaMan");

        let sun = bundle.sprite(0x10, 0x00).expect("sol-sun synthesized");
        assert_eq!(sun.animations.len(), 1);
        assert!(!sun.animations[0].is_empty());
        assert!(sun.tilesets[0].pixels.iter().any(|&p| p != 0));

        let arm = bundle.sprite(0x0c, 0x03).expect("buster-arm present");
        assert_eq!(arm.animations.len(), 15, "buster-arm must have anim 0x0E");
        assert!(!arm.animations[SOLCROSS_BUSTER_ARM_ANIM].is_empty());
        let sol_arm_frame = arm.animations[SOLCROSS_BUSTER_ARM_ANIM][0];
        let sol_arm_ps = sol_arm_frame.palette_set as usize;
        let sol_arm_first_pal = arm.part_lists[sol_arm_frame.parts as usize][0].palette as usize;
        assert_eq!(sol_arm_first_pal, 0, "SolCross buster-arm anim 0x0E must zero part.palette so 0x21/0x22 stay in bounds");
        assert!(arm.palette_sets[sol_arm_ps].len() > 0x22 + sol_arm_first_pal, "buster-arm must have SolCross palettes 0x21/0x22 in bounds");
        assert_ne!(arm.palette_sets[sol_arm_ps][0x21 + sol_arm_first_pal], [0u16; 16]);
        assert_ne!(arm.palette_sets[sol_arm_ps][0x21], arm.palette_sets[0][0]);
        assert_ne!(arm.palette_sets[sol_arm_ps][0x22], arm.palette_sets[sol_arm_ps][0x21]);
        // Template anim 0x0D must keep its original non-zero part.palette untouched.
        let hub_arm_parts = arm.animations[13][0].parts as usize;
        assert_eq!(arm.part_lists[hub_arm_parts][0].palette, 13);

        // Mugshots `0x27..=0x2F` and boxes
        assert_eq!(bundle.hud.mugshots.len(), 0x30);
        assert_eq!(bundle.hud.mugshot_boxes.len(), 0x30);
        for slot in 0x27..=0x2Fusize {
            let (ref face, pal) = bundle.hud.mugshots[slot];
            assert_eq!(face.len(), 8, "slot {slot:#x} face tiles");
            assert_eq!(bundle.hud.mugshot_boxes[slot].len(), 4, "slot {slot:#x} box tiles");
            assert!(pal.iter().any(|&c| c != 0), "slot {slot:#x} palette non-empty");
        }
        assert_ne!(bundle.hud.mugshots[0x27].1, bundle.hud.mugshots[0x00].1, "SolCross face remapped");
        assert_ne!(bundle.hud.mugshots[0x2c].1, bundle.hud.mugshots[0x02].1, "Danger face remapped");
        assert!(bundle.hud.navi_danger_mugshots.is_empty(), "GBA fallback leaves navi_danger_mugshots empty");
    }

    #[test]
    fn extracts_real_exe5ds_rom_assets_when_available() {
        let Some(rom_path) = env_exe5ds_rom_path() else {
            return;
        };
        let rom_path = rom_path.as_path();
        assert!(is_exe5ds_rom(rom_path), "expected {} to validate as EXE5DS", rom_path.display());
        assert!(exe5ds_rom_region(rom_path).is_some(), "expected recognized EXE5DS region for {}", rom_path.display());
        assert_eq!(Exe5DsRegion::from_game_code(b"A5TJ").map(Exe5DsRegion::voice_tag), Some("JP"));
        assert_eq!(Exe5DsRegion::from_game_code(b"A5TE").map(Exe5DsRegion::voice_tag), Some("EN"));
        assert_eq!(Exe5DsRegion::from_game_code(b"A5TP").map(Exe5DsRegion::voice_tag), Some("EN"));
        assert_eq!(Exe5DsRegion::from_game_code(b"XXXX"), None);

        let mut bundle = sample_gba_exe5_bundle();
        let (ds_sound, ds_voices, warnings) = apply_exe5_ds_assets_from_path(&mut bundle, Some(rom_path));
        assert!(warnings.is_empty(), "real ROM extraction should produce no warnings: {warnings:?}");
        let ds_sound = ds_sound.expect("real EXE5DS ROM must yield SDAT battle music bank");
        for &(key, seq_id, _) in EXE5DS_BATTLE_THEMES {
            assert!(ds_sound.song(sdat::SongId(seq_id)).is_some(), "missing DS battle theme {key} (SEQ {seq_id})");
        }
        let is_jp = exe5ds_rom_region(rom_path) == Some(Exe5DsRegion::Jp);
        assert_eq!(
            ds_sound.streams.contains_key(&EXE5DS_BE_SOMEWHERE_SLOT),
            is_jp,
            "Be Somewhere STRM[0] must be populated iff EXE5DS ROM is JP (A5TJ)"
        );
        assert_eq!(
            ds_sound.streams.contains_key(&EXE5DS_OPENING_STREAM_SLOT),
            !is_jp,
            "US/EU Opening STRM[0] must be populated iff EXE5DS ROM is US/EU (A5TE/A5TP)"
        );
        let ds_voices = ds_voices.expect("real EXE5DS ROM must yield SSAR battle voice bank");
        assert!(ds_voices.len() > 200, "expected >200 DS voice clips, got {}", ds_voices.len());
        assert!(ds_voices.clip(0x27F).is_some(), "missing MegaMan attack cry");
        assert!(ds_voices.clip(0x2E3).is_some(), "missing ProtoMan attack cry");
        assert!(ds_voices.clip(0x347).is_some(), "missing Colonel attack cry");

        // pl0d.bin -> 00-0d (17 anims)
        let sol = bundle.sprite(0x00, 0x0d).expect("DS solcross-megaman");
        assert_eq!(sol.animations.len(), 17);
        assert!(!sol.tilesets.is_empty());

        // pshl03.bin -> 0c-03 (15 anims, anim 0x0E is SolCross)
        let arm = bundle.sprite(0x0c, 0x03).expect("DS buster-arm");
        assert_eq!(arm.animations.len(), 15);
        assert!(!arm.animations[SOLCROSS_BUSTER_ARM_ANIM].is_empty());

        // shl00.bin -> 10-00 (1 anim, 30 frames, scaled to 70% = 78x50 inside [-80..0, 0..56])
        let sun = bundle.sprite(0x10, 0x00).expect("DS sol-sun");
        assert_eq!(sun.animations.len(), 1);
        assert_eq!(sun.animations[0].len(), 30);
        for parts in &sun.part_lists {
            assert!(!parts.is_empty());
            for p in parts {
                assert!(p.x >= -80 && p.x as i32 + p.width as i32 <= 0, "scaled sun x out of [-80, 0]: {p:?}");
                assert!(p.y >= 0 && p.y as i32 + p.height as i32 <= 56, "scaled sun y out of [0, 56]: {p:?}");
            }
        }

        // Mugshots 0x27..=0x2F (including Colonel BassCross Danger 0x2e using non-zero pal 23!)
        assert_eq!(bundle.hud.mugshots.len(), 0x30);
        assert_eq!(bundle.hud.mugshot_boxes.len(), 0x30);
        for slot in 0x27..=0x2Fusize {
            let (ref face, pal) = bundle.hud.mugshots[slot];
            assert_eq!(face.len(), 8, "DS mugshot {slot:#x} should be 4x2 tiles");
            assert!(face.pixels.iter().any(|&p| p != 0), "DS mugshot {slot:#x} should have pixels");
            assert_eq!(bundle.hud.mugshot_boxes[slot].len(), 4, "DS mugshot box {slot:#x} should be 2x2 tiles");
            assert!(pal.iter().any(|&c| c != 0), "DS mugshot {slot:#x} palette must not be all black");
        }

        // All 12 Team Navi Danger faces from kokoro_navi.bin
        assert_eq!(bundle.hud.navi_danger_mugshots.len(), TEAM_NAVI_COUNT);
        for (i, entry) in bundle.hud.navi_danger_mugshots.iter().enumerate() {
            let d = entry.as_ref().unwrap_or_else(|| panic!("missing DS danger face for team navi {i}"));
            assert_eq!(d.tiles.len(), 8);
            assert_eq!(d.box_tiles.len(), 4);
            assert!(d.tiles.pixels.iter().any(|&p| p != 0));
            assert!(d.palette.iter().any(|&c| c != 0));
        }
    }

    #[test]
    fn rom_path_setter_and_getter_roundtrip() {
        let prev = exe5ds_rom_path();
        let test_path = PathBuf::from("/tmp/nonexistent-exe5ds-test.nds");
        set_exe5ds_rom_path(Some(test_path.clone()));
        assert_eq!(exe5ds_rom_path(), Some(test_path));
        set_exe5ds_rom_path(None);
        // Restore previous state if any.
        if let Some(p) = prev {
            if std::env::var_os("SAITO_EXE5DS_ROM").as_deref() != Some(p.as_os_str()) {
                set_exe5ds_rom_path(Some(p));
            }
        }
    }

    #[test]
    fn scale_sol_sun_sprite_downscales_to_70_percent_flush_top_right() {
        // Synthetic 112x72 top-right sun sprite: solid fill in [-112, 0) x [0, 72)
        let mut tiles = Tiles { pixels: vec![3u8; 16 * Tiles::TILE] };
        // Mark the very top-right pixel with color 5 so we can verify top-right alignment.
        tiles.pixels[7] = 5;
        let parts = vec![
            SpritePart { tile: 0, x: -32, y: 0, width: 32, height: 32, hflip: false, vflip: false, palette: 0 },
            SpritePart { tile: 0, x: -112, y: 0, width: 32, height: 32, hflip: false, vflip: false, palette: 0 },
            SpritePart { tile: 0, x: -32, y: 40, width: 32, height: 32, hflip: false, vflip: false, palette: 0 },
        ];
        let mut sheet = SpriteSheet {
            category: SOL_SUN_SPRITE.0,
            index: SOL_SUN_SPRITE.1,
            tilesets: vec![tiles],
            palette_sets: vec![vec![[0x7FFF; 16]]],
            part_lists: vec![parts],
            animations: vec![vec![SpriteFrame {
                tileset: 0,
                palette_set: 0,
                parts: 0,
                duration: 10,
                flags: FRAME_LAST | FRAME_LOOP,
            }]],
        };
        scale_sol_sun_sprite(&mut sheet, 7, 10);
        assert_eq!(sheet.animations[0].len(), 1);
        assert_eq!(sheet.animations[0][0].duration, 10);
        let scaled_parts = &sheet.part_lists[sheet.animations[0][0].parts as usize];
        let scaled_tiles = &sheet.tilesets[sheet.animations[0][0].tileset as usize];
        // Reconstruct pixel bounding box of non-zero ink
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for p in scaled_parts {
            assert!(p.x >= -80 && p.x as i32 + p.width as i32 <= 0);
            assert!(p.y >= 0 && p.y as i32 + p.height as i32 <= 56);
            let tw = (p.width / 8) as usize;
            for py in 0..p.height as usize {
                for px in 0..p.width as usize {
                    let ti = p.tile as usize + (py / 8) * tw + (px / 8);
                    let ci = scaled_tiles.get(ti).unwrap()[(py % 8) * 8 + (px % 8)];
                    if ci != 0 {
                        let gx = p.x as i32 + px as i32;
                        let gy = p.y as i32 + py as i32;
                        min_x = min_x.min(gx);
                        max_x = max_x.max(gx + 1);
                        min_y = min_y.min(gy);
                        max_y = max_y.max(gy + 1);
                    }
                }
            }
        }
        assert_eq!((min_x, max_x), (-78, 0), "70% of 112px wide must sit flush in [-78, 0)");
        assert_eq!((min_y, max_y), (0, 50), "70% of 72px tall must sit flush in [0, 50)");
    }
}
