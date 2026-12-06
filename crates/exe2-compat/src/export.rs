//! Exporting a `saito_match::Side` to a 64 KiB EXE2 `.sav` file (`S-255`).
//!
//! Uses a clean base `.raw` save image so the resulting `.sav` boots cleanly in GBA emulators
//! and netplay tools while carrying the build's exact folder, Regular chip, Style, HP Memories,
//! Regular Memory, and Buster upgrade levels across both dual-slot SRAM copies (`0x0000` & `0x4000`).

use crate::save::{FOLDER_SIZE, MIRROR_OFFSET, compute_checksum};
use crate::{Compat, Element, Style, StyleType};
use saito_battle::content::Content;
use saito_match::facts::Stated;
use saito_match::{Side, ids};

const SAV_SIZE: usize = 65536;
const IMAGE_SIZE: usize = crate::save::IMAGE_SIZE;

const FOLDERS: usize = 0x0AB0;
const STYLE: usize = 0x0DC1;
const EQUIPPED_FOLDER: usize = 0x0DC2;
const EFFECTIVE_BUSTER: usize = 0x0DD4;
const REGULAR_MEMORY: usize = 0x0DD7;
const REGULAR_CHIP: usize = 0x0DDC;
const REGULAR_CHIPS: usize = 0x0DDD;
const HP: usize = 0x0DE0;
const EFFECTIVE_MAX_HP: usize = 0x0DE2;
const HP_MEMORY_ITEM: usize = 0x0EE0;
const OWNED_STYLES: usize = 0x0F00;
const OWNED_STYLES_LEN: usize = 26;
const RAW_BUSTER: usize = 0x1128;
const RAW_CUR_HP: usize = 0x1130;
const RAW_MAX_HP: usize = 0x1132;
const CHECKSUM: usize = 0x114C;

const TMPL_DEFAULT: &[u8] = include_bytes!("../templates/default.raw");

fn parse_style_type(name: &str) -> Result<StyleType, String> {
    match name {
        "normal" => Ok(StyleType::Normal),
        "guts" => Ok(StyleType::Guts),
        "custom" => Ok(StyleType::Custom),
        "team" => Ok(StyleType::Team),
        "shield" => Ok(StyleType::Shield),
        "hub" => Ok(StyleType::Hub),
        other => Err(format!("unknown EXE2 style_type {other:?}")),
    }
}

fn parse_element(name: &str) -> Result<Element, String> {
    match name {
        "null" => Ok(Element::Null),
        "elec" => Ok(Element::Elec),
        "heat" => Ok(Element::Heat),
        "aqua" => Ok(Element::Aqua),
        "wood" => Ok(Element::Wood),
        other => Err(format!("unknown EXE2 style_element {other:?}")),
    }
}

fn buster_raw_level(side: &Side, content: &Content, field: &str) -> u8 {
    match side.facts.get(content, field) {
        Some(Stated::Number(n)) => n.clamp(1, 5) as u8 - 1,
        _ => 4,
    }
}

/// Export `side` as a dual-slot 64 KiB EXE2 `.sav`.
pub fn export_sav(compat: &Compat, content: &Content, side: &Side) -> Result<Vec<u8>, String> {
    if TMPL_DEFAULT.len() != IMAGE_SIZE {
        return Err(format!("invalid EXE2 template size: {}", TMPL_DEFAULT.len()));
    }
    let mut image = TMPL_DEFAULT.to_vec();

    // Folder 0 equipped (`0x0AB0`, 30 × 4 B: id: u16 LE, code: u16 LE).
    image[EQUIPPED_FOLDER] = 0;
    let folder = side.folder(content);
    for (slot, entry) in folder.chips.iter().enumerate() {
        let at = FOLDERS + 4 * slot;
        match entry {
            Some(c) => {
                let key = ids::local(&content.defs.chip(c.id).key);
                let id = compat
                    .chip_entry(key)
                    .ok_or_else(|| format!("EXE2 compat has no chip {key:?}"))?
                    .id;
                image[at..at + 2].copy_from_slice(&id.to_le_bytes());
                image[at + 2..at + 4].copy_from_slice(&(c.code.0 as u16).to_le_bytes());
            }
            None => image[at..at + 4].fill(0),
        }
    }
    let reg = folder.regular.filter(|&r| (r as usize) < FOLDER_SIZE).unwrap_or(0xFF);
    image[REGULAR_CHIP] = reg;
    image[REGULAR_CHIPS] = reg;
    image[REGULAR_CHIPS + 1] = 0xFF;
    image[REGULAR_CHIPS + 2] = 0xFF;

    // Active Style & Owned Styles (`KeyItem[0x80..=0x99]`).
    let kind = match side.facts.get(content, "style_type") {
        Some(Stated::Variant(Some(name))) => parse_style_type(&name)?,
        _ => StyleType::Normal,
    };
    let (element, level) = match kind {
        StyleType::Normal | StyleType::Hub => (Element::Null, 1u8),
        _ => {
            let elem = match side.facts.get(content, "style_element") {
                Some(Stated::Variant(Some(name))) => parse_element(&name)?,
                _ => Element::Null,
            };
            if elem == Element::Null {
                return Err(format!("EXE2 style {:?} requires a non-null style_element", kind.name()));
            }
            let lvl = match side.facts.get(content, "style_level") {
                Some(Stated::Number(n)) => n.clamp(1, 3) as u8,
                _ => 3,
            };
            (elem, lvl)
        }
    };
    let style = Style { kind, element, level };
    image[STYLE] = style.pack();
    image[OWNED_STYLES..OWNED_STYLES + OWNED_STYLES_LEN].fill(0);
    image[OWNED_STYLES] = 1; // Normal always owned.
    match style.kind {
        StyleType::Normal => {}
        StyleType::Hub => image[OWNED_STYLES + 25] = 1,
        other => image[OWNED_STYLES + 5 * (other as usize) + (style.element as usize)] = style.level,
    }

    // HP & HP Memories.
    let raw_max_hp = match side.facts.get(content, "hp") {
        Some(Stated::Number(n)) => n.clamp(100, 1000) as u16,
        _ => 1000,
    };
    let hp_mem = ((raw_max_hp.saturating_sub(100)) / 20).min(45) as u8;
    let eff_hp = if style.kind == StyleType::Hub { raw_max_hp >> 1 } else { raw_max_hp };
    image[RAW_CUR_HP..RAW_CUR_HP + 2].copy_from_slice(&raw_max_hp.to_le_bytes());
    image[RAW_MAX_HP..RAW_MAX_HP + 2].copy_from_slice(&raw_max_hp.to_le_bytes());
    image[HP..HP + 2].copy_from_slice(&eff_hp.to_le_bytes());
    image[EFFECTIVE_MAX_HP..EFFECTIVE_MAX_HP + 2].copy_from_slice(&eff_hp.to_le_bytes());
    image[HP_MEMORY_ITEM] = hp_mem;

    // Regular Memory.
    let reg_mb = match side.facts.get(content, "reg_up") {
        Some(Stated::Number(n)) => n.clamp(4, 50) as u8,
        _ => 50,
    };
    image[REGULAR_MEMORY] = reg_mb;

    // Raw & Effective Buster (AE2E RecalcEffectivePlayerStats 0x080248D0).
    let raw_atk = buster_raw_level(side, content, "buster_attack");
    let raw_rpd = buster_raw_level(side, content, "buster_rapid");
    let raw_chg = buster_raw_level(side, content, "buster_charge");
    image[RAW_BUSTER..RAW_BUSTER + 3].copy_from_slice(&[raw_atk, raw_rpd, raw_chg]);
    let (eff_atk, eff_rpd, eff_chg) = if matches!(style.kind, StyleType::Guts | StyleType::Hub) {
        ((raw_atk + 1) * 2 - 1, 0, raw_chg)
    } else {
        (raw_atk, raw_rpd, raw_chg)
    };
    image[EFFECTIVE_BUSTER..EFFECTIVE_BUSTER + 3].copy_from_slice(&[eff_atk, eff_rpd, eff_chg]);

    // Checksum + Dual-Slot 64 KiB `.sav` (`0x0000` + mirror `0x4000`).
    image[CHECKSUM..CHECKSUM + 4].fill(0);
    let csum = compute_checksum(&image);
    image[CHECKSUM..CHECKSUM + 4].copy_from_slice(&csum.to_le_bytes());

    let mut sav = vec![0u8; SAV_SIZE];
    sav[..IMAGE_SIZE].copy_from_slice(&image);
    sav[MIRROR_OFFSET..MIRROR_OFFSET + IMAGE_SIZE].copy_from_slice(&image);
    Ok(sav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::Save;
    use saito_battle::rules::Fact;
    use saito_content_api::Value;
    use saito_match::build::{Builds, Checked};
    use saito_match::testing::exe2_content;

    #[test]
    fn exe2_styles_and_regular_chip_round_trip_to_dual_slot_sav() {
        assert_eq!(TMPL_DEFAULT.len(), IMAGE_SIZE);
        Save::from_image(TMPL_DEFAULT).unwrap();

        let content = exe2_content();
        let compat = Compat::exe2();
        let builds = Builds::of(&content, "exe2").unwrap();

        let cases: [(&str, &str, i64, (u8, u8, u8), u16); 4] = [
            ("normal", "null", 1, (4, 4, 4), 1000),
            ("custom", "aqua", 3, (4, 4, 4), 1000),
            ("guts", "heat", 2, (9, 0, 4), 1000),
            ("hub", "null", 1, (9, 0, 4), 500),
        ];

        for (style_type, style_elem, style_lvl, expected_eff_buster, expected_eff_hp) in cases {
            let mut side = builds.new_build(&content, "").unwrap();
            side.set_fact(&content, "style_type", &[Fact::Name(style_type)]).unwrap();
            if style_type != "normal" && style_type != "hub" {
                side.set_fact(&content, "style_element", &[Fact::Name(style_elem)]).unwrap();
                side.set_fact(&content, "style_level", &[Fact::Value(Value::Int(style_lvl))]).unwrap();
            }
            let mut folder = side.folder(&content);
            folder.regular = Some(0); // Cannon A (16 MB <= 50 RegMB)
            side.set_folder(&content, &folder).unwrap();

            let sav = export_sav(compat, &content, &side).unwrap();
            assert_eq!(sav.len(), SAV_SIZE);
            assert_eq!(&sav[..IMAGE_SIZE], &sav[MIRROR_OFFSET..MIRROR_OFFSET + IMAGE_SIZE]);

            let parsed = Save::read(&sav).unwrap();
            assert_eq!(parsed.effective_buster(), expected_eff_buster, "{style_type}");
            assert_eq!((parsed.hp(), parsed.effective_max_hp(), parsed.base_max_hp()), (expected_eff_hp, expected_eff_hp, 1000));
            assert_eq!((parsed.regular_chip(), parsed.folder_regular_chip(0), parsed.regular_memory()), (Some(0), Some(0), 50));

            // Also verify mirror slot recovers independently when slot 0 is corrupted.
            let mut mirror_only = sav.clone();
            mirror_only[0] ^= 0xFF;
            assert_eq!(Save::read(&mirror_only).unwrap(), parsed);

            let mut round = Side::fresh(&content, "exe2").unwrap();
            let notes = crate::import::import(compat, &content, "exe2", &mut round, &parsed);
            assert!(notes.is_empty(), "{style_type}: {notes:?}");
            assert_eq!(round.folder(&content), side.folder(&content));
            assert_eq!(round.facts.get(&content, "style_type"), Some(Stated::Variant(Some(style_type.into()))));
            assert_eq!(round.facts.get(&content, "style_element"), Some(Stated::Variant(Some(style_elem.into()))));
            assert_eq!(round.facts.get(&content, "style_level"), Some(Stated::Number(style_lvl)));
            assert_eq!(round.facts.get(&content, "hp"), Some(Stated::Number(1000)));
            assert_eq!(round.facts.get(&content, "reg_up"), Some(Stated::Number(50)));
            assert_eq!(round.facts.get(&content, "buster_attack"), Some(Stated::Number(5)));
            assert_eq!(round.facts.get(&content, "buster_rapid"), Some(Stated::Number(5)));
            assert_eq!(round.facts.get(&content, "buster_charge"), Some(Stated::Number(5)));
            let checked = Checked::of(&content, "exe2", &round);
            assert!(checked.problems.is_empty(), "{style_type}: {:?}", checked.problems);
        }
    }
}
