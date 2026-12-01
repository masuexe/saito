//! Exporting a `saito_match::Side` to a 64 KiB Japanese EXE4 `.sav` file (`S-173`).
//!
//! Uses clean default JP save images (Red Sun / Blue Moon × Light / Dark) as base templates so the
//! resulting `.sav` boots cleanly in GBA emulators and netplay tools while carrying the build's exact
//! folder, Regular chip, NaviCust layout, Mod Cards, base HP, karma, souls, and auto battle data.

use crate::{Compat, Version};
use saito_battle::content::Content;
use saito_content_api::{Data, EntryHandle, FormHandle, Registry};
use saito_match::facts::Stated;
use saito_match::{Side, ids};

const SAV_SIZE: usize = 65536;
const IMAGE_SIZE: usize = crate::save::IMAGE_SIZE;

const MASK: usize = 0x1554;
const SHIFT: usize = 0x1550;
const CHECKSUM: usize = 0x21E8;
const EQUIPPED_FOLDER: usize = 0x2132;
const REGULAR_MEMORY: usize = 0x2148;
const REGULAR_CHIP: usize = 0x214C;
const REGULAR_CHIPS: usize = 0x214D;
const BASE_MAX_HP: usize = 0x21CA;
const RIVAL_WINS: usize = 0x21D6;
const EVENT_FLAGS: usize = 0x2248;
const FOLDERS: usize = 0x262C;
const NAVICUST_COLOR_BAR: usize = 0x0190;
const NAVICUST_GRID: usize = 0x4540;
const NAVICUST: usize = 0x4564;
const PATCH_CARDS_ON: usize = 0x464C;
const PATCH_CARDS_OFF: usize = 0x4653;
const NAVI_STATS: usize = 0x4E60;
const AUTO_BATTLE: usize = 0x5064;

const DOUBLE_SOUL_FLAG: u16 = 0x14;

const TMPL_LIGHT_RS_JP: &[u8] = include_bytes!("../templates/light_hp_1000_rs_jp.raw");
const TMPL_DARK_RS_JP: &[u8] = include_bytes!("../templates/dark_hp_997_rs_jp.raw");
const TMPL_LIGHT_BM_JP: &[u8] = include_bytes!("../templates/light_hp_1000_bm_jp.raw");
const TMPL_DARK_BM_JP: &[u8] = include_bytes!("../templates/dark_hp_997_bm_jp.raw");

/// Convert a Saito NaviCust color name to EXE4's color bar byte (`1..=6`).
pub fn color_bar_byte(name: &str) -> Option<u8> {
    match name {
        "white" => Some(1),
        "pink" => Some(2),
        "yellow" => Some(3),
        "red" => Some(4),
        "blue" => Some(5),
        "green" => Some(6),
        _ => None,
    }
}

fn template_bytes(version: Version, dark: bool) -> &'static [u8] {
    match (version, dark) {
        (Version::RedSun, false) => TMPL_LIGHT_RS_JP,
        (Version::RedSun, true) => TMPL_DARK_RS_JP,
        (Version::BlueMoon, false) => TMPL_LIGHT_BM_JP,
        (Version::BlueMoon, true) => TMPL_DARK_BM_JP,
    }
}

fn set_event_flag(image: &mut [u8], flag: u16, on: bool) {
    let byte = EVENT_FLAGS + (flag as usize / 8);
    let mask = 0x80u8 >> (flag % 8);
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

/// Export `side` as a 64 KiB Japanese EXE4 `.sav` for `version`.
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
        return Err(format!("invalid EXE4 template size: {}", tmpl.len()));
    }
    let mut image = tmpl.to_vec();

    // Folder 0 equipped.
    image[EQUIPPED_FOLDER] = 0;
    let folder = side.folder(content);
    let mut packed = [0xFFFFu16; crate::save::FOLDER_SIZE];
    for (slot, entry) in folder.chips.iter().enumerate() {
        let Some(c) = entry else { continue };
        let key = ids::local(&content.defs.chip(c.id).key);
        let id = compat.chip_entry(key).ok_or_else(|| format!("EXE4 compat has no chip {key:?}"))?.id;
        packed[slot] = ((c.code.0 as u16) << 9) | (id & 0x1FF);
    }
    if let Some(r) = folder.regular.map(|r| r as usize).filter(|&r| r < crate::save::FOLDER_SIZE) {
        // EXE4 keeps the Regular chip in slot 0 and shifts entries 0..r right by one.
        packed[..=r].rotate_right(1);
        image[REGULAR_CHIP] = r as u8;
        image[REGULAR_CHIPS] = r as u8;
    } else {
        image[REGULAR_CHIP] = 0xFF;
        image[REGULAR_CHIPS] = 0xFF;
    }
    for (i, v) in packed.iter().enumerate() {
        let at = FOLDERS + 2 * i;
        image[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    // Stats & karma.
    image[NAVI_STATS + 0x36..NAVI_STATS + 0x38].copy_from_slice(&karma.to_le_bytes());
    if let Some(Stated::Number(hp)) = side.facts.get(content, "hp") {
        let hp = hp.clamp(1, 1000) as u16;
        image[BASE_MAX_HP..BASE_MAX_HP + 2].copy_from_slice(&hp.to_le_bytes());
    }
    if let Some(Stated::Number(reg)) = side.facts.get(content, "reg_up") {
        let reg = reg.clamp(4, 54) as u8;
        image[REGULAR_MEMORY] = reg.saturating_sub(4);
    }
    if let Some(Stated::Number(rw)) = side.facts.get(content, "rival_wins") {
        let rw = rw.clamp(-100, 100) as i16;
        image[RIVAL_WINS..RIVAL_WINS + 2].copy_from_slice(&rw.to_le_bytes());
    }
    if let Some(Stated::Flag(sun)) = side.facts.get(content, "sun") {
        image[NAVI_STATS + 0x29] = u8::from(sun);
    }

    // Double Soul & souls.
    let double_soul = match side.facts.get(content, "double_soul") {
        Some(Stated::Flag(on)) => on,
        _ => true,
    };
    set_event_flag(&mut image, DOUBLE_SOUL_FLAG, double_soul);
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
    for n in 1..=12u8 {
        if let Some(flag) = version.soul_flag(n) {
            set_event_flag(&mut image, flag, owned_souls.contains(&n));
        }
    }

    // NaviCust list, materialized 5x5 grid, and color bar.
    image[NAVICUST..NAVICUST + 8 * crate::save::NAVICUST_PARTS].fill(0);
    image[NAVICUST_GRID..NAVICUST_GRID + 0x24].fill(0);
    image[NAVICUST_COLOR_BAR..NAVICUST_COLOR_BAR + 6].fill(0);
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
            let color_idx = colors.iter().position(|&c| c == color_name).ok_or_else(|| format!("EXE4 NaviCust {key:?} has no color {color_name:?}"))?;
            let part_id = compat.navicust_part_id(key, color_idx).ok_or_else(|| format!("EXE4 compat has no NaviCust part {key:?} color {color_idx}"))?;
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
                return Err(format!("EXE4 NaviCust part {key:?} at ({x}, {y}) rot {rot} is out of bounds"));
            }
            let at = NAVICUST + 8 * idx;
            image[at..at + 8].copy_from_slice(&[part_id, 0, x as u8, y as u8, rot as u8, u8::from(compressed), 0, 0]);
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

    // Patch cards (7 slots, ON/OFF arrays).
    image[PATCH_CARDS_ON..PATCH_CARDS_ON + crate::save::PATCH_CARD_SLOTS].fill(0xFF);
    image[PATCH_CARDS_OFF..PATCH_CARDS_OFF + crate::save::PATCH_CARD_SLOTS].fill(0xFF);
    if let Some(Stated::List(items)) = side.facts.get(content, "patch_cards") {
        for item in items {
            let Stated::Record(fields) = item else { continue };
            let Some(Stated::Def(Registry::Entry, Some(h))) = record_field(&fields, "card") else { continue };
            let Some(Stated::Number(slot)) = record_field(&fields, "slot") else { continue };
            let slot = *slot as usize;
            if slot >= crate::save::PATCH_CARD_SLOTS {
                continue;
            }
            let key = content.defs.entry(EntryHandle(*h)).id();
            let num = compat.patch_card_number(key).ok_or_else(|| format!("EXE4 compat has no patch card {key:?}"))?;
            image[PATCH_CARDS_ON + slot] = num;
        }
    }

    // Auto Battle Data (42 places).
    for i in 0..crate::save::AUTO_BATTLE_PLACES {
        let at = AUTO_BATTLE + 2 * i;
        image[at..at + 2].copy_from_slice(&crate::save::AUTO_BATTLE_EMPTY.to_le_bytes());
    }
    if let Some(Stated::List(places)) = side.facts.get(content, "auto_battle_places") {
        for (i, place) in places.iter().take(crate::save::AUTO_BATTLE_PLACES).enumerate() {
            let Stated::Record(fields) = place else { continue };
            let raw = if matches!(record_field(fields, "zero"), Some(Stated::Flag(true))) {
                0u16
            } else if let Some(Stated::Number(pat)) = record_field(fields, "pattern") {
                if *pat >= 1 && (*pat as usize) <= crate::save::AUTO_BATTLE_PATTERNS {
                    crate::save::AUTO_BATTLE_PATTERN | ((*pat - 1) as u16)
                } else {
                    crate::save::AUTO_BATTLE_EMPTY
                }
            } else if let Some(Stated::Def(Registry::Chip, Some(h))) = record_field(fields, "chip") {
                let key = ids::local(&content.defs.chip(saito_content_api::ChipHandle(*h)).key);
                compat.chip_entry(key).map_or(crate::save::AUTO_BATTLE_EMPTY, |c| c.id)
            } else {
                crate::save::AUTO_BATTLE_EMPTY
            };
            let at = AUTO_BATTLE + 2 * i;
            image[at..at + 2].copy_from_slice(&raw.to_le_bytes());
        }
    }

    // Unshifted JP checksum + 64 KiB .sav wrap with XOR mask.
    image[SHIFT..SHIFT + 4].fill(0);
    image[CHECKSUM..CHECKSUM + 4].fill(0);
    let raw_sum: u32 = image.iter().map(|&b| b as u32).sum();
    let start = match version {
        Version::RedSun => 0x16u32,
        Version::BlueMoon => 0x22u32,
    };
    let checksum = (raw_sum - image[0] as u32).wrapping_add(start);
    image[CHECKSUM..CHECKSUM + 4].copy_from_slice(&checksum.to_le_bytes());

    let mask_word: [u8; 4] = image[MASK..MASK + 4].try_into().unwrap();
    for b in &mut image {
        *b ^= mask_word[0];
    }
    image[MASK..MASK + 4].copy_from_slice(&mask_word);

    let mut sav = vec![0u8; SAV_SIZE];
    sav[..IMAGE_SIZE].copy_from_slice(&image);
    Ok(sav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_match::build::Builds;
    use saito_match::testing::exe4_content;

    #[test]
    fn all_exe4_templates_produce_valid_round_trip_saves() {
        let content = exe4_content();
        let compat = Compat::exe4();
        let builds = Builds::of(&content, "exe4").unwrap();
        for (version, name) in [(Version::RedSun, "redsun"), (Version::BlueMoon, "bluemoon")] {
            let side = builds.new_build(&content, name).unwrap();
            let sav = export_sav(compat, &content, &side, version, None, &[]).unwrap();
            assert_eq!(sav.len(), SAV_SIZE);
            let parsed = crate::save::Save::read(&sav).unwrap();
            assert_eq!(parsed.version, version);
            let mut round = Side::fresh(&content, "exe4").unwrap();
            let notes = crate::import::import(compat, &content, "exe4", &mut round, &parsed);
            assert!(notes.is_empty(), "{name}: {notes:?}");
            assert_eq!(round.folder(&content), side.folder(&content));
            assert_eq!(round.facts.get(&content, "souls"), side.facts.get(&content, "souls"));
        }
    }
}
