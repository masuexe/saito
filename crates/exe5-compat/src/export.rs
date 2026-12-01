//! Exporting a `saito_match::Side` to a 64 KiB Japanese EXE5 `.sav` file (`S-173`).
//!
//! Uses clean default JP save images (Team ProtoMan / Team Colonel × Light / Dark) as base templates
//! so the resulting `.sav` boots cleanly in GBA emulators and netplay tools while carrying the build's
//! exact folder, Regular chip, NaviCust layout, Patch Cards, base HP, karma, souls, and auto battle data.

use crate::save::{AUTO_BATTLE_EMPTY, AUTO_BATTLE_PATTERN, AUTO_BATTLE_PATTERNS, AutoBattleBlock, AutoBattlePattern};
use crate::{Compat, Version};
use saito_battle::content::Content;
use saito_content_api::{ChipHandle, Data, EntryHandle, FormHandle, Registry};
use saito_match::facts::Stated;
use saito_match::{Side, ids};

const SAV_SIZE: usize = 65536;
const IMAGE_START: usize = 0x100;
const IMAGE_SIZE: usize = crate::save::IMAGE_SIZE;

const MASK: usize = 0x1A34;
const SHIFT: usize = 0x1A30;
const SP_TIMES: usize = 0x2670;
const NAVI: usize = 0x2941;
const CHECKSUM: usize = 0x29DC;
const EVENT_FLAGS: usize = 0x29F8;
const FOLDERS: usize = 0x2DF4;
const KEY_ITEMS: usize = 0x3DB0;
const NAVICUST_COLOR_BAR: usize = 0x01E8;
const NAVICUST_GRID: usize = 0x4D48;
const NAVICUST: usize = 0x4D6C;
const NAVI_STATS: usize = 0x52A8;
const AUTO_BATTLE: usize = 0x554C;
const CARD_COUNT: usize = 0x79A0;
const CARDS: usize = 0x79D0;
const MAX_CARDS: usize = 0x30;

const TMPL_LIGHT_PROTO_JP: &[u8] = include_bytes!("../templates/light_protoman_jp.raw");
const TMPL_DARK_PROTO_JP: &[u8] = include_bytes!("../templates/dark_protoman_jp.raw");
const TMPL_LIGHT_COLONEL_JP: &[u8] = include_bytes!("../templates/light_colonel_jp.raw");
const TMPL_DARK_COLONEL_JP: &[u8] = include_bytes!("../templates/dark_colonel_jp.raw");

/// Convert a Saito NaviCust color name to EXE5's color bar byte (`1..=6`).
pub fn color_bar_byte(name: &str) -> Option<u8> {
    match name {
        "white" => Some(1),
        "yellow" => Some(2),
        "pink" => Some(3),
        "red" => Some(4),
        "blue" => Some(5),
        "green" => Some(6),
        _ => None,
    }
}

fn template_bytes(version: Version, dark: bool) -> &'static [u8] {
    match (version, dark) {
        (Version::Protoman, false) => TMPL_LIGHT_PROTO_JP,
        (Version::Protoman, true) => TMPL_DARK_PROTO_JP,
        (Version::Colonel, false) => TMPL_LIGHT_COLONEL_JP,
        (Version::Colonel, true) => TMPL_DARK_COLONEL_JP,
    }
}

fn set_event_flag(image: &mut [u8], flag: u16, on: bool) {
    let byte = EVENT_FLAGS + (flag >> 3) as usize;
    let mask = 0x80u8 >> (flag & 7);
    if on {
        image[byte] |= mask;
    } else {
        image[byte] &= !mask;
    }
}

fn program_colors<'a>(content: &'a Content, program: EntryHandle) -> Vec<&'a str> {
    match content.defs.definitions.get(Registry::Entry, &content.defs.entry(program).key).map(|d| d.spec.field("colors")) {
        Some(Data::List(colors)) => colors.iter().filter_map(|c| c.str()).collect(),
        _ => Vec::new(),
    }
}

fn record_field<'a>(fields: &'a [(String, Stated)], name: &str) -> Option<&'a Stated> {
    fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

/// Export `side` as a 64 KiB Japanese EXE5 `.sav` for `version`.
pub fn export_sav(
    compat: &Compat,
    content: &Content,
    side: &Side,
    version: Version,
    navicust_grid: Option<&[[u8; 5]; 5]>,
    color_bar: &[u8],
) -> Result<Vec<u8>, String> {
    let karma = match side.facts.get(content, "karma") {
        Some(Stated::Number(n)) => n.clamp(0, 1000) as u16,
        _ => 1000,
    };
    let dark = karma < 470;
    let tmpl = template_bytes(version, dark);
    if tmpl.len() != IMAGE_SIZE {
        return Err(format!("invalid EXE5 template size: {}", tmpl.len()));
    }
    let mut image = tmpl.to_vec();

    // MegaMan operated (all allowed EXE5 export rulesets operate MegaMan).
    image[NAVI] = 0;

    // Folder 0 equipped.
    image[NAVI_STATS + 0x2D] = 0;
    let folder = side.folder(content);
    for (slot, entry) in folder.chips.iter().enumerate() {
        let packed = match entry {
            Some(c) => {
                let key = ids::local(&content.defs.chip(c.id).key);
                let id = compat.chip_entry(key).ok_or_else(|| format!("EXE5 compat has no chip {key:?}"))?.id;
                ((c.code.0 as u16) << 9) | (id & 0x1FF)
            }
            None => 0u16,
        };
        let at = FOLDERS + 2 * slot;
        image[at..at + 2].copy_from_slice(&packed.to_le_bytes());
    }
    image[NAVI_STATS + 0x2E] = folder.regular.filter(|&r| r < 30).unwrap_or(0xFF);

    // MegaMan stats & karma.
    image[NAVI_STATS + 0x44..NAVI_STATS + 0x46].copy_from_slice(&karma.to_le_bytes());
    if let Some(Stated::Number(hp)) = side.facts.get(content, "hp") {
        let hp = hp.clamp(1, 1000) as u16;
        image[NAVI_STATS + 0x3E..NAVI_STATS + 0x40].copy_from_slice(&hp.to_le_bytes());
    }
    if let Some(Stated::Number(reg)) = side.facts.get(content, "reg_up") {
        image[NAVI_STATS + 0x09] = reg.clamp(0, 99) as u8;
    }
    if let Some(Stated::Flag(sun)) = side.facts.get(content, "sun") {
        image[NAVI_STATS + 0x22] = u8::from(sun);
    }

    // Soul Unison, Chaos Unison, and owned souls.
    let owned_souls: Vec<u8> = match side.facts.get(content, "souls") {
        Some(stated) => stated
            .defs()
            .into_iter()
            .filter_map(|h| {
                let key = ids::local(&content.defs.form(FormHandle(h)).key);
                compat.form_number(key)
            })
            .collect(),
        None => Vec::new(),
    };
    set_event_flag(&mut image, crate::save::SOUL_UNISON_FLAG, !owned_souls.is_empty());
    let chaos = match side.facts.get(content, "chaos_unison") {
        Some(Stated::Flag(on)) => on,
        _ => !owned_souls.is_empty(),
    };
    set_event_flag(&mut image, crate::save::CHAOS_UNISON_FLAG, chaos);
    for n in crate::save::SOULS {
        if let Some(flag) = version.soul_flag(n) {
            set_event_flag(&mut image, flag, owned_souls.contains(&n));
        }
    }

    // NaviCust expansions, list, compression flags, materialized 5x5 grid, and color bar.
    let expansions = match side.facts.get(content, "navicust_expansions") {
        Some(Stated::Number(n)) => n.clamp(0, 2) as u8,
        _ => 2,
    };
    image[KEY_ITEMS + crate::save::EXP_MEMORY as usize] = expansions;
    image[NAVICUST..NAVICUST + 8 * crate::save::NAVICUST_PARTS].fill(0);
    image[NAVICUST_GRID..NAVICUST_GRID + 0x24].fill(0);
    image[NAVICUST_COLOR_BAR..NAVICUST_COLOR_BAR + 6].fill(0);
    for part_id in 0..=255u16 {
        set_event_flag(&mut image, crate::save::COMPRESSED_FLAG + part_id, false);
    }
    if let Some(Stated::List(items)) = side.facts.get(content, "navicust_programs") {
        for (idx, item) in items.iter().take(crate::save::NAVICUST_PARTS).enumerate() {
            let Stated::Record(fields) = item else { continue };
            let Some(Stated::Def(Registry::Entry, Some(h))) = record_field(fields, "program") else { continue };
            let program = EntryHandle(*h);
            let key = content.defs.entry(program).id();
            let colors = program_colors(content, program);
            let color_name = match record_field(fields, "color") {
                Some(Stated::Variant(Some(c))) => c.as_str(),
                _ => colors.first().copied().unwrap_or_default(),
            };
            let color_idx = colors.iter().position(|&c| c == color_name).ok_or_else(|| format!("EXE5 NaviCust {key:?} has no color {color_name:?}"))?;
            let part_id = compat.navicust_part_id(key, color_idx).ok_or_else(|| format!("EXE5 compat has no NaviCust part {key:?} color {color_idx}"))?;
            let x = match record_field(fields, "x") {
                Some(Stated::Number(n)) => *n - 1,
                _ => 0,
            };
            let y = match record_field(fields, "y") {
                Some(Stated::Number(n)) => *n - 1,
                _ => 0,
            };
            let rot = match record_field(fields, "rotation") {
                Some(Stated::Number(n)) => *n,
                _ => 0,
            };
            let compressed = matches!(record_field(fields, "compressed"), Some(Stated::Flag(true)));
            if !(0..=4).contains(&x) || !(0..=4).contains(&y) || !(0..=3).contains(&rot) {
                return Err(format!("EXE5 NaviCust part {key:?} at ({x}, {y}) rot {rot} is out of bounds"));
            }
            let at = NAVICUST + 8 * idx;
            image[at..at + 8].copy_from_slice(&[part_id, 0, x as u8, y as u8, rot as u8, u8::from(compressed), 0, 0]);
            if compressed {
                set_event_flag(&mut image, crate::save::COMPRESSED_FLAG + part_id as u16, true);
            }
        }
    }
    if let Some(grid) = navicust_grid {
        for (y, row) in grid.iter().enumerate() {
            for (x, &cell) in row.iter().enumerate() {
                image[NAVICUST_GRID + 5 * y + x] = cell;
            }
        }
    }
    for (slot, &b) in color_bar.iter().take(6).enumerate() {
        image[NAVICUST_COLOR_BAR + slot] = b;
    }

    // Patch cards.
    image[CARD_COUNT] = 0;
    image[CARDS..CARDS + MAX_CARDS].fill(0);
    if let Some(Stated::List(items)) = side.facts.get(content, "patch_cards") {
        let mut count = 0usize;
        for item in items.iter().take(MAX_CARDS) {
            let Some(&h) = item.defs().first() else { continue };
            let key = content.defs.entry(EntryHandle(h)).id();
            let num = compat.patch_card_number(key).ok_or_else(|| format!("EXE5 compat has no patch card {key:?}"))?;
            image[CARDS + count] = num & 0x7F;
            count += 1;
        }
        image[CARD_COUNT] = count as u8;
    }

    // Auto Battle Data (42 places + 8 pattern records).
    let mut places = [AUTO_BATTLE_EMPTY; crate::save::AUTO_BATTLE_PLACES];
    if let Some(Stated::List(items)) = side.facts.get(content, "auto_battle_places") {
        for (i, item) in items.iter().take(crate::save::AUTO_BATTLE_PLACES).enumerate() {
            let Stated::Record(fields) = item else { continue };
            places[i] = if matches!(record_field(fields, "zero"), Some(Stated::Flag(true))) {
                0
            } else if let Some(Stated::Number(pat)) = record_field(fields, "pattern") {
                if *pat >= 1 && (*pat as usize) <= AUTO_BATTLE_PATTERNS {
                    AUTO_BATTLE_PATTERN | ((*pat - 1) as u16)
                } else {
                    AUTO_BATTLE_EMPTY
                }
            } else if let Some(Stated::Def(Registry::Chip, Some(h))) = record_field(fields, "chip") {
                let key = ids::local(&content.defs.chip(ChipHandle(*h)).key);
                compat.chip_entry(key).map_or(AUTO_BATTLE_EMPTY, |c| c.id)
            } else {
                AUTO_BATTLE_EMPTY
            };
        }
    }
    let blank_pattern = AutoBattlePattern { dx: -1, dy: -1, chips: [AUTO_BATTLE_EMPTY; 5], score: 0xFFFF_FFFF };
    let mut patterns = [blank_pattern; AUTO_BATTLE_PATTERNS];
    if let Some(Stated::List(items)) = side.facts.get(content, "auto_battle_records") {
        for (i, item) in items.iter().take(AUTO_BATTLE_PATTERNS).enumerate() {
            let Stated::Record(fields) = item else { continue };
            let dx = match record_field(fields, "dx") {
                Some(Stated::Number(n)) => *n as i8,
                _ => -1,
            };
            let dy = match record_field(fields, "dy") {
                Some(Stated::Number(n)) => *n as i8,
                _ => -1,
            };
            let score = match record_field(fields, "score") {
                Some(Stated::Number(n)) => *n as u32,
                _ => 0xFFFF_FFFF,
            };
            let mut chips = [AUTO_BATTLE_EMPTY; 5];
            if let Some(Stated::List(chip_items)) = record_field(fields, "chips") {
                for (k, c_item) in chip_items.iter().take(5).enumerate() {
                    let Stated::Record(cf) = c_item else { continue };
                    chips[k] = if matches!(record_field(cf, "zero"), Some(Stated::Flag(true))) {
                        0
                    } else if let Some(Stated::Def(Registry::Chip, Some(h))) = record_field(cf, "chip") {
                        let key = ids::local(&content.defs.chip(ChipHandle(*h)).key);
                        compat.chip_entry(key).map_or(AUTO_BATTLE_EMPTY, |c| c.id)
                    } else {
                        AUTO_BATTLE_EMPTY
                    };
                }
            }
            patterns[i] = AutoBattlePattern { dx, dy, chips, score };
        }
    }
    let block = AutoBattleBlock { places, patterns };
    image[AUTO_BATTLE..AUTO_BATTLE + crate::save::AUTO_BATTLE_SIZE].copy_from_slice(&block.bytes());

    // SP deletion times (only overwrite if explicitly stated on side).
    if let Some(Stated::List(items)) = side.facts.get(content, "sp_times")
        && !items.is_empty()
    {
        for item in items {
            let Stated::Record(fields) = item else { continue };
            let Some(Stated::Def(Registry::Chip, Some(h))) = record_field(&fields, "chip") else { continue };
            let Some(Stated::Number(frames)) = record_field(&fields, "frames") else { continue };
            let key = ids::local(&content.defs.chip(ChipHandle(*h)).key);
            if let Some(&slot) = compat.records.sp_slots.get(key)
                && (slot as usize) < crate::save::SP_SLOTS
            {
                let at = SP_TIMES + 2 * slot as usize;
                image[at..at + 2].copy_from_slice(&((*frames).clamp(0, 0xFFFF) as u16).to_le_bytes());
            }
        }
    }

    // Checksum + mask + wrap into 64 KiB .sav at 0x100.
    image[SHIFT..SHIFT + 4].fill(0);
    image[CHECKSUM..CHECKSUM + 4].fill(0);
    let sum: u32 = image.iter().map(|&b| b as u32).sum();
    let checksum = sum.wrapping_add(match version {
        Version::Protoman => 0x72,
        Version::Colonel => 0x18,
    });
    image[CHECKSUM..CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());

    let mask_word: [u8; 4] = image[MASK..MASK + 4].try_into().unwrap();
    for b in &mut image {
        *b ^= mask_word[0];
    }
    image[MASK..MASK + 4].copy_from_slice(&mask_word);

    let mut sav = vec![0u8; SAV_SIZE];
    sav[IMAGE_START..IMAGE_START + IMAGE_SIZE].copy_from_slice(&image);
    Ok(sav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::build::Builds;
    use saito_match::testing::exe5_content;

    #[test]
    fn all_exe5_templates_produce_valid_round_trip_saves() {
        let content = exe5_content();
        let compat = Compat::exe5();
        let builds = Builds::of(&content, "exe5").unwrap();
        for (version, name) in [(Version::Protoman, "protoman"), (Version::Colonel, "colonel")] {
            let side = builds.new_build(&content, name).unwrap();
            let sav = export_sav(compat, &content, &side, version, None, &[]).unwrap();
            assert_eq!(sav.len(), SAV_SIZE);
            let parsed = crate::save::Save::read(&sav).unwrap();
            assert_eq!(parsed.version(), version);
            assert!(parsed.japanese());
            let mut round = Side::fresh(&content, "exe5").unwrap();
            let notes = crate::import::import(compat, &content, "exe5", &mut round, &parsed);
            assert!(notes.is_empty(), "{name}: {notes:?}");
            assert_eq!(round.folder(&content), side.folder(&content));
            assert_eq!(round.facts.get(&content, "souls"), side.facts.get(&content, "souls"));
        }
    }
}
