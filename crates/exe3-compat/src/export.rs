//! Exporting a `saito_match::Side` to a 64 KiB EXE3 `.sav` file (`S-255`).
//!
//! Uses clean default White / Blue `.raw` save images as base templates so the resulting `.sav`
//! boots cleanly in GBA emulators and netplay tools while carrying the build's exact folder,
//! Regular chip, Style (`0x1881` & `0x1894`), NaviCust layout & grid & compression flags,
//! ModTools EX code (`0x1270`), HP Memories, Regular Memory, and `0x40`-byte `NaviStats` block (`0x5770`).

use crate::save::{FOLDER_SIZE, NAVICUST_PARTS, NAVICUST_SIZE, compute_checksum};
use crate::{Compat, Element, Style, StyleType, Version};
use saito_battle::content::Content;
use saito_battle::setup::GaugeSpeed;
use saito_content_api::{Data, EntryHandle, FieldValue, Registry};
use saito_match::build::Checked;
use saito_match::facts::Stated;
use saito_match::{Side, ids};
use std::sync::Arc;

const SAV_SIZE: usize = 65536;
const IMAGE_SIZE: usize = crate::save::IMAGE_SIZE;

const EVENT_FLAGS: usize = 0x0030;
const COMPRESSED_FLAG_BASE: u16 = 0x1700;
const COMPRESSED_BYTES_START: usize = EVENT_FLAGS + (COMPRESSED_FLAG_BASE as usize / 8); // 0x0310
const COMPRESSED_BYTES_LEN: usize = 26; // flags 0x1700..=0x17CF (part_id 0..=207)

const NAVICUST_EX_CODE: usize = 0x1270;
const NAVICUST: usize = 0x1300;
const FOLDERS: usize = 0x1410;
const STYLE: usize = 0x1881;
const EQUIPPED_FOLDER: usize = 0x1882;
const HELD_STYLE: usize = 0x1894;
const REGULAR_MEMORY: usize = 0x1897;
const REGULAR_CHIP: usize = 0x189C;
const REGULAR_CHIPS: usize = 0x189D;
const HP: usize = 0x18A0;
const MAX_HP: usize = 0x18A2;
const HP_MEMORY_ITEM: usize = 0x1A20;
const NAVICUST_GRID: usize = 0x1D90;
const CHECKSUM: usize = 0x1DD8;
const NAVI_STATS: usize = 0x5770;

const TMPL_WHITE: &[u8] = include_bytes!("../templates/white.raw");
const TMPL_BLUE: &[u8] = include_bytes!("../templates/blue.raw");

fn template_bytes(version: Version) -> &'static [u8] {
    match version {
        Version::White => TMPL_WHITE,
        Version::Blue => TMPL_BLUE,
    }
}

fn parse_style_type(name: &str) -> Result<StyleType, String> {
    match name {
        "normal" => Ok(StyleType::Normal),
        "guts" => Ok(StyleType::Guts),
        "custom" => Ok(StyleType::Custom),
        "team" => Ok(StyleType::Team),
        "shield" => Ok(StyleType::Shield),
        "ground" => Ok(StyleType::Ground),
        "shadow" => Ok(StyleType::Shadow),
        "bug" => Ok(StyleType::Bug),
        other => Err(format!("unknown EXE3 style_type {other:?}")),
    }
}

fn parse_element(name: &str) -> Result<Element, String> {
    match name {
        "null" => Ok(Element::Null),
        "elec" => Ok(Element::Elec),
        "heat" => Ok(Element::Heat),
        "aqua" => Ok(Element::Aqua),
        "wood" => Ok(Element::Wood),
        other => Err(format!("unknown EXE3 style_element {other:?}")),
    }
}

fn program_colors<'a>(content: &'a Content, program: EntryHandle) -> Vec<&'a str> {
    match content
        .defs
        .definitions
        .get(Registry::Entry, &content.defs.entry(program).key)
        .map(|d| d.spec.field("colors"))
    {
        Some(Data::List(colors)) => colors.iter().filter_map(|c| c.str()).collect(),
        _ => Vec::new(),
    }
}

fn record_field<'a>(fields: &'a [(String, Stated)], name: &str) -> Option<&'a Stated> {
    fields.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn set_compressed_flag(image: &mut [u8], part_id: u8) {
    let flag = COMPRESSED_FLAG_BASE + part_id as u16;
    let byte = EVENT_FLAGS + flag as usize / 8;
    let mask = 0x80u8 >> (flag % 8);
    image[byte] |= mask;
}

/// Export `side` as a 64 KiB EXE3 `.sav` for `version`.
pub fn export_sav(
    compat: &Compat,
    content: &Arc<Content>,
    side: &Side,
    version: Version,
    navicust_grid: Option<&[[u8; NAVICUST_SIZE]; NAVICUST_SIZE]>,
) -> Result<Vec<u8>, String> {
    let tmpl = template_bytes(version);
    if tmpl.len() != IMAGE_SIZE {
        return Err(format!("invalid EXE3 {version:?} template size: {}", tmpl.len()));
    }
    let mut image = tmpl.to_vec();

    // Folder 0 equipped (4 bytes per entry: id u16 LE, code u8; NO rotation of Regular chip).
    image[EQUIPPED_FOLDER] = 0;
    let folder = side.folder(content);
    for (slot, entry) in folder.chips.iter().enumerate() {
        let at = FOLDERS + 4 * slot;
        match entry {
            Some(c) => {
                let key = ids::local(&content.defs.chip(c.id).key);
                let chip = compat
                    .chip_entry(key)
                    .ok_or_else(|| format!("EXE3 compat has no chip {key:?}"))?;
                if !chip.is_legal_in(version) {
                    return Err(format!("chip {key:?} is not legal in EXE3 {version:?}"));
                }
                image[at..at + 2].copy_from_slice(&chip.id.to_le_bytes());
                image[at + 2] = c.code.0;
                image[at + 3] = 0;
            }
            None => image[at..at + 4].fill(0),
        }
    }
    let reg = folder.regular.filter(|&r| (r as usize) < FOLDER_SIZE).unwrap_or(0xFF);
    image[REGULAR_CHIP] = reg;
    image[REGULAR_CHIPS] = reg;
    image[REGULAR_CHIPS + 1] = 0xFF;
    image[REGULAR_CHIPS + 2] = 0xFF;

    // Style stored in both equipped Style (`0x1881`) and held Style (`0x1894`).
    let kind = match side.facts.get(content, "style_type") {
        Some(Stated::Variant(Some(name))) => parse_style_type(&name)?,
        _ => StyleType::Normal,
    };
    if let Some(exclusive) = kind.exclusive_version()
        && exclusive != version
    {
        return Err(format!("EXE3 style {:?} is exclusive to {exclusive:?}, cannot export to {version:?}", kind.name()));
    }
    let element = if kind == StyleType::Normal {
        Element::Null
    } else {
        let elem = match side.facts.get(content, "style_element") {
            Some(Stated::Variant(Some(name))) => parse_element(&name)?,
            _ => Element::Null,
        };
        if elem == Element::Null {
            return Err(format!("EXE3 style {:?} requires a non-null style_element", kind.name()));
        }
        elem
    };
    let style = Style { kind, element };
    let packed_style = style.pack();
    image[STYLE] = packed_style;
    image[HELD_STYLE] = packed_style;

    // Base HP, HPMemory count, and Regular Memory.
    let base_hp = match side.facts.get(content, "hp") {
        Some(Stated::Number(n)) => n.clamp(100, 1000) as u16,
        _ => 1000,
    };
    let hp_mem = ((base_hp.saturating_sub(100)) / 20).min(45) as u8;
    image[HP_MEMORY_ITEM] = hp_mem;

    let reg_mb = match side.facts.get(content, "reg_up") {
        Some(Stated::Number(n)) => n.clamp(4, 50) as u8,
        _ => 50,
    };
    image[REGULAR_MEMORY] = reg_mb;

    // NaviCust part list (`0x1300`), 5x5 grid (`0x1D90`), compression event flags (`0x0310..0x032A`).
    image[NAVICUST..NAVICUST + 8 * NAVICUST_PARTS].fill(0);
    image[NAVICUST_GRID..NAVICUST_GRID + NAVICUST_SIZE * NAVICUST_SIZE].fill(0);
    image[COMPRESSED_BYTES_START..COMPRESSED_BYTES_START + COMPRESSED_BYTES_LEN].fill(0);

    let mut has_bugstop = false;
    let mut has_hubbatc = false;
    if let Some(Stated::List(items)) = side.facts.get(content, "navicust_programs") {
        for (idx, item) in items.iter().take(NAVICUST_PARTS).enumerate() {
            let Stated::Record(fields) = item else { continue };
            let Some(Stated::Def(Registry::Entry, Some(h))) = record_field(fields, "program") else {
                continue;
            };
            let program = EntryHandle(*h);
            let key = content.defs.entry(program).id();
            if key == "bugstop" {
                has_bugstop = true;
            } else if key == "hubbatc" {
                has_hubbatc = true;
            }
            let colors = program_colors(content, program);
            let color_name = match record_field(fields, "color") {
                Some(Stated::Variant(Some(c))) => c.as_str(),
                _ => colors.first().copied().unwrap_or_default(),
            };
            let color_idx = colors
                .iter()
                .position(|&c| c == color_name)
                .ok_or_else(|| format!("EXE3 NaviCust {key:?} has no color {color_name:?}"))?;
            let part_id = compat
                .navicust_part_id(key, color_idx)
                .ok_or_else(|| format!("EXE3 compat has no NaviCust part {key:?} color {color_idx}"))?;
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
                return Err(format!("EXE3 NaviCust part {key:?} at ({x}, {y}) rot {rot} is out of bounds"));
            }
            let at = NAVICUST + 8 * idx;
            image[at..at + 8].copy_from_slice(&[part_id, 0, x as u8, y as u8, rot as u8, 0, 0, 0]);
            if compressed {
                set_compressed_flag(&mut image, part_id);
            }
        }
    }
    if let Some(grid) = navicust_grid {
        for (y, row) in grid.iter().enumerate() {
            for (x, &cell) in row.iter().enumerate() {
                image[NAVICUST_GRID + NAVICUST_SIZE * y + x] = cell;
            }
        }
    }

    // Active ModTools EX Code (`0x1270`).
    image[NAVICUST_EX_CODE] = match side.facts.get(content, "navicust_ex_code") {
        Some(Stated::Def(Registry::Entry, Some(h))) => {
            let key = content.defs.entry(EntryHandle(h)).id();
            compat
                .ex_code_id(key)
                .ok_or_else(|| format!("EXE3 compat has no ModTools EX code {key:?}"))?
        }
        _ => 0,
    };

    // NaviStats (`0x5770`, 0x40 B) & effective HP / MaxHP (`0x18A0` / `0x18A2`).
    let mut ns = [0u8; crate::codec::NAVI_STATS];
    ns[0x08] = if style.kind == StyleType::Guts { 1 } else { 0 };
    ns[0x0D] = if style.kind == StyleType::Shadow { 0 } else { 1 };
    ns[0x13] = if style.kind == StyleType::Custom { 6 } else { 5 };
    ns[0x14] = if style.kind == StyleType::Team { 6 } else { 5 };
    ns[0x15] = 1;
    ns[0x1B] = 0xFF;
    ns[0x26] = if style.kind == StyleType::Guts { 2 } else { 1 };

    let mut final_hp = base_hp;
    let checked = Checked::of(content, crate::ROOT, side);
    if let Some(st) = checked.stats() {
        ns[0x01] = u8::from(st.super_armor);
        let shadow_shoes = matches!(st.game_stat(content, "shadow_shoes"), Some(FieldValue::Bool(true)));
        ns[0x02] = if st.float_shoes { 2 } else if shadow_shoes { 1 } else { 0 };
        ns[0x03] = u8::from(st.air_shoes);
        ns[0x04] = u8::from(st.undershirt);
        ns[0x06] = u8::from(matches!(st.game_stat(content, "brake_buster"), Some(FieldValue::Bool(true))));
        ns[0x07] = match st.bugs.buster_blanks {
            0 => 0,
            1..=4 => 2,
            5..=8 => 4,
            _ => 0,
        };
        ns[0x0B] = if st.bugs.buster_blanks > 8 { 0x0F } else { 0 };
        ns[0x08] = if style.kind == StyleType::Guts { (st.attack + 1).min(5) } else { st.attack.min(4) };
        ns[0x09] = st.rapid.min(4);
        ns[0x0A] = st.charge.min(4);
        if let Some(FieldValue::U8(wbug)) = st.game_stat(content, "weapon_bug") {
            ns[0x0C] = wbug.min(3);
        }
        if let Some(FieldValue::U8(wlv)) = st.game_stat(content, "weapon_level") {
            ns[0x0D] = wlv.min(3);
        }
        ns[0x0E] = u8::from(matches!(st.game_stat(content, "brake_charge"), Some(FieldValue::Bool(true))));
        ns[0x0F] = match st.weapons.back_special.map(|w| ids::local(&content.defs.weapon(w).key)) {
            Some("megaman/block") => 2,
            Some("megaman/shield") => 4,
            Some("megaman/reflect") => 6,
            Some("megaman/anti-dmg") => 8,
            _ => 0,
        };
        if let Some(FieldValue::U8(mb)) = st.game_stat(content, "move_bug") {
            ns[0x10] = match mb {
                0 => 0,
                1..=0x40 => 4,
                0x41..=0x80 => 8,
                _ => 12,
            };
        }
        ns[0x11] = match st.bugs.hp_drain {
            32 => 0x1F,
            16 => 0x0F,
            8 => 0x07,
            _ => 0,
        };
        ns[0x12] = st.reg_up.saturating_sub(reg_mb);
        ns[0x13] = st.custom_level.clamp(1, 10);
        ns[0x14] = st.mega_level.clamp(1, 10);
        ns[0x15] = st.giga_level.clamp(1, 10);
        ns[0x16] = match st.bugs.custom_drain {
            32 => 0x1F,
            16 => 0x0F,
            8 => 0x07,
            _ => 0,
        };
        if let Some(FieldValue::U8(sp)) = st.game_stat(content, "stage_panel") {
            ns[0x17] = match sp {
                1 => 0x36,
                2 => 0x37,
                3 => 0x38,
                4 => 0x3A,
                5 => 0x35,
                6 => 0x19,
                7 => 0x13,
                8 => 0x14,
                _ => 0,
            };
        }
        ns[0x18] = match st.gauge_speed {
            GaugeSpeed::Normal => 0,
            GaugeSpeed::Fast => 1,
            GaugeSpeed::Slow => 2,
        };
        ns[0x1C] = match st.support {
            Some(s) if s.rush => 1,
            Some(s) if s.beat => 2,
            Some(s) if s.tango => 3,
            _ => 0,
        };
        ns[0x1E] = u8::from(matches!(st.game_stat(content, "auto_chip"), Some(FieldValue::Bool(true))));
        ns[0x1F] = u8::from(st.bugs.panel_trail_kind == 4);
        ns[0x20] = u8::from(matches!(st.game_stat(content, "dark_license"), Some(FieldValue::Bool(true))));
        ns[0x23] = u8::from(has_bugstop);
        if let Some(FieldValue::U8(m)) = st.game_stat(content, "buster_mult") {
            ns[0x26] = m.clamp(1, 2);
        }
        ns[0x2A] = 0; // FirstBarrier 0x2A is Bug Style's battle-start 100 HP perk only, never Shield Style.
        final_hp = st.max_hp;
        ns[0x2B] = u8::from(has_hubbatc && final_hp < base_hp);
    }

    let base_hp_units = final_hp / 5;
    ns[0x2C..0x2E].copy_from_slice(&base_hp_units.to_le_bytes());
    image[NAVI_STATS..NAVI_STATS + crate::codec::NAVI_STATS].copy_from_slice(&ns);
    image[HP..HP + 2].copy_from_slice(&final_hp.to_le_bytes());
    image[MAX_HP..MAX_HP + 2].copy_from_slice(&final_hp.to_le_bytes());

    // Checksum + 64 KiB `.sav` wrap (unmasked, at offset 0).
    image[CHECKSUM..CHECKSUM + 4].fill(0);
    let csum = compute_checksum(&image, version);
    image[CHECKSUM..CHECKSUM + 4].copy_from_slice(&csum.to_le_bytes());

    let mut sav = vec![0u8; SAV_SIZE];
    sav[..IMAGE_SIZE].copy_from_slice(&image);
    Ok(sav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::navi_stats;
    use crate::save::Save;
    use saito_battle::rules::Fact;
    use saito_content_api::Value;
    use saito_match::build::Builds;
    use saito_match::testing::{PlacedProgram, exe3_content, set_navicust};

    #[test]
    fn exe3_templates_are_valid_saves() {
        assert_eq!(TMPL_WHITE.len(), IMAGE_SIZE);
        assert_eq!(TMPL_BLUE.len(), IMAGE_SIZE);
        assert_eq!(Save::from_image(TMPL_WHITE, Version::White).unwrap().version, Version::White);
        assert_eq!(Save::from_image(TMPL_BLUE, Version::Blue).unwrap().version, Version::Blue);
    }

    #[test]
    fn exe3_white_and_blue_round_trip_with_navicust_ex_code_and_navi_stats() {
        let content = exe3_content();
        let compat = Compat::exe3();
        let builds = Builds::of(&content, "exe3").unwrap();

        // 1. White: Normal + HeatGround.
        for (st, el) in [("normal", "null"), ("ground", "heat")] {
            let mut side = builds.new_build(&content, "white").unwrap();
            side.set_fact(&content, "style_type", &[Fact::Name(st)]).unwrap();
            if st != "normal" {
                side.set_fact(&content, "style_element", &[Fact::Name(el)]).unwrap();
            }
            let sav = export_sav(compat, &content, &side, Version::White, None).unwrap();
            assert_eq!(sav.len(), SAV_SIZE);
            let parsed = Save::read(&sav).unwrap();
            assert_eq!(parsed.version, Version::White);
            assert_eq!(parsed.image()[HELD_STYLE], parsed.style_byte());
            let mut round = Side::fresh(&content, "exe3").unwrap();
            let notes = crate::import::import(compat, &content, "exe3", &mut round, &parsed);
            assert!(notes.is_empty(), "{st}: {notes:?}");
            assert_eq!(round.folder(&content), side.folder(&content));
            assert_eq!(round.facts.get(&content, "style_type"), Some(Stated::Variant(Some(st.into()))));
            assert_eq!(round.facts.get(&content, "style_element"), Some(Stated::Variant(Some(el.into()))));
        }

        // 2. Blue: AquaShadow stats check (shadow_flag == 0).
        let mut shadow = builds.new_build(&content, "blue").unwrap();
        shadow.set_fact(&content, "style_type", &[Fact::Name("shadow")]).unwrap();
        shadow.set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
        let shadow_sav = export_sav(compat, &content, &shadow, Version::Blue, None).unwrap();
        let shadow_parsed = Save::read(&shadow_sav).unwrap();
        assert_eq!(navi_stats(&shadow_parsed.navi_stats()).shadow_flag, 0);

        // 3. Blue WoodCustom with compressed & uncompressed NaviCust, 5x5 grid, ModTools EX code, Regular chip.
        let mut blue = builds.new_build(&content, "blue").unwrap();
        blue.set_fact(&content, "style_type", &[Fact::Name("custom")]).unwrap();
        blue.set_fact(&content, "style_element", &[Fact::Name("wood")]).unwrap();
        let mut folder = blue.folder(&content);
        folder.regular = Some(0);
        blue.set_folder(&content, &folder).unwrap();

        let undersht = ids::entry(&content, "exe3", "navicust_programs", "undersht").unwrap();
        let sprarmor = ids::entry(&content, "exe3", "navicust_programs", "sprarmor").unwrap();
        set_navicust(
            &content,
            &mut blue,
            &[
                PlacedProgram { program: undersht, color: 0, x: 3, y: 3, rotation: 0, compressed: false },
                PlacedProgram { program: sprarmor, color: 0, x: 2, y: 3, rotation: 0, compressed: true },
            ],
            0,
        );
        let mut grid = [[0u8; NAVICUST_SIZE]; NAVICUST_SIZE];
        grid[2][2] = 1;
        grid[2][1] = 2;

        let ex = ids::entry(&content, "exe3", "navicust_ex_codes", "megfldr5").unwrap();
        blue.set_fact(&content, "navicust_ex_code", &[Fact::Value(Value::Def(Registry::Entry, ex.0))]).unwrap();

        let sav = export_sav(compat, &content, &blue, Version::Blue, Some(&grid)).unwrap();
        let parsed = Save::read(&sav).unwrap();
        assert_eq!(parsed.version, Version::Blue);
        assert_eq!(parsed.regular_chip(), Some(0));
        assert_eq!(parsed.regular_memory(), 50);
        assert_eq!(parsed.navicust_ex_code(), Some(0x40));

        let ns = navi_stats(&parsed.navi_stats());
        assert_eq!(ns.custom_level, 6);
        assert_eq!(ns.mega_level, 10);
        assert!(ns.super_armor);
        assert_eq!(ns.shadow_flag, 1);
        assert_eq!(ns.base_hp_units, 200);
        assert_eq!(ns.buster_mult, 1);

        let mut round = Side::fresh(&content, "exe3").unwrap();
        let notes = crate::import::import(compat, &content, "exe3", &mut round, &parsed);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(round.folder(&content), blue.folder(&content));
        assert_eq!(round.facts.get(&content, "navicust_ex_code"), blue.facts.get(&content, "navicust_ex_code"));
        let Some(Stated::List(nc)) = round.facts.get(&content, "navicust_programs") else {
            panic!("missing navicust_programs");
        };
        assert_eq!(nc.len(), 2);
        assert_eq!(record_field(match &nc[0] { Stated::Record(f) => f, _ => unreachable!() }, "compressed"), Some(&Stated::Flag(false)));
        assert_eq!(record_field(match &nc[1] { Stated::Record(f) => f, _ => unreachable!() }, "compressed"), Some(&Stated::Flag(true)));
    }
}
