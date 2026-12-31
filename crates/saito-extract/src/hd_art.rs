//! On-demand index into Battle Network Legacy Collection Vol. 2's `launcher/data/vol2.dat`
//! for official high-resolution chip artwork (512×551 PNGs, cropped to 512×432 at decode time).
//!
//! `vol2.dat` begins with a little-endian `u32` entry count followed by `count` 12-byte records
//! `(crc32_hash: u32, offset: u32, size: u32)`. Each chip artwork entry's filename ends in
//! `"{rom_chip_id:03}.png"`; because IEEE CRC32 is affine-linear over XOR, any chip ID's hash is
//! derived directly from the game's `000.png` base hash:
//! `base ^ crc32(b"000.png") ^ crc32(format!("{id:03}.png").as_bytes())`.

use saito_assets::{HdChipArtIndex, HdCrossArt, HdCrossSheet};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Dimensions (pixels) of each EXE6 Legacy Collection HD Cross-selection bar inside `cross_*.pak`.
pub const HD_CROSS_BAR_WIDTH: u32 = 288;
pub const HD_CROSS_BAR_HEIGHT: u32 = 64;

const CROSS_PAK_HEADER_LEN: usize = 0x20010;
const CROSS_PAK_SHEET_SIDE: usize = 640;
const CROSS_PAK_MIN_LEN: usize = CROSS_PAK_HEADER_LEN + CROSS_PAK_SHEET_SIDE * CROSS_PAK_SHEET_SIDE * 4;

const CROSS_VERSIONS: [(&str, &str, &str); 2] = [
    ("gregar", "exe6.dat", "exe6"),
    ("falzar", "exe6f.dat", "exe6f"),
];
const CROSS_LANGS: [(&str, &str); 3] = [
    ("en", "en"),
    ("ja", "jp"),
    ("zh-Hans", "cs"),
];

/// Parse an EXE6 Legacy Collection `cross_*.pak` (640×640 BGRA8 at offset `0x20010`) into 15
/// `288×64` RGBA8 bars (`state * 5 + number`: 0 = selected (color), 1 = unselected (grey), 2 = marked/used (cyan)).
pub fn parse_cross_pak(pak: &[u8]) -> Option<HdCrossSheet> {
    if pak.len() < CROSS_PAK_MIN_LEN {
        return None;
    }
    let px = &pak[CROSS_PAK_HEADER_LEN..CROSS_PAK_MIN_LEN];
    let bw = HD_CROSS_BAR_WIDTH as usize;
    let bh = HD_CROSS_BAR_HEIGHT as usize;
    let mut bars: Vec<Vec<u8>> = Vec::with_capacity(15);
    for state in 0..3usize {
        for num in 0..5usize {
            let (ox, oy) = match state {
                0 => (0, 70 * num),
                1 => (330, 70 * num),
                _ if num < 4 => (0, 350 + 70 * num),
                _ => (330, 350),
            };
            let mut rgba = Vec::with_capacity(bw * bh * 4);
            for y in 0..bh {
                let row = (oy + y) * CROSS_PAK_SHEET_SIDE + ox;
                let slice = &px[row * 4..(row + bw) * 4];
                for bgra in slice.chunks_exact(4) {
                    rgba.extend_from_slice(&[bgra[2], bgra[1], bgra[0], bgra[3]]);
                }
            }
            bars.push(rgba);
        }
    }
    let arr: [Vec<u8>; 15] = bars.try_into().ok()?;
    Some(HdCrossSheet { bars: std::sync::Arc::new(arr) })
}

fn cross_copy_name(version: &str, lang: &str) -> String {
    format!("cross_{version}_{lang}.zip")
}

fn pack_cross_entry_raw(zip: &mut zip::ZipArchive<impl Read + Seek>, entry_name: &str) -> Option<Vec<u8>> {
    let idx = zip.index_for_name(entry_name)?;
    let entry = zip.by_index_raw(idx).ok()?;
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    out.raw_copy_file_rename(entry, "cross.pak").ok()?;
    out.finish().ok().map(std::io::Cursor::into_inner)
}

/// Extract and stow EXE6 `cross_*.pak` sheets from a single Legacy Collection archive
/// (`exe6.dat` or `exe6f.dat`, regardless of file name) into `dst_dir` as `cross_*.zip`.
/// Returns the number of sheets stowed, or an error if the archive contains none.
pub fn stow_cross_archive(archive_path: &Path, dst_dir: &Path) -> std::io::Result<usize> {
    let file = saito_files::File::open(archive_path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let mut stowed = 0usize;
    for (version, _, prefix) in CROSS_VERSIONS {
        for (lang, pak_lang) in CROSS_LANGS {
            let entry_name = format!("{prefix}/data/ui/cross_{pak_lang}.pak");
            let Some(bytes) = pack_cross_entry_raw(&mut zip, &entry_name) else { continue };
            saito_files::stow(&dst_dir.join(cross_copy_name(version, lang)), bytes)?;
            stowed += 1;
        }
    }
    if stowed == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "archive contains no EXE6 cross selection sheets",
        ));
    }
    Ok(stowed)
}

/// Stow compacted single-entry zips of EXE6's `cross_*.pak` sheets alongside ROM copies on mobile/web
/// (~150 KB each, <1 MB total) using raw zip entry copy with no recompression. Searches every volume
/// data directory represented in `install` (so Vol. 1 ordered before Vol. 2 still finds `exe6*.dat`).
pub(crate) fn stow_cross_sheets(install: &crate::Install, dst_dir: &Path) {
    for data_dir in install.data_dirs() {
        for (_, archive_name, _) in CROSS_VERSIONS {
            let _ = stow_cross_archive(&data_dir.join(archive_name), dst_dir);
        }
    }
}

/// Compacted single-entry `cross_*.zip` copies available from `roms`, for Nearby Transfer (`saito-nearby`).
pub fn cross_copies(roms: &crate::RomSource) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    match roms {
        crate::RomSource::Collection(install) => {
            for data_dir in install.data_dirs() {
                for (version, archive_name, prefix) in CROSS_VERSIONS {
                    let archive_path = data_dir.join(archive_name);
                    let Ok(file) = saito_files::File::open(&archive_path) else { continue };
                    let Ok(mut zip) = zip::ZipArchive::new(file) else { continue };
                    for (lang, pak_lang) in CROSS_LANGS {
                        let name = cross_copy_name(version, lang);
                        if seen.contains(&name) {
                            continue;
                        }
                        let entry_name = format!("{prefix}/data/ui/cross_{pak_lang}.pak");
                        if let Some(bytes) = pack_cross_entry_raw(&mut zip, &entry_name) {
                            seen.insert(name.clone());
                            out.push((name, bytes));
                        }
                    }
                }
            }
        }
        crate::RomSource::Copies(dir) => {
            for (version, _, _) in CROSS_VERSIONS {
                for (lang, _) in CROSS_LANGS {
                    let name = cross_copy_name(version, lang);
                    let path = dir.join(&name);
                    if !saito_files::is_file(&path) && !saito_files::stowed(dir).contains(&path) {
                        continue;
                    }
                    if saito_files::fetch(std::slice::from_ref(&path)).is_err() {
                        continue;
                    }
                    if let Ok(bytes) = saito_files::read(&path) {
                        out.push((name, bytes));
                    }
                }
            }
        }
        crate::RomSource::WithFiles { base, .. } => return cross_copies(base),
        crate::RomSource::Files(_) => {}
    }
    out
}

/// Validate a `cross_*.zip` copy received over Nearby Transfer before stowing it.
pub fn is_valid_cross_copy(name: &str, bytes: &[u8]) -> bool {
    let known = CROSS_VERSIONS
        .iter()
        .any(|(version, _, _)| CROSS_LANGS.iter().any(|(lang, _)| name == cross_copy_name(version, lang)));
    if !known {
        return false;
    }
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return false };
    if zip.len() != 1 {
        return false;
    }
    let Ok(mut entry) = zip.by_index(0) else { return false };
    if entry.name() != "cross.pak" {
        return false;
    }
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf).is_ok() && parse_cross_pak(&buf).is_some()
}

fn dir_has_cross_version(dir: &Path, version: &str) -> bool {
    let stowed = saito_files::stowed(dir);
    CROSS_LANGS.iter().any(|(lang, _)| {
        let p = dir.join(cross_copy_name(version, lang));
        saito_files::is_file(&p) || stowed.contains(&p)
    })
}

/// Whether EXE6 HD Cross-selection sheets for both Gregar and Falzar are available (either from
/// a Legacy Collection install or stowed `cross_*.zip` copies in `copies_dir`).
pub fn has_cross_sheets(roms: Option<&crate::RomSource>, copies_dir: &Path) -> bool {
    if let Some(crate::RomSource::WithFiles { base, .. }) = roms {
        return has_cross_sheets(Some(base), copies_dir);
    }
    CROSS_VERSIONS.iter().all(|(version, archive_name, _)| {
        let in_source = match roms {
            Some(crate::RomSource::Collection(install)) => install.data_dirs().iter().any(|d| saito_files::is_file(&d.join(archive_name))),
            Some(crate::RomSource::Copies(dir)) => dir_has_cross_version(dir, version),
            _ => false,
        };
        in_source || dir_has_cross_version(copies_dir, version)
    })
}

fn load_cross_sheets_from_dir(dir: &Path, sheets: &mut BTreeMap<(String, String), HdCrossSheet>) {
    let stowed = saito_files::stowed(dir);
    for (version, _, _) in CROSS_VERSIONS {
        for (lang, _) in CROSS_LANGS {
            let key = (version.to_string(), lang.to_string());
            if sheets.contains_key(&key) {
                continue;
            }
            let path = dir.join(cross_copy_name(version, lang));
            if !saito_files::is_file(&path) && !stowed.contains(&path) {
                continue;
            }
            if saito_files::fetch(std::slice::from_ref(&path)).is_err() {
                continue;
            }
            let Ok(file) = saito_files::File::open(&path) else { continue };
            let Ok(mut zip) = zip::ZipArchive::new(file) else { continue };
            let Ok(mut entry) = zip.by_index(0) else { continue };
            let mut buf = Vec::with_capacity(entry.size() as usize);
            if entry.read_to_end(&mut buf).is_ok()
                && let Some(sheet) = parse_cross_pak(&buf)
            {
                sheets.insert(key, sheet);
            }
        }
    }
}

/// Extract EXE6 Legacy Collection HD Cross-selection bars from `roms` (either `exe6.dat`/`exe6f.dat`
/// in a Collection install, or stowed `cross_*.zip` copies alongside `RomSource::Copies`).
pub fn extract_cross_art(roms: &crate::RomSource) -> Option<HdCrossArt> {
    extract_cross_art_with_fallback(roms, None)
}

/// Like [`extract_cross_art`], also loading any stowed `cross_*.zip` sheets from `fallback_dir`
/// (e.g. when ROMs were imported as standalone `.gba` files or before HD cross sheets were stowed).
pub fn extract_cross_art_with_fallback(roms: &crate::RomSource, fallback_dir: Option<&Path>) -> Option<HdCrossArt> {
    let mut sheets = BTreeMap::new();
    match roms {
        crate::RomSource::Collection(install) => {
            for data_dir in install.data_dirs() {
                for (version, archive_name, prefix) in CROSS_VERSIONS {
                    let archive_path = data_dir.join(archive_name);
                    let Ok(file) = saito_files::File::open(&archive_path) else { continue };
                    let Ok(mut zip) = zip::ZipArchive::new(file) else { continue };
                    for (lang, pak_lang) in CROSS_LANGS {
                        let key = (version.to_string(), lang.to_string());
                        if sheets.contains_key(&key) {
                            continue;
                        }
                        let entry_name = format!("{prefix}/data/ui/cross_{pak_lang}.pak");
                        let Ok(mut entry) = zip.by_name(&entry_name) else { continue };
                        let mut buf = Vec::with_capacity(entry.size() as usize);
                        if entry.read_to_end(&mut buf).is_ok()
                            && let Some(sheet) = parse_cross_pak(&buf)
                        {
                            sheets.insert(key, sheet);
                        }
                    }
                }
            }
        }
        crate::RomSource::Copies(dir) => load_cross_sheets_from_dir(dir, &mut sheets),
        crate::RomSource::WithFiles { base, .. } => return extract_cross_art_with_fallback(base, fallback_dir),
        crate::RomSource::Files(_) => {}
    }
    if let Some(dir) = fallback_dir {
        load_cross_sheets_from_dir(dir, &mut sheets);
    }
    if sheets.is_empty() {
        return None;
    }
    Some(HdCrossArt { sheets, lang: saito_assets::BASE_LANGUAGE.to_string() })
}

/// File name of the Legacy Collection Vol. 1 art archive (both the original `launcher/data/vol1.dat`
/// and the compacted chip-only copy stowed on phones/browsers).
pub const VOL1_FILE: &str = "vol1.dat";

/// File name of the Legacy Collection Vol. 2 art archive (both the original `launcher/data/vol2.dat`
/// and the compacted chip-only copy stowed on phones/browsers).
pub const VOL2_FILE: &str = "vol2.dat";

/// Games shipped in Battle Network Legacy Collection Vol. 1 (`vol1.dat`).
const VOL1_GAMES: [&str; 3] = ["exe1", "exe2", "exe3"];
/// Games shipped in Battle Network Legacy Collection Vol. 2 (`vol2.dat`).
const VOL2_GAMES: [&str; 3] = ["exe4", "exe5", "exe6"];

/// ROM ID, expected local chip key, gallery picture key, and full-size 1920×1080 gallery page in this volume.
#[derive(Clone, Copy)]
struct GalleryCard {
    rom_id: u16,
    chip_key: &'static str,
    art_key: &'static str,
    hash: u32,
}

impl GalleryCard {
    const fn chip(rom_id: u16, key: &'static str, hash: u32) -> Self {
        Self { rom_id, chip_key: key, art_key: key, hash }
    }

    const fn versioned(rom_id: u16, chip_key: &'static str, art_key: &'static str, hash: u32) -> Self {
        Self { rom_id, chip_key, art_key, hash }
    }
}

const EXE1_GALLERY: &[GalleryCard] = &[GalleryCard::chip(0x0c7, "bass", 0x5fe3_6dd8)];
const EXE3_GALLERY: &[GalleryCard] = &[
    GalleryCard::chip(0x110, "punk", 0x078f_d419),
    GalleryCard::chip(0x138, "bassgs", 0x402f_aec9),
];
const EXE4_GALLERY: &[GalleryCard] = &[
    GalleryCard::chip(0x137, "duo", 0x6914_bb4a),      // 134-C002
    GalleryCard::chip(0x138, "prixpowr", 0x2eb4_c19a), // 134-C001
];
const EXE5_GALLERY: &[GalleryCard] = &[
    GalleryCard::chip(0x137, "leadraid", 0xef3a_1e5a),
    GalleryCard::chip(0x138, "chaoslrd", 0xa89a_648a),
];
const EXE6_GALLERY: &[GalleryCard] = &[
    GalleryCard::versioned(0x13f, "beastout", "beastout-gregar", 0x26b0_f025),
    GalleryCard::versioned(0x13f, "beastout", "beastout-falzar", 0x55a4_244b),
];
/// Upper bound (inclusive) on ROM chip IDs to scan when compacting `vol1.dat` / `vol2.dat`.
const MAX_ROM_CHIP_ID: u16 = 512;

/// Older compact archives omit the gallery pages. Keep reimport available
/// for the affected game without opening the archive on the settings thread.
pub fn missing_gallery_art(game: &str, index: Option<&HdChipArtIndex>) -> bool {
    gallery_cards(game).iter().any(|card| {
        index.is_none_or(|i| !i.gallery_pictures.contains_key(card.art_key) && !i.entries.contains_key(card.art_key))
    })
}

/// Legacy Collection volume (`vol1.dat` or `vol2.dat`) that ships `game`'s own ROMs
/// (`None` for standalone titles not included in the Legacy Collection, such as DS OSS).
pub fn collection_vol_for_game(game: &str) -> Option<&'static str> {
    if VOL1_GAMES.contains(&game) {
        Some(VOL1_FILE)
    } else if VOL2_GAMES.contains(&game) {
        Some(VOL2_FILE)
    } else {
        None
    }
}

/// Archive filename (`vol1.dat` or `vol2.dat`) that holds HD chip artwork for `game`,
/// including games whose ROM chip IDs reuse a Legacy Collection title's artwork (e.g. DS OSS
/// sharing EXE1's `vol1.dat` chip artwork).
pub fn vol_file_for_game(game: &str) -> Option<&'static str> {
    art_table(game).map(|table| table.volume)
}

const EXE1_BASE_HASH: u32 = 0xdf7e_f9a9;
const EXE2_BASE_HASH: u32 = 0xe6f3_c56c;
const EXE3_BASE_HASH: u32 = 0xf188_d12f;
const EXE4_BASE_HASH: u32 = 0x95e9_bce6;
const EXE5_BASE_HASH: u32 = 0x8292_a8a5;
const EXE6_BASE_HASH: u32 = 0xbb1f_9460;

/// Known `000.png` ("NO DATA") CRC32 base hashes inside Legacy Collection `vol1.dat` and `vol2.dat`,
/// paired with the volume archive that holds them. OSS shares EXE1's ROM chip IDs for all 175
/// Legacy Collection Vol. 1 chips; its DS-only chips occupy IDs absent from `vol1.dat` and fall
/// back cleanly to DS pixel art.
struct ArtTable {
    volume: &'static str,
    base: u32,
    gallery: &'static [GalleryCard],
}

fn art_table(game: &str) -> Option<ArtTable> {
    let (volume, base, gallery): (_, _, &[GalleryCard]) = match game {
        "exe1" | "oss" => (VOL1_FILE, EXE1_BASE_HASH, EXE1_GALLERY),
        "exe2" => (VOL1_FILE, EXE2_BASE_HASH, &[]),
        "exe3" => (VOL1_FILE, EXE3_BASE_HASH, EXE3_GALLERY),
        "exe4" | "exe45" => (VOL2_FILE, EXE4_BASE_HASH, EXE4_GALLERY),
        "exe5" => (VOL2_FILE, EXE5_BASE_HASH, EXE5_GALLERY),
        "exe6" => (VOL2_FILE, EXE6_BASE_HASH, EXE6_GALLERY),
        _ => return None,
    };
    // Standalone titles reuse native chip IDs but have no Collection gallery.
    let gallery = if collection_vol_for_game(game).is_some() { gallery } else { &[] };
    Some(ArtTable { volume, base, gallery })
}

fn gallery_cards(game: &str) -> &'static [GalleryCard] {
    art_table(game).map_or(&[], |table| table.gallery)
}

fn base_hash(game: &str) -> Option<u32> {
    art_table(game).map(|table| table.base)
}

/// These missing illustrations have pixel-identical GBA pictures in EXE6.
/// Match both the source table's ID and key: IDs move between games, and
/// some chips with the same name (e.g. Bass) use different illustrations.
fn shared_picture_hash(base: u32, rom_id: u16, local: &str) -> Option<u32> {
    let exe6_id = match (base, rom_id, local) {
        (EXE4_BASE_HASH | EXE5_BASE_HASH, 0x12e, "deltaray") => 0x12f,
        (EXE5_BASE_HASH, 0x130, "metrknuk") => 0x133,
        (EXE5_BASE_HASH, 0x134, "bighook") => 0x12e,
        (EXE5_BASE_HASH, 0x135, "crossdiv") => 0x134,
        (EXE5_BASE_HASH, 0x17e, "whicapsl") => 0x0b8,
        _ => return None,
    };
    Some(chip_hash_from_base(EXE6_BASE_HASH, exe6_id))
}

/// Set of all chip artwork hashes for `games` (IDs `1..=512`).
fn chip_hashes_for(games: &[&str]) -> HashSet<u32> {
    let mut set = HashSet::with_capacity(games.len() * MAX_ROM_CHIP_ID as usize);
    for &game in games {
        for id in 1..=MAX_ROM_CHIP_ID {
            if let Some(h) = chip_hash(game, id) {
                set.insert(h);
            }
        }
    }
    set
}

/// Check whether `path` is a readable `vol1.dat` archive containing at least one Vol. 1 chip entry.
pub fn is_valid_vol1(path: &Path) -> bool {
    is_valid_vol(path, &VOL1_GAMES)
}

/// Check whether `path` is a readable `vol2.dat` archive containing at least one Vol. 2 chip entry.
pub fn is_valid_vol2(path: &Path) -> bool {
    is_valid_vol(path, &VOL2_GAMES)
}

/// Check whether `bytes` is a complete, valid `vol1.dat` archive (e.g. received over Nearby Transfer).
pub fn is_valid_vol1_bytes(bytes: &[u8]) -> bool {
    is_valid_vol_bytes(bytes, &VOL1_GAMES)
}

/// Check whether `bytes` is a complete, valid `vol2.dat` archive (e.g. received over Nearby Transfer).
pub fn is_valid_vol2_bytes(bytes: &[u8]) -> bool {
    is_valid_vol_bytes(bytes, &VOL2_GAMES)
}

/// Validate a `vol1.dat` or `vol2.dat` file received over Nearby Transfer by filename and payload.
pub fn is_valid_vol_copy(name: &str, bytes: &[u8]) -> bool {
    match name {
        VOL1_FILE => is_valid_vol1_bytes(bytes),
        VOL2_FILE => is_valid_vol2_bytes(bytes),
        _ => false,
    }
}

fn is_valid_vol(path: &Path, games: &[&str]) -> bool {
    let Ok(file) = saito_files::File::open(path) else { return false };
    let Ok(table) = read_table(file) else { return false };
    let wanted = chip_hashes_for(games);
    table.keys().any(|h| wanted.contains(h))
}

fn is_valid_vol_bytes(bytes: &[u8], games: &[&str]) -> bool {
    let Ok(table) = read_table(std::io::Cursor::new(bytes)) else { return false };
    let len = bytes.len() as u64;
    if table.values().any(|&(off, sz)| off.checked_add(u64::from(sz)).is_none_or(|end| end > len)) {
        return false;
    }
    let wanted = chip_hashes_for(games);
    table.keys().any(|h| wanted.contains(h))
}

/// Compact a full Legacy Collection `vol1.dat` into a chip-art-only `vol1.dat` at `dst`,
/// preserving the exact archive binary format so [`index_from_vol_dat`] reads both identically.
pub fn compact_vol1(src: &Path, dst: &Path) -> std::io::Result<usize> {
    compact_vol(src, dst, &VOL1_GAMES, VOL1_FILE, "Vol. 1")
}

/// Compact a full Legacy Collection `vol2.dat` (~1.2 GB) into a chip-art-only `vol2.dat` (~167 MB)
/// at `dst`, preserving the exact `vol2.dat` binary format so [`index_from_vol2`] reads both
/// identically. Includes the gallery sources for e-Reader chips when available.
/// Streams entry payloads without loading the archive into RAM. Returns the entry count.
pub fn compact_vol2(src: &Path, dst: &Path) -> std::io::Result<usize> {
    compact_vol(src, dst, &VOL2_GAMES, VOL2_FILE, "Vol. 2")
}

/// Compact a `vol1.dat` or `vol2.dat` archive into an in-memory buffer for Nearby Transfer or Web stowing.
fn compact_vol_to_writer<W: Write>(
    reader: &mut (impl Read + Seek),
    mut writer: W,
    games: &[&str],
    file_label: &str,
    vol_label: &str,
) -> std::io::Result<usize> {
    let table = read_table(&mut *reader)?;
    let wanted = chip_hashes_for(games);
    let mut keep: Vec<(u32, u64, u32)> = table
        .iter()
        .filter(|(h, (_, sz))| wanted.contains(*h) && *sz > 0)
        .map(|(&h, &(off, sz))| (h, off, sz))
        .collect();
    if keep.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{file_label} contains no {vol_label} chip artwork entries"),
        ));
    }
    // Supplements alone must not make an otherwise invalid volume valid.
    let len = reader.seek(SeekFrom::End(0))?;
    for card in games.iter().flat_map(|game| gallery_cards(game)) {
        if let Some(&(off, size)) = table.get(&card.hash)
            && (1..=16 * 1024 * 1024).contains(&size)
            && off + u64::from(size) <= len
        {
            keep.push((card.hash, off, size));
        }
    }
    // Sort by source offset so reads are sequential.
    keep.sort_by_key(|&(_, off, _)| off);
    let header_len = 4u64 + (keep.len() as u64) * 12;
    writer.write_all(&(keep.len() as u32).to_le_bytes())?;
    let mut cur_off = header_len;
    for &(hash, _, sz) in &keep {
        let off32 = u32::try_from(cur_off)
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("compacted {file_label} exceeds 4 GiB")))?;
        writer.write_all(&hash.to_le_bytes())?;
        writer.write_all(&off32.to_le_bytes())?;
        writer.write_all(&sz.to_le_bytes())?;
        cur_off += u64::from(sz);
    }
    let mut buf = vec![0u8; 64 * 1024];
    for &(_, off, sz) in &keep {
        reader.seek(SeekFrom::Start(off))?;
        let mut left = sz as usize;
        while left > 0 {
            let n = left.min(buf.len());
            reader.read_exact(&mut buf[..n])?;
            writer.write_all(&buf[..n])?;
            left -= n;
        }
    }
    writer.flush()?;
    Ok(keep.len())
}

fn compact_vol(src: &Path, dst: &Path, games: &[&str], file_label: &str, vol_label: &str) -> std::io::Result<usize> {
    let _ = saito_files::fetch(std::slice::from_ref(&src.to_path_buf()));
    let mut reader = saito_files::File::open(src)?;
    #[cfg(target_arch = "wasm32")]
    {
        let mut out = Vec::new();
        let count = compact_vol_to_writer(&mut reader, &mut out, games, file_label, vol_label)?;
        saito_files::stow(dst, out)?;
        return Ok(count);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(parent) = dst.parent() {
            saito_files::create_dir_all(parent)?;
        }
        let tmp = dst.with_extension("dat.tmp");
        let write_res = (|| -> std::io::Result<usize> {
            let writer = BufWriter::new(saito_files::File::create(&tmp)?);
            compact_vol_to_writer(&mut reader, writer, games, file_label, vol_label)
        })();
        match write_res {
            Ok(count) => {
                saito_files::rename(&tmp, dst)?;
                Ok(count)
            }
            Err(e) => {
                let _ = saito_files::remove_file(&tmp);
                Err(e)
            }
        }
    }
}

/// Compacted chip-art-only `vol1.dat` and/or `vol2.dat` copies available from `roms`, for Nearby Transfer
/// (`saito-nearby`). Stowed copies are read directly; full installs are compacted in memory so only chip
/// artwork entries are sent over Wi-Fi.
pub fn vol_art_copies(roms: &crate::RomSource) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let specs: [(&str, Option<std::path::PathBuf>, &[&str], &str); 2] = [
        (VOL1_FILE, roms.vol1_dat(), &VOL1_GAMES, "Vol. 1"),
        (VOL2_FILE, roms.vol2_dat(), &VOL2_GAMES, "Vol. 2"),
    ];
    for (name, path, games, label) in specs {
        let Some(path) = path else { continue };
        let bytes = match roms {
            crate::RomSource::Copies(_) => {
                if saito_files::fetch(std::slice::from_ref(&path)).is_err() {
                    continue;
                }
                match saito_files::read(&path) {
                    Ok(b) if is_valid_vol_bytes(&b, games) => b,
                    Ok(_) => continue,
                    Err(e) => {
                        log::warn!("reading stowed {name} for nearby transfer: {e}");
                        continue;
                    }
                }
            }
            crate::RomSource::Collection(_) => {
                let Ok(mut reader) = saito_files::File::open(&path) else { continue };
                let mut buf = Vec::new();
                match compact_vol_to_writer(&mut reader, &mut buf, games, name, label) {
                    Ok(_) => buf,
                    Err(e) => {
                        log::warn!("compacting {name} for nearby transfer: {e}");
                        continue;
                    }
                }
            }
            crate::RomSource::WithFiles { base, .. } => return vol_art_copies(base),
            crate::RomSource::Files(_) => continue,
        };
        out.push((name.to_string(), bytes));
    }
    out
}

/// Standard IEEE 802.3 CRC32 (matches `zlib.crc32`).
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn chip_hash_from_base(base: u32, rom_id: u16) -> u32 {
    let zero = crc32(b"000.png");
    let suffix = format!("{rom_id:03}.png");
    base ^ zero ^ crc32(suffix.as_bytes())
}

/// Compute the `vol1.dat` / `vol2.dat` entry hash for `game`'s ROM chip `rom_id`.
pub(crate) fn chip_hash(game: &str, rom_id: u16) -> Option<u32> {
    Some(chip_hash_from_base(base_hash(game)?, rom_id))
}

/// Parse a `vol2.dat` table from `reader` into `hash -> (offset, size)`.
fn read_table(mut reader: impl Read) -> std::io::Result<HashMap<u32, (u64, u32)>> {
    let mut count_buf = [0u8; 4];
    reader.read_exact(&mut count_buf)?;
    let count = u32::from_le_bytes(count_buf) as usize;
    // Sanity bound: vol2.dat has ~4729 entries; cap at 200k to avoid bogus allocations.
    if count == 0 || count > 200_000 {
        return Ok(HashMap::new());
    }
    let mut raw = vec![0u8; count * 12];
    reader.read_exact(&mut raw)?;
    let mut map = HashMap::with_capacity(count);
    for chunk in raw.chunks_exact(12) {
        let hash = u32::from_le_bytes(chunk[0..4].try_into().unwrap());
        let off = u32::from_le_bytes(chunk[4..8].try_into().unwrap()) as u64;
        let size = u32::from_le_bytes(chunk[8..12].try_into().unwrap());
        map.insert(hash, (off, size));
    }
    Ok(map)
}

/// Build an on-demand [`HdChipArtIndex`] for `game` from a Legacy Collection `vol1.dat` or
/// `vol2.dat` archive, mapping local chip keys to `(offset, size)`. Returns `None` if the game
/// has no mapping, the archive cannot be read, or no chip entries match.
pub fn index_from_vol_dat(vol_dat: &Path, game: &str, chips: &BTreeMap<u16, String>) -> Option<HdChipArtIndex> {
    let ArtTable { volume, base, gallery } = art_table(game)?;
    let _ = saito_files::fetch(std::slice::from_ref(&vol_dat.to_path_buf()));
    let file = saito_files::File::open(vol_dat).ok()?;
    let table = read_table(file).ok()?;
    let mut entries = BTreeMap::new();
    let mut shared_pictures = BTreeMap::new();
    let mut gallery_pictures = BTreeMap::new();
    for (&rom_id, key) in chips {
        if rom_id == 0 {
            continue;
        }
        let local = saito_content_api::keys::local(key);
        if let Some(&loc) = table.get(&chip_hash_from_base(base, rom_id)) {
            entries.insert(local.to_owned(), loc);
        } else if let Some(hash) = shared_picture_hash(base, rom_id, local)
            && let Some(&loc) = table.get(&hash)
        {
            shared_pictures.insert(local.to_owned(), loc);
        }
    }
    for &card in gallery {
        if chips.get(&card.rom_id).is_some_and(|k| saito_content_api::keys::local(k) == card.chip_key)
            && !entries.contains_key(card.art_key)
            && let Some(&loc) = table.get(&card.hash)
            && loc.1 > 0
        {
            gallery_pictures.insert(card.art_key.to_owned(), loc);
        }
    }
    if entries.is_empty() && shared_pictures.is_empty() && gallery_pictures.is_empty() {
        return None;
    }
    let mut elements = BTreeMap::new();
    // DS OSS uses framed element icons ([·], framed Fire/Aqua/Elec/Wood) matching EXE3's
    // vol1.dat bottom bar rather than EXE1's frameless '/' and element glyphs.
    if volume == VOL1_FILE && collection_vol_for_game(game).is_none() {
        for (fam, rom_id) in [(0u8, 7u16), (1, 14), (2, 35), (3, 36)] {
            if let Some(&loc) = table.get(&chip_hash_from_base(EXE3_BASE_HASH, rom_id)) {
                elements.insert(fam, loc);
            }
        }
        if let Some(&null_loc) = table.get(&chip_hash_from_base(EXE3_BASE_HASH, 1)) {
            for fam in 4u8..=15 {
                elements.insert(fam, null_loc);
            }
        }
    }
    Some(HdChipArtIndex { archive: vol_dat.to_path_buf(), entries, shared_pictures, gallery_pictures, elements })
}

/// Alias for [`index_from_vol_dat`] kept for existing Vol. 2 callers.
pub fn index_from_vol2(vol2_dat: &Path, game: &str, chips: &BTreeMap<u16, String>) -> Option<HdChipArtIndex> {
    index_from_vol_dat(vol2_dat, game, chips)
}

/// On-demand index into Legacy Collection Vol. 1's `vol1.dat` for Battle Chip GP (`EXEGP`)
/// card artwork (`1..=190` battle chips and `200..=248` Navis).
///
/// All 190 battle chips and 30 Navi chips map directly to `512×551` PNG entries (cropped to
/// `512×432` at decode time); `#206` (BassGS) uses the Vol. 1 gallery plate (`"bassgs"`).
/// GP-exclusive Navi illustrations (`#200` MegaMan + styles, `#204` TurboMan, `#205` Ring,
/// and `#239..=248` NormalNavis) are omitted so callers fall back cleanly to ROM pixel art.
#[derive(Clone, Debug)]
pub struct GpHdArtIndex {
    pub archive: std::path::PathBuf,
    pub entries: BTreeMap<u8, (u64, u32)>,
    pub gallery: BTreeMap<u8, (&'static str, u64, u32)>,
}

#[derive(Clone, Copy)]
enum Vol1Source {
    Exe1,
    Exe2,
    Exe3,
}

impl Vol1Source {
    const fn base_hash(self) -> u32 {
        match self {
            Self::Exe1 => EXE1_BASE_HASH,
            Self::Exe2 => EXE2_BASE_HASH,
            Self::Exe3 => EXE3_BASE_HASH,
        }
    }
}

/// Verified `(gp_chip_id, source_game, source_rom_chip_id)` table covering all 190 battle chips
/// (`1..=190`; 189 pixel-identical to Vol. 1 ROMs + `#114` Guard matching 3577/3584 pixels)
/// and 30 pixel-identical Navi chips (`201..=233`, excluding `#204`/`#205`/`#206`).
const EXEGP_VOL1_ENTRIES: &[(u8, Vol1Source, u16)] = {
    use Vol1Source::{Exe1, Exe2, Exe3};
    &[
        (1, Exe3, 0x001), (2, Exe2, 0x002), (3, Exe3, 0x003), (4, Exe3, 0x00a),
        (5, Exe2, 0x005), (6, Exe2, 0x006), (7, Exe3, 0x00d), (8, Exe3, 0x00e),
        (9, Exe3, 0x00f), (10, Exe2, 0x00a), (11, Exe2, 0x00b), (12, Exe3, 0x011),
        (13, Exe3, 0x012), (14, Exe2, 0x00e), (15, Exe2, 0x00f), (16, Exe3, 0x014),
        (17, Exe2, 0x011), (18, Exe2, 0x012), (19, Exe2, 0x013), (20, Exe2, 0x014),
        (21, Exe2, 0x015), (22, Exe2, 0x016), (23, Exe3, 0x01e), (24, Exe3, 0x01f),
        (25, Exe3, 0x020), (26, Exe3, 0x021), (27, Exe3, 0x022), (28, Exe3, 0x023),
        (29, Exe2, 0x01d), (30, Exe2, 0x01e), (31, Exe2, 0x01f), (32, Exe2, 0x020),
        (33, Exe2, 0x023), (34, Exe2, 0x024), (35, Exe2, 0x025), (36, Exe3, 0x025),
        (37, Exe2, 0x021), (38, Exe3, 0x026), (39, Exe3, 0x02b), (40, Exe2, 0x027),
        (41, Exe2, 0x028), (42, Exe2, 0x029), (43, Exe2, 0x02a), (44, Exe2, 0x02b),
        (45, Exe2, 0x02c), (46, Exe2, 0x02d), (47, Exe2, 0x02e), (48, Exe3, 0x035),
        (49, Exe2, 0x033), (50, Exe2, 0x034), (51, Exe2, 0x035), (52, Exe2, 0x036),
        (53, Exe2, 0x037), (54, Exe2, 0x038), (55, Exe2, 0x039), (56, Exe2, 0x03a),
        (57, Exe2, 0x03b), (58, Exe3, 0x075), (59, Exe3, 0x041), (60, Exe2, 0x03e),
        (61, Exe2, 0x03f), (62, Exe3, 0x036), (63, Exe3, 0x042), (64, Exe3, 0x043),
        (65, Exe3, 0x044), (66, Exe2, 0x047), (67, Exe2, 0x048), (68, Exe2, 0x049),
        (69, Exe3, 0x048), (70, Exe3, 0x049), (71, Exe3, 0x04a), (72, Exe2, 0x04d),
        (73, Exe2, 0x04e), (74, Exe2, 0x04f), (75, Exe3, 0x045), (76, Exe3, 0x046),
        (77, Exe3, 0x047), (78, Exe3, 0x068), (79, Exe3, 0x069), (80, Exe3, 0x06a),
        (81, Exe3, 0x040), (82, Exe3, 0x0d0), (83, Exe2, 0x096), (84, Exe2, 0x076),
        (85, Exe2, 0x077), (86, Exe2, 0x078), (87, Exe3, 0x06c), (88, Exe3, 0x06d),
        (89, Exe2, 0x06d), (90, Exe2, 0x06e), (91, Exe2, 0x050), (92, Exe2, 0x051),
        (93, Exe2, 0x052), (94, Exe2, 0x053), (95, Exe2, 0x058), (96, Exe2, 0x059),
        (97, Exe2, 0x05a), (98, Exe2, 0x05b), (99, Exe2, 0x05c), (100, Exe2, 0x05d),
        (101, Exe3, 0x064), (102, Exe2, 0x05f), (103, Exe2, 0x060), (104, Exe2, 0x061),
        (105, Exe2, 0x062), (106, Exe2, 0x063), (107, Exe2, 0x064), (108, Exe2, 0x065),
        (109, Exe2, 0x066), (110, Exe3, 0x06b), (111, Exe2, 0x068), (112, Exe3, 0x0d1),
        (113, Exe3, 0x0d2), (114, Exe3, 0x076), (115, Exe2, 0x088), (116, Exe2, 0x089),
        (117, Exe2, 0x07a), (118, Exe2, 0x07b), (119, Exe2, 0x07c), (120, Exe2, 0x07d),
        (121, Exe2, 0x07e), (122, Exe2, 0x07f), (123, Exe2, 0x080), (124, Exe2, 0x081),
        (125, Exe3, 0x0a8), (126, Exe2, 0x08d), (127, Exe2, 0x08e), (128, Exe2, 0x08f),
        (129, Exe3, 0x08d), (130, Exe3, 0x08e), (131, Exe3, 0x0cb), (132, Exe3, 0x08f),
        (133, Exe3, 0x090), (134, Exe3, 0x0cc), (135, Exe2, 0x099), (136, Exe2, 0x09a),
        (137, Exe2, 0x09b), (138, Exe2, 0x09c), (139, Exe2, 0x09d), (140, Exe2, 0x09e),
        (141, Exe3, 0x0a5), (142, Exe2, 0x0a0), (143, Exe2, 0x0a1), (144, Exe2, 0x0a2),
        (145, Exe2, 0x070), (146, Exe2, 0x0a3), (147, Exe2, 0x0a4), (148, Exe2, 0x0a5),
        (149, Exe2, 0x0a6), (150, Exe2, 0x0a7), (151, Exe2, 0x0a8), (152, Exe3, 0x0c9),
        (153, Exe2, 0x0aa), (154, Exe2, 0x0ab), (155, Exe3, 0x0d6), (156, Exe2, 0x0b5),
        (157, Exe2, 0x0b6), (158, Exe2, 0x0b7), (159, Exe3, 0x0bf), (160, Exe3, 0x0c0),
        (161, Exe2, 0x097), (162, Exe3, 0x0c1), (163, Exe3, 0x0c3), (164, Exe2, 0x02f),
        (165, Exe3, 0x0cd), (166, Exe2, 0x0bd), (167, Exe2, 0x0be), (168, Exe2, 0x0bf),
        (169, Exe2, 0x0c0), (170, Exe3, 0x0c8), (171, Exe2, 0x031), (172, Exe2, 0x0fb),
        (173, Exe2, 0x0fc), (174, Exe2, 0x0fd), (175, Exe3, 0x0da), (176, Exe2, 0x0ff),
        (177, Exe2, 0x100), (178, Exe2, 0x101), (179, Exe3, 0x0cf), (180, Exe3, 0x0d4),
        (181, Exe2, 0x104), (182, Exe3, 0x081), (183, Exe3, 0x082), (184, Exe3, 0x0b3),
        (185, Exe2, 0x0b1), (186, Exe3, 0x0b5), (187, Exe3, 0x0b7), (188, Exe3, 0x08c),
        (189, Exe3, 0x078), (190, Exe3, 0x09f), (201, Exe2, 0x0c2), (202, Exe2, 0x0c5),
        (203, Exe2, 0x0c8), (207, Exe2, 0x0f8), (208, Exe1, 0x0b7), (209, Exe1, 0x0ad),
        (210, Exe1, 0x0c4), (211, Exe1, 0x0a9), (212, Exe1, 0x0ba), (213, Exe1, 0x0b0),
        (214, Exe2, 0x0cb), (215, Exe2, 0x0ce), (216, Exe2, 0x0e6), (217, Exe2, 0x0ec),
        (218, Exe1, 0x0c1), (219, Exe2, 0x0d4), (220, Exe2, 0x0d7), (221, Exe2, 0x0da),
        (222, Exe2, 0x0dd), (223, Exe2, 0x0e9), (224, Exe2, 0x0e3), (225, Exe2, 0x0e0),
        (226, Exe1, 0x0bb), (227, Exe1, 0x09e), (228, Exe3, 0x0e8), (229, Exe3, 0x0ed),
        (230, Exe3, 0x0fc), (231, Exe3, 0x101), (232, Exe3, 0x10b), (233, Exe3, 0x115),
    ]
};

/// Whether `vol1_dat` contains the Vol. 1 gallery plate needed for EXEGP's `#206` BassGS HD card.
/// Reads only the archive's entry table so Settings can keep reimport available for older compact archives.
pub fn vol1_has_gp_gallery(vol1_dat: &Path) -> bool {
    let Some(card) = EXE3_GALLERY.iter().find(|c| c.art_key == "bassgs") else {
        return false;
    };
    let Ok(file) = saito_files::File::open(vol1_dat) else {
        return false;
    };
    let Ok(table) = read_table(file) else {
        return false;
    };
    table.get(&card.hash).is_some_and(|&(_, sz)| sz > 0)
}

/// Build an on-demand [`GpHdArtIndex`] from a Legacy Collection `vol1.dat` archive (full or
/// compacted). Returns `None` if `vol1_dat` cannot be read or contains no matching Vol. 1 entries.
pub fn index_exegp_from_vol1(vol1_dat: &Path) -> Option<GpHdArtIndex> {
    let _ = saito_files::fetch(std::slice::from_ref(&vol1_dat.to_path_buf()));
    let file = saito_files::File::open(vol1_dat).ok()?;
    let table = read_table(file).ok()?;
    let mut entries = BTreeMap::new();
    for &(gp_id, source, rom_id) in EXEGP_VOL1_ENTRIES {
        if let Some(&(off, sz)) = table.get(&chip_hash_from_base(source.base_hash(), rom_id))
            && sz > 0
        {
            entries.insert(gp_id, (off, sz));
        }
    }
    let mut gallery = BTreeMap::new();
    // GP #206 (BassGS) matches EXE3 #312 (`bassgs`) in Vol. 1's gallery plates.
    if let Some(card) = EXE3_GALLERY.iter().find(|c| c.art_key == "bassgs")
        && let Some(&(off, sz)) = table.get(&card.hash)
        && sz > 0
    {
        gallery.insert(206, (card.art_key, off, sz));
    }
    if entries.is_empty() && gallery.is_empty() {
        return None;
    }
    Some(GpHdArtIndex { archive: vol1_dat.to_path_buf(), entries, gallery })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_crc32_matches_known_vol2_hashes() {
        // Verified against Steam MMBN Legacy Collection Vol. 2 launcher/data/vol2.dat:
        // EXE4: 000 = 0x95e9bce6, 001 (Cannon) = 0xa8899556, 002 (HiCannon) = 0xef29ef86, 280 (VidemnDS) = 0xee252fa2.
        assert_eq!(chip_hash("exe4", 0), Some(0x95e9_bce6));
        assert_eq!(chip_hash("exe4", 1), Some(0xa889_9556));
        assert_eq!(chip_hash("exe4", 2), Some(0xef29_ef86));
        assert_eq!(collection_vol_for_game("exe45"), None);
        assert_eq!(vol_file_for_game("exe45"), Some(VOL2_FILE));
        assert_eq!(chip_hash("exe45", 1), chip_hash("exe4", 1));
        assert_eq!(chip_hash("exe4", 280), Some(0xee25_2fa2));
        // EXE5: 000 = 0x8292a8a5, 001 (Cannon) = 0xbff28115.
        assert_eq!(chip_hash("exe5", 0), Some(0x8292_a8a5));
        assert_eq!(chip_hash("exe5", 1), Some(0xbff2_8115));
        // EXE6: 000 = 0xbb1f9460, 313 (Falzar) = 0x060b2788.
        assert_eq!(chip_hash("exe6", 0), Some(0xbb1f_9460));
        assert_eq!(chip_hash("exe6", 313), Some(0x060b_2788));
        // Verified against Steam MMBN Legacy Collection Vol. 1 launcher/data/vol1.dat:
        assert_eq!(chip_hash("exe1", 0), Some(0xdf7e_f9a9));
        assert_eq!(chip_hash("exe2", 0), Some(0xe6f3_c56c));
        assert_eq!(chip_hash("exe3", 0), Some(0xf188_d12f));
        assert_eq!(chip_hash("exe3", 1), Some(0xcce8_f89f));
        assert_eq!(vol_file_for_game("exe3"), Some(VOL1_FILE));
        assert_eq!(vol_file_for_game("oss"), Some(VOL1_FILE));
        assert_eq!(collection_vol_for_game("exe1"), Some(VOL1_FILE));
        assert_eq!(collection_vol_for_game("oss"), None);
        assert_eq!(chip_hash("oss", 1), chip_hash("exe1", 1));
        assert_eq!(vol_file_for_game("exe6"), Some(VOL2_FILE));
        assert_eq!(chip_hash("unknown", 1), None);
    }

    #[test]
    fn oss_indexes_exe1_vol1_entries_and_skips_ds_only_chips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vol1.dat");
        let h_cannon = chip_hash("exe1", 1).unwrap();
        let h_roll = chip_hash("exe1", 160).unwrap();
        let h_e3_null = chip_hash("exe3", 1).unwrap();
        let h_e3_fire = chip_hash("exe3", 7).unwrap();
        let mut buf = Vec::new();
        let h_vol2 = chip_hash("exe45", 1).unwrap();
        buf.extend_from_slice(&5u32.to_le_bytes());
        for (h, off, sz) in [(h_cannon, 100u32, 512u32), (h_roll, 700, 600), (h_e3_null, 1400, 300), (h_e3_fire, 1800, 350), (h_vol2, 2200, 400)] {
            buf.extend_from_slice(&h.to_le_bytes());
            buf.extend_from_slice(&off.to_le_bytes());
            buf.extend_from_slice(&sz.to_le_bytes());
        }
        std::fs::write(&path, buf).unwrap();

        let mut chips = BTreeMap::new();
        chips.insert(1, "oss:cannon".to_string());
        chips.insert(154, "oss:clockman".to_string());
        chips.insert(160, "oss:roll".to_string());
        chips.insert(200, "oss:ssrockman".to_string());
        let idx = index_from_vol_dat(&path, "oss", &chips).expect("should index shared EXE1 chips");
        assert_eq!(idx.entries.len(), 2);
        assert_eq!(idx.entries.get("cannon"), Some(&(100, 512)));
        assert_eq!(idx.entries.get("roll"), Some(&(700, 600)));
        assert!(!idx.entries.contains_key("clockman"));
        assert!(!idx.entries.contains_key("ssrockman"));
        assert_eq!(idx.elements.get(&0), Some(&(1800, 350)), "OSS Fire uses EXE3 framed HD element icon");
        assert_eq!(idx.elements.get(&12), Some(&(1400, 300)), "OSS Null uses EXE3 framed HD element icon");
        assert!(index_from_vol_dat(&path, "exe1", &chips).unwrap().elements.is_empty());
        // Even when framed icons are present, standalone Vol. 2 cards don't use them.
        assert!(index_from_vol_dat(&path, "exe45", &chips).unwrap().elements.is_empty());
    }

    #[test]
    fn exegp_vol1_table_covers_all_battle_chips_and_indexes_direct_plus_bassgs() {
        let mut seen = HashSet::new();
        for &(gp_id, _, _) in EXEGP_VOL1_ENTRIES {
            assert!(seen.insert(gp_id), "duplicate GP chip ID {gp_id} in EXEGP_VOL1_ENTRIES");
        }
        assert_eq!(EXEGP_VOL1_ENTRIES.len(), 220);
        for id in 1u8..=190 {
            assert!(seen.contains(&id), "battle chip #{id} missing from EXEGP_VOL1_ENTRIES");
        }
        // GP-exclusive Navis (MegaMan + styles, TurboMan, Ring, NormalNavis) must fall back to ROM art.
        for excl in [200u8, 204, 205, 206, 234, 235, 236, 237, 238, 239, 248] {
            assert!(!seen.contains(&excl), "GP Navi #{excl} should not be in direct Vol. 1 table");
        }

        // Build a synthetic vol1.dat containing Cannon (GP #1 -> EXE3 #1), Guard (GP #114 -> EXE3 0x76),
        // IceMan (GP #208 -> EXE1 0xb7), Roll (GP #201 -> EXE2 0xc2), and BassGS gallery (GP #206).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VOL1_FILE);
        let bassgs_hash = EXE3_GALLERY.iter().find(|c| c.art_key == "bassgs").unwrap().hash;
        let records = [
            (chip_hash("exe3", 0x001).unwrap(), 100u32, 400u32),
            (chip_hash("exe3", 0x076).unwrap(), 600, 450),
            (chip_hash("exe2", 0x0c2).unwrap(), 1100, 500),
            (chip_hash("exe1", 0x0b7).unwrap(), 1700, 550),
            (bassgs_hash, 2300, 900),
        ];
        let mut buf = Vec::new();
        buf.extend_from_slice(&(records.len() as u32).to_le_bytes());
        for (h, off, sz) in records {
            buf.extend_from_slice(&h.to_le_bytes());
            buf.extend_from_slice(&off.to_le_bytes());
            buf.extend_from_slice(&sz.to_le_bytes());
        }
        std::fs::write(&path, buf).unwrap();

        let idx = index_exegp_from_vol1(&path).expect("should index EXEGP chips from vol1.dat");
        assert_eq!(idx.entries.get(&1), Some(&(100, 400)));
        assert_eq!(idx.entries.get(&114), Some(&(600, 450)));
        assert_eq!(idx.entries.get(&201), Some(&(1100, 500)));
        assert_eq!(idx.entries.get(&208), Some(&(1700, 550)));
        assert_eq!(idx.gallery.get(&206), Some(&("bassgs", 2300, 900)));
        assert!(!idx.entries.contains_key(&200));
        assert!(vol1_has_gp_gallery(&path));

        // Older compacted vol1.dat without the BassGS gallery plate reports missing gallery art.
        let old_path = dir.path().join("vol1_old.dat");
        let mut old_buf = Vec::new();
        old_buf.extend_from_slice(&1u32.to_le_bytes());
        old_buf.extend_from_slice(&chip_hash("exe3", 0x001).unwrap().to_le_bytes());
        old_buf.extend_from_slice(&100u32.to_le_bytes());
        old_buf.extend_from_slice(&400u32.to_le_bytes());
        std::fs::write(&old_path, old_buf).unwrap();
        assert!(!vol1_has_gp_gallery(&old_path));
    }

    #[test]
    fn shared_vol2_pictures_fill_only_verified_gaps_and_never_supply_icons() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(VOL2_FILE);
        let records = [
            ("exe6", 0x12f), // DeltaRay
            ("exe6", 0x133), // MetrKnuk
            ("exe6", 0x12e), // BigHook (the older games' DeltaRay ID)
            ("exe6", 0x134), // CrossDiv
            ("exe6", 0x0b8), // WhiCapsl
            ("exe6", 0x12d), // Bass has different art.
        ];
        let mut buf = (records.len() as u32).to_le_bytes().to_vec();
        for (i, (game, id)) in records.into_iter().enumerate() {
            buf.extend_from_slice(&chip_hash(game, id).unwrap().to_le_bytes());
            buf.extend_from_slice(&(100 + i as u32 * 10).to_le_bytes());
            buf.extend_from_slice(&10u32.to_le_bytes());
        }
        std::fs::write(&path, &buf).unwrap();
        for game in ["exe4", "exe45", "exe5"] {
            let chips = BTreeMap::from([
                (0x12d, format!("{game}:bass")),
                (0x12e, format!("{game}:deltaray")),
                (0x130, format!("{game}:metrknuk")),
                (0x134, format!("{game}:bighook")),
                (0x135, format!("{game}:crossdiv")),
                (0x17e, format!("{game}:whicapsl")),
            ]);
            let index = index_from_vol_dat(&path, game, &chips).unwrap();
            assert!(index.entries.is_empty(), "keep borrowed bottom bars out of the icon lookup");
            assert_eq!(index.shared_pictures["deltaray"], (100, 10));
            assert_eq!(index.shared_pictures.len(), if game == "exe5" { 5 } else { 1 });
            if game == "exe5" {
                assert_eq!(index.shared_pictures["metrknuk"], (110, 10));
                assert_eq!(index.shared_pictures["bighook"], (120, 10));
                assert_eq!(index.shared_pictures["crossdiv"], (130, 10));
                assert_eq!(index.shared_pictures["whicapsl"], (140, 10));
            }
        }
        let chips = BTreeMap::from([(0x12e, "custom".to_string()), (0x12f, "deltaray".to_string())]);
        assert!(index_from_vol_dat(&path, "exe45", &chips).is_none());

        // A native card wins even if a compatible EXE6 entry is present.
        buf[16..20].copy_from_slice(&chip_hash("exe4", 0x12e).unwrap().to_le_bytes());
        std::fs::write(&path, buf).unwrap();
        let chips = BTreeMap::from([(0x12e, "deltaray".to_string())]);
        let index = index_from_vol_dat(&path, "exe45", &chips).unwrap();
        assert_eq!(index.entries["deltaray"], (110, 10));
        assert!(index.shared_pictures.is_empty());
    }

    #[test]
    fn exe6_beast_out_gallery_pages_survive_compaction_and_require_both_versions() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("full.dat");
        let dst = dir.path().join("compact.dat");
        let hashes = [chip_hash("exe6", 1).unwrap(), 0x26b0_f025, 0x55a4_244b, 0xdead_beef];
        let mut buf = (hashes.len() as u32).to_le_bytes().to_vec();
        for (i, hash) in hashes.into_iter().enumerate() {
            buf.extend(hash.to_le_bytes());
            buf.extend((4 + 12 * hashes.len() as u32 + i as u32).to_le_bytes());
            buf.extend(1u32.to_le_bytes());
        }
        buf.extend([1, 2, 3, 4]);
        std::fs::write(&src, &buf).unwrap();
        assert_eq!(compact_vol2(&src, &dst).unwrap(), 3);
        let chips = BTreeMap::from([(0x13f, "exe6:beastout".to_string())]);
        for path in [&src, &dst] {
            let index = index_from_vol_dat(path, "exe6", &chips).unwrap();
            assert!(!missing_gallery_art("exe6", Some(&index)));
            assert!(index.entries.is_empty() && index.elements.is_empty());
            let data = std::fs::read(path).unwrap();
            for (key, expected) in [("beastout-gregar", 2), ("beastout-falzar", 3)] {
                let (off, len) = index.gallery_pictures[key];
                assert_eq!((len, data[off as usize]), (1, expected));
            }
            for other in ["exe1", "exe2", "exe3", "exe4", "exe45", "exe5", "oss"] {
                assert!(index_from_vol_dat(path, other, &chips).is_none());
            }
        }
        // Only one Beast Out page present still flags missing gallery art for re-import.
        std::fs::write(&src, &buf[..buf.len() - 2]).unwrap();
        assert_eq!(compact_vol2(&src, &dst).unwrap(), 2);
        let partial = index_from_vol_dat(&dst, "exe6", &chips).unwrap();
        assert!(partial.gallery_pictures.contains_key("beastout-gregar") && !partial.gallery_pictures.contains_key("beastout-falzar"));
        assert!(missing_gallery_art("exe6", Some(&partial)));
        assert!(missing_gallery_art("exe6", Some(&HdChipArtIndex::default())));
    }

    #[test]
    fn reads_vol2_table_and_skips_missing_or_zero_id() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vol2.dat");
        let h1 = chip_hash("exe6", 1).unwrap();
        let h0 = chip_hash("exe6", 0).unwrap();
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&h0.to_le_bytes());
        buf.extend_from_slice(&100u32.to_le_bytes());
        buf.extend_from_slice(&50u32.to_le_bytes());
        buf.extend_from_slice(&h1.to_le_bytes());
        buf.extend_from_slice(&200u32.to_le_bytes());
        buf.extend_from_slice(&1234u32.to_le_bytes());
        std::fs::write(&path, buf).unwrap();

        let mut chips = BTreeMap::new();
        chips.insert(0, "exe6:nodata".to_string());
        chips.insert(1, "exe6:cannon".to_string());
        chips.insert(999, "exe6:missing".to_string());
        let idx = index_from_vol2(&path, "exe6", &chips).expect("should find cannon");
        assert_eq!(idx.entries.len(), 1);
        assert_eq!(idx.entries.get("cannon"), Some(&(200, 1234)));
    }

    #[test]
    fn gallery_cards_follow_their_game_even_when_ids_or_keys_overlap() {
        let dir = tempfile::tempdir().unwrap();
        let full = dir.path().join("all.dat");
        let hashes = [
            chip_hash("exe1", 1).unwrap(), chip_hash("exe5", 1).unwrap(),
            0x5fe3_6dd8, 0x078f_d419, 0x402f_aec9, 0xef3a_1e5a, 0xa89a_648a,
        ];
        let mut buf = (hashes.len() as u32).to_le_bytes().to_vec();
        for (i, hash) in hashes.into_iter().enumerate() {
            buf.extend(hash.to_le_bytes());
            buf.extend((4 + 12 * hashes.len() as u32 + i as u32).to_le_bytes());
            buf.extend(1u32.to_le_bytes());
        }
        buf.extend(0..hashes.len() as u8);
        std::fs::write(&full, &buf).unwrap();
        let v1 = dir.path().join(VOL1_FILE);
        let v2 = dir.path().join(VOL2_FILE);
        assert_eq!(compact_vol1(&full, &v1).unwrap(), 4);
        assert_eq!(compact_vol2(&full, &v2).unwrap(), 3);
        for (volume, game, id, key, marker) in [
            (&v1, "exe1", 0xc7, "bass", 2),
            (&v1, "exe3", 0x110, "punk", 3),
            (&v1, "exe3", 0x138, "bassgs", 4),
            (&v2, "exe5", 0x137, "leadraid", 5),
            (&v2, "exe5", 0x138, "chaoslrd", 6),
        ] {
            let chips = BTreeMap::from([(id, format!("{game}:{key}"))]);
            let index = index_from_vol_dat(volume, game, &chips).unwrap();
            let (off, _) = index.gallery_pictures[key];
            assert_eq!(std::fs::read(volume).unwrap()[off as usize], marker);
            for other in ["exe1", "exe2", "exe3", "exe4", "exe45", "exe5", "exe6", "oss"] {
                if game != other {
                    assert!(index_from_vol_dat(&full, other, &chips).is_none_or(|i| i.gallery_pictures.is_empty()));
                }
            }
        }
    }

    #[test]
    fn gallery_pages_survive_compaction_only_as_matching_exe4_illustrations() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("full.dat");
        let dst = dir.path().join("compact.dat");
        let hashes = [chip_hash("exe4", 1).unwrap(), 0x6914_bb4a, 0x2eb4_c19a, 0xdead_beef];
        let mut buf = (hashes.len() as u32).to_le_bytes().to_vec();
        for (i, hash) in hashes.into_iter().enumerate() {
            buf.extend(hash.to_le_bytes());
            buf.extend((4 + 12 * hashes.len() as u32 + i as u32).to_le_bytes());
            buf.extend(1u32.to_le_bytes());
        }
        buf.extend([1, 2, 3, 4]);
        std::fs::write(&src, &buf).unwrap();
        assert_eq!(compact_vol2(&src, &dst).unwrap(), 3);
        let chips = BTreeMap::from([(0x137, "exe4:duo".to_string()), (0x138, "prixpowr".to_string())]);
        for path in [&src, &dst] {
            let index = index_from_vol_dat(path, "exe4", &chips).unwrap();
            assert!(!missing_gallery_art("exe4", Some(&index)));
            assert!(index.entries.is_empty() && index.elements.is_empty() && index.shared_pictures.is_empty());
            let data = std::fs::read(path).unwrap();
            for (key, expected) in [("duo", 2), ("prixpowr", 3)] {
                let (off, len) = index.gallery_pictures[key];
                assert_eq!((len, data[off as usize]), (1, expected));
            }
            for game in ["exe3", "exe45", "exe5", "exe6"] {
                assert!(index_from_vol_dat(path, game, &chips).is_none());
            }
            let wrong_ids = BTreeMap::from([(0x137, "prixpowr".to_string()), (0x138, "duo".to_string())]);
            assert!(index_from_vol_dat(path, "exe4", &wrong_ids).is_none());
        }
        // A truncated optional page must not prevent importing the other art.
        std::fs::write(&src, &buf[..buf.len() - 2]).unwrap();
        assert_eq!(compact_vol2(&src, &dst).unwrap(), 2);
        let index = index_from_vol_dat(&dst, "exe4", &chips).unwrap();
        assert!(index.gallery_pictures.contains_key("duo") && !index.gallery_pictures.contains_key("prixpowr"));
        assert!(missing_gallery_art("exe4", Some(&index)));
        assert!(missing_gallery_art("exe4", Some(&HdChipArtIndex::default())));
        assert!(!missing_gallery_art("exe45", None));
        buf[4..8].copy_from_slice(&chip_hash("exe4", 0x137).unwrap().to_le_bytes());
        std::fs::write(&src, buf).unwrap();
        let index = index_from_vol_dat(&src, "exe4", &chips).unwrap();
        assert!(index.entries.contains_key("duo") && !index.gallery_pictures.contains_key("duo"));
        assert!(!missing_gallery_art("exe4", Some(&index)));
    }

    #[test]
    fn compact_vol2_keeps_only_chip_entries() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("full.dat");
        let dst = dir.path().join("compact.dat");
        let h_chip = chip_hash("exe6", 1).unwrap();
        let h_other = 0xDEAD_BEEFu32;
        let payload_other = b"1920x1080 wallpaper bytes";
        let payload_chip = b"fake-chip-png-bytes";
        let header_len = 4 + 2 * 12;
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&h_other.to_le_bytes());
        buf.extend_from_slice(&(header_len as u32).to_le_bytes());
        buf.extend_from_slice(&(payload_other.len() as u32).to_le_bytes());
        buf.extend_from_slice(&h_chip.to_le_bytes());
        buf.extend_from_slice(&((header_len + payload_other.len()) as u32).to_le_bytes());
        buf.extend_from_slice(&(payload_chip.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload_other);
        buf.extend_from_slice(payload_chip);
        std::fs::write(&src, buf).unwrap();

        assert!(is_valid_vol2(&src));
        assert!(!is_valid_vol1(&src));
        let count = compact_vol2(&src, &dst).unwrap();
        assert_eq!(count, 1);
        assert!(is_valid_vol2(&dst));

        let mut chips = BTreeMap::new();
        chips.insert(1, "exe6:cannon".to_string());
        let idx = index_from_vol2(&dst, "exe6", &chips).unwrap();
        let &(off, sz) = idx.entries.get("cannon").unwrap();
        let out_bytes = std::fs::read(&dst).unwrap();
        assert_eq!(&out_bytes[off as usize..off as usize + sz as usize], payload_chip);
    }

    #[test]
    fn compact_vol1_keeps_only_vol1_chip_entries() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("vol1.dat");
        let dst = dir.path().join("vol1_compact.dat");
        let h_exe3 = chip_hash("exe3", 1).unwrap();
        let h_exe6 = chip_hash("exe6", 1).unwrap();
        let payload_exe6 = b"vol2-chip";
        let payload_exe3 = b"exe3-cannon-png";
        let header_len = 4 + 2 * 12;
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&h_exe6.to_le_bytes());
        buf.extend_from_slice(&(header_len as u32).to_le_bytes());
        buf.extend_from_slice(&(payload_exe6.len() as u32).to_le_bytes());
        buf.extend_from_slice(&h_exe3.to_le_bytes());
        buf.extend_from_slice(&((header_len + payload_exe6.len()) as u32).to_le_bytes());
        buf.extend_from_slice(&(payload_exe3.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload_exe6);
        buf.extend_from_slice(payload_exe3);
        std::fs::write(&src, buf).unwrap();

        assert!(is_valid_vol1(&src));
        assert_eq!(compact_vol1(&src, &dst).unwrap(), 1);
        assert!(is_valid_vol1(&dst));
        assert!(!is_valid_vol2(&dst));

        let mut chips = BTreeMap::new();
        chips.insert(1, "exe3:cannon".to_string());
        let idx = index_from_vol_dat(&dst, "exe3", &chips).unwrap();
        let &(off, sz) = idx.entries.get("cannon").unwrap();
        let out_bytes = std::fs::read(&dst).unwrap();
        assert_eq!(&out_bytes[off as usize..off as usize + sz as usize], payload_exe3);
    }

    #[test]
    fn parse_cross_pak_extracts_15_bars_and_swaps_bgra_to_rgba() {
        let mut pak = vec![0u8; CROSS_PAK_MIN_LEN];
        let set_bgra = |pak: &mut [u8], x: usize, y: usize, bgra: [u8; 4]| {
            let off = CROSS_PAK_HEADER_LEN + (y * CROSS_PAK_SHEET_SIDE + x) * 4;
            pak[off..off + 4].copy_from_slice(&bgra);
        };
        // State 0 (selected), Cross 0 at (0, 0)
        set_bgra(&mut pak, 0, 0, [10, 20, 30, 255]);
        // State 1 (marked), Cross 2 at (330, 140)
        set_bgra(&mut pak, 330, 140, [40, 50, 60, 255]);
        // State 2 (unselected), Cross 4 at (330, 350)
        set_bgra(&mut pak, 330, 350, [70, 80, 90, 255]);

        let sheet = parse_cross_pak(&pak).expect("parses 640x640 cross pak");
        assert_eq!(sheet.bars[0].len(), (HD_CROSS_BAR_WIDTH * HD_CROSS_BAR_HEIGHT * 4) as usize);
        // BGRA [10,20,30,255] -> RGBA [30,20,10,255]
        assert_eq!(&sheet.bars[0][..4], &[30, 20, 10, 255]);
        assert_eq!(&sheet.bars[5 + 2][..4], &[60, 50, 40, 255]);
        assert_eq!(&sheet.bars[10 + 4][..4], &[90, 80, 70, 255]);
    }

    fn write_test_zip(path: &Path, entries: &[(&str, &[u8])]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut zip = zip::ZipWriter::new(saito_files::File::create(path).unwrap());
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn stow_cross_archive_handles_arbitrary_filenames_and_extract_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let copies = dir.path().join("copies");
        let mut pak = vec![0u8; CROSS_PAK_MIN_LEN];
        pak[CROSS_PAK_HEADER_LEN..CROSS_PAK_HEADER_LEN + 4].copy_from_slice(&[1, 2, 3, 255]);

        // Opaque Android SAF filename for exe6.dat and exe6f.dat
        let picked_g = dir.path().join("saf_0.dat");
        write_test_zip(&picked_g, &[("exe6/data/ui/cross_en.pak", &pak), ("exe6/data/ui/cross_cs.pak", &pak)]);
        let picked_f = dir.path().join("saf_1.dat");
        write_test_zip(&picked_f, &[("exe6f/data/ui/cross_cs.pak", &pak)]);

        assert!(!has_cross_sheets(None, &copies));
        assert_eq!(stow_cross_archive(&picked_g, &copies).unwrap(), 2);
        // Only Gregar stowed so far -> still incomplete until Falzar is also present.
        assert!(!has_cross_sheets(None, &copies));
        assert_eq!(stow_cross_archive(&picked_f, &copies).unwrap(), 1);
        assert!(has_cross_sheets(None, &copies));

        // Standalone RomSource::Files falls back to copies dir for EXE6 HD cross art.
        let standalone = crate::RomSource::Files(vec![dir.path().to_path_buf()]);
        assert!(extract_cross_art(&standalone).is_none());
        let art = extract_cross_art_with_fallback(&standalone, Some(&copies)).expect("fallback loads cross art");
        assert!(art.sheets.contains_key(&("gregar".to_string(), "en".to_string())));
        assert!(art.sheets.contains_key(&("gregar".to_string(), "zh-Hans".to_string())));
        assert!(art.sheets.contains_key(&("falzar".to_string(), "zh-Hans".to_string())));
        assert_eq!(&art.sheets[&("gregar".to_string(), "zh-Hans".to_string())].bars[0][..4], &[3, 2, 1, 255]);

        // Invalid zip / non-cross zip is rejected.
        let empty = dir.path().join("other.dat");
        write_test_zip(&empty, &[("readme.txt", b"hello")]);
        assert!(stow_cross_archive(&empty, &copies).is_err());
    }

    #[test]
    fn cross_copies_from_collection_and_copies_validate_for_nearby() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("exe").join("data");
        let mut pak = vec![0u8; CROSS_PAK_MIN_LEN];
        pak[CROSS_PAK_HEADER_LEN..CROSS_PAK_HEADER_LEN + 4].copy_from_slice(&[9, 8, 7, 255]);
        write_test_zip(&data.join("exe6.dat"), &[("exe6/data/ui/cross_en.pak", &pak), ("exe6/data/ui/cross_cs.pak", &pak)]);
        write_test_zip(&data.join("exe6f.dat"), &[("exe6f/data/ui/cross_jp.pak", &pak)]);

        let collection = crate::RomSource::at(dir.path()).unwrap();
        let sent = cross_copies(&collection);
        assert_eq!(sent.len(), 3);
        let kept_dir = dir.path().join("received");
        for (name, bytes) in &sent {
            assert!(is_valid_cross_copy(name, bytes), "{name} should validate");
            saito_files::stow(&kept_dir.join(name), bytes.clone()).unwrap();
        }
        // Reject unknown names, wrong internal entry, or truncated pak.
        assert!(!is_valid_cross_copy("cross_exe5_en.zip", &sent[0].1));
        assert!(!is_valid_cross_copy("cross_gregar_en.zip", b"not a zip"));
        let bad_pak_zip = dir.path().join("bad.zip");
        write_test_zip(&bad_pak_zip, &[("cross.pak", &[0u8; 32])]);
        assert!(!is_valid_cross_copy("cross_gregar_en.zip", &std::fs::read(&bad_pak_zip).unwrap()));

        // Re-sending from RomSource::Copies preserves the stowed cross sheets.
        let from_copies = cross_copies(&crate::RomSource::Copies(kept_dir));
        assert_eq!(from_copies.len(), 3);
    }

    #[test]
    fn merged_install_with_vol1_first_finds_vol2_cross_art_and_vol_art_copies() {
        let dir = tempfile::tempdir().unwrap();
        let v1_root = dir.path().join("vol1");
        let v2_root = dir.path().join("vol2");
        let v1_data = v1_root.join("exe").join("data");
        let v2_data = v2_root.join("exe").join("data");
        let mut pak = vec![0u8; CROSS_PAK_MIN_LEN];
        pak[CROSS_PAK_HEADER_LEN..CROSS_PAK_HEADER_LEN + 4].copy_from_slice(&[5, 6, 7, 255]);
        write_test_zip(&v1_data.join("exe3.dat"), &[("exe3/rom_e.srl", &crate::source::testing::fake_rom("A6BE", 0x200))]);
        write_test_zip(&v2_data.join("exe6.dat"), &[("exe6/data/ui/cross_en.pak", &pak)]);
        write_test_zip(&v2_data.join("exe6f.dat"), &[("exe6f/data/ui/cross_en.pak", &pak)]);

        // Write valid vol1.dat and vol2.dat archives (with a wallpaper entry to verify compaction).
        let write_vol = |path: &Path, h: u32, payload: &[u8]| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let header = 4 + 2 * 12;
            let wall = b"big-wallpaper";
            let mut buf = Vec::new();
            buf.extend_from_slice(&2u32.to_le_bytes());
            buf.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
            buf.extend_from_slice(&(header as u32).to_le_bytes());
            buf.extend_from_slice(&(wall.len() as u32).to_le_bytes());
            buf.extend_from_slice(&h.to_le_bytes());
            buf.extend_from_slice(&((header + wall.len()) as u32).to_le_bytes());
            buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            buf.extend_from_slice(wall);
            buf.extend_from_slice(payload);
            std::fs::write(path, buf).unwrap();
        };
        write_vol(&v1_root.join("launcher").join("data").join("vol1.dat"), chip_hash("exe3", 1).unwrap(), b"v1-chip");
        write_vol(&v2_root.join("launcher").join("data").join("vol2.dat"), chip_hash("exe6", 1).unwrap(), b"v2-chip");

        // Primary `data` points to Vol. 1, with Vol. 2 archives merged after it.
        let merged = crate::RomSource::Collection(crate::Install {
            data: v1_data.clone(),
            archives: vec![v1_data.join("exe3.dat"), v2_data.join("exe6.dat"), v2_data.join("exe6f.dat")],
        });
        let empty_copies = dir.path().join("empty_copies");
        assert!(has_cross_sheets(Some(&merged), &empty_copies));
        assert!(extract_cross_art(&merged).is_some());
        assert_eq!(cross_copies(&merged).len(), 2);

        // Nearby `vol_art_copies` compacts both vol1.dat and vol2.dat and validates them.
        let art_copies = vol_art_copies(&merged);
        assert_eq!(art_copies.len(), 2);
        for (name, bytes) in &art_copies {
            assert!(is_valid_vol_copy(name, bytes), "{name} should validate");
            // Truncated payload must be rejected.
            assert!(!is_valid_vol_copy(name, &bytes[..bytes.len() - 1]));
        }
        assert!(!is_valid_vol_copy("vol2.dat", &art_copies[0].1));
        assert!(!is_valid_vol_copy("other.dat", &art_copies[0].1));
    }
}
