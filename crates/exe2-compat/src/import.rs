//! Importing an EXE2 `.sav` file ([`crate::save`]) into a [`saito_match::Side`]:
//! MegaMan, active Style (`style_type`, `style_element`, `style_level` from `+0x0DC1`),
//! equipped 30-chip folder (`+0x0AB0 + 0x78 * equipped_folder`), Regular chip
//! (`+0x0DDC` / `+0x0DDD..+0x0DDF`), HP Memories (`hp`), Regular Memory (`reg_up`), and
//! Buster upgrade levels (`buster_attack`, `buster_rapid`, `buster_charge`).

use crate::Compat;
use crate::save::{FOLDERS_COUNT, Save};
use saito_battle::content::{ChipCode, Content};
use saito_battle::custom::FolderChip;
use saito_battle::rules::Fact;
use saito_content_api::Value;
use saito_match::{Folder, Side, ids};

/// Read an EXE2 save from `file`: accepts signed `.sav` SRAM dumps (`32KB`/`64KB`,
/// checking both `0x0000` and `0x4000` mirror slots), exact signed `0x3A78`-byte
/// save images, or unsigned raw `0x3A78`-byte dumps bearing `"ROCKMANEXE2 20011016"`.
pub fn read(file: &[u8]) -> Result<Save, String> {
    Save::read(file).or_else(|e| Save::from_image(file).map_err(|_| e))
}

/// Populate `side` (of a match of `game`, an EXE2 pack) from an EXE2 `save`,
/// returning human-readable notes for anything skipped or left out.
pub fn import(compat: &Compat, content: &Content, game: &str, side: &mut Side, save: &Save) -> Vec<String> {
    let mut notes = Vec::new();
    match ids::navi(content, game, "megaman") {
        Some(navi) => {
            if let Err(e) = side.set_navi(content, navi) {
                notes.push(format!("the save's navi is left out: {e}"));
            }
        }
        None => notes.push(format!("{game} has no MegaMan: the side keeps its navi")),
    }

    let mut left_out: Vec<String> = Vec::new();
    let mut state = |side: &mut Side, field: &str, values: &[Fact]| {
        if saito_match::facts::takes(content, field)
            && let Err(e) = side.set_fact(content, field, values)
        {
            left_out.push(format!("the save's {field} is left out: {e}"));
        }
    };

    match save.style() {
        Some(style) => {
            state(side, "style_type", &[Fact::Name(style.kind.name())]);
            state(side, "style_element", &[Fact::Name(style.element.name())]);
            state(side, "style_level", &[Fact::Value(Value::Int(style.level as i64))]);
        }
        None => {
            notes.push(format!("the save's style byte {:#04x} is invalid: left at normal/null", save.style_byte()));
            state(side, "style_type", &[Fact::Name("normal")]);
            state(side, "style_element", &[Fact::Name("null")]);
            state(side, "style_level", &[Fact::Value(Value::Int(3))]);
        }
    }

    let equipped = save.equipped_folder();
    if equipped >= FOLDERS_COUNT {
        notes.push(format!("the save's equipped folder index {equipped} is out of range (0..{FOLDERS_COUNT}): folder left empty"));
        if let Err(e) = side.set_folder(content, &Folder::EMPTY) {
            notes.push(format!("the save's folder is left out: {e}"));
        }
    } else {
        let raw_folder = save.folder(equipped);
        let mut chips = [None; 30];
        let mut nameless: Vec<u16> = Vec::new();
        for (slot, c) in chips.iter_mut().zip(raw_folder) {
            let Some(c) = c else { continue };
            match compat.chip_key(c.id).and_then(|k| ids::chip(content, game, k)) {
                Some(chip) => *slot = Some(FolderChip::new(chip, ChipCode(c.code))),
                None => nameless.push(c.id),
            }
        }
        if !nameless.is_empty() {
            let numbers: Vec<String> = nameless.iter().map(|n| format!("{n:#05x}")).collect();
            notes.push(format!(
                "the save's folder holds chip numbers {game} has no chip for ({}): their entries are left empty",
                numbers.join(", ")
            ));
        }
        let mut regular = save
            .folder_regular_chip(equipped)
            .or_else(|| save.regular_chip())
            .map(|i| i as u8);
        if let Some(r) = regular
            && chips[r as usize].is_none()
        {
            if let Some(orig) = raw_folder[r as usize] {
                notes.push(format!(
                    "the save's Regular chip (slot {r}, chip {:#05x}) is not in {game}: Regular chip cleared",
                    orig.id
                ));
            }
            regular = None;
        }
        if let Err(e) = side.set_folder(content, &Folder { chips, regular, tags: None }) {
            notes.push(format!("the save's folder is left out: {e}"));
        }
    }

    state(side, "hp", &[Fact::Value(Value::Int(save.base_max_hp() as i64))]);
    state(side, "reg_up", &[Fact::Value(Value::Int(save.regular_memory() as i64))]);
    let (atk, rpd, chg) = save.buster_levels();
    state(side, "buster_attack", &[Fact::Value(Value::Int(atk as i64))]);
    state(side, "buster_rapid", &[Fact::Value(Value::Int(rpd as i64))]);
    state(side, "buster_charge", &[Fact::Value(Value::Int(chg as i64))]);

    notes.extend(left_out);
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{IMAGE_SIZE, MIRROR_OFFSET, NAME, compute_checksum};
    use crate::{Element, Style, StyleType};
    use saito_match::build::Checked;
    use saito_match::facts::Stated;
    use std::sync::{Arc, OnceLock};

    fn exe2_content() -> Arc<Content> {
        static EXE2: OnceLock<Arc<Content>> = OnceLock::new();
        EXE2.get_or_init(|| saito_match::testing::exe2_content()).clone()
    }

    fn build_save(style: Style, equipped: u8, regular: u8, sram_size: usize, in_mirror: bool) -> Vec<u8> {
        let mut img = vec![0u8; IMAGE_SIZE];
        img[0x1198..0x1198 + 20].copy_from_slice(NAME);
        img[0x0DC1] = style.pack();
        img[0x0DC2] = equipped;
        img[0x0DD7] = 50; // 50 MB Regular Memory
        img[0x0DDC] = regular;
        img[0x0DDD..0x0DE0].fill(0xFF);
        if (equipped as usize) < 3 {
            img[0x0DDD + equipped as usize] = regular;
        }
        let eff_hp: u16 = if style.kind == StyleType::Hub { 500 } else { 1000 };
        img[0x0DE0..0x0DE2].copy_from_slice(&eff_hp.to_le_bytes());
        img[0x0DE2..0x0DE4].copy_from_slice(&eff_hp.to_le_bytes());
        img[0x0EE0] = 45; // 100 + 20 * 45 = 1000 raw HP
        img[0x1128..0x112B].copy_from_slice(&[4, 4, 4]); // 5/5/5 Buster upgrades
        img[0x1130..0x1132].copy_from_slice(&1000u16.to_le_bytes());
        img[0x1132..0x1134].copy_from_slice(&1000u16.to_le_bytes());

        let compat = Compat::exe2();
        let cannon = compat.chip_entry("cannon").unwrap().id;
        let sword = compat.chip_entry("sword").unwrap().id;
        let areagrab = compat.chip_entry("areagrab").unwrap().id;
        let firegspl = compat.chip_entry("firegspl").unwrap().id;
        let invis3 = compat.chip_entry("invis3").unwrap().id;
        let recov300 = compat.chip_entry("recov300").unwrap().id;
        let fbase = 0x0AB0 + 0x78 * (equipped as usize);
        let write_chip = |buf: &mut [u8], slot: usize, id: u16, code: u8| {
            let at = fbase + 4 * slot;
            buf[at..at + 2].copy_from_slice(&id.to_le_bytes());
            buf[at + 2..at + 4].copy_from_slice(&(code as u16).to_le_bytes());
        };
        write_chip(&mut img, 0, cannon, 0); // Cannon A
        write_chip(&mut img, 1, sword, 18); // Sword S
        write_chip(&mut img, 2, areagrab, 26); // AreaGrab *
        write_chip(&mut img, 3, firegspl, 23); // FireGspl X
        for slot in 4..9 {
            write_chip(&mut img, slot, invis3, 26); // 5x Invis3 *
        }
        for slot in 9..14 {
            write_chip(&mut img, slot, recov300, 17); // 5x Recov300 R
        }
        for slot in 14..18 {
            write_chip(&mut img, slot, cannon, 26); // +4x Cannon * (total 5x Cannon)
        }
        for slot in 18..22 {
            write_chip(&mut img, slot, sword, 26); // +4x Sword * (total 5x Sword)
        }
        for slot in 22..26 {
            write_chip(&mut img, slot, areagrab, 26); // +4x AreaGrab * (total 5x AreaGrab)
        }
        let wideswrd = compat.chip_entry("wideswrd").unwrap().id;
        for slot in 26..30 {
            write_chip(&mut img, slot, wideswrd, 26); // 4x WideSwrd *
        }

        let csum = compute_checksum(&img);
        img[0x114C..0x1150].copy_from_slice(&csum.to_le_bytes());

        let mut sram = vec![0u8; sram_size.max(if in_mirror { MIRROR_OFFSET + IMAGE_SIZE } else { IMAGE_SIZE })];
        let dst = if in_mirror { MIRROR_OFFSET } else { 0 };
        sram[dst..dst + IMAGE_SIZE].copy_from_slice(&img);
        sram
    }

    #[test]
    fn imports_aqua_custom_v3_sram_mirror_and_hub_style_save_cleanly() {
        let content = exe2_content();
        let compat = Compat::exe2();

        // 1. 64KB SRAM dump with primary slot corrupted and valid mirror at +0x4000, AquaCustom V3, Regular slot 2.
        let sram = build_save(
            Style { kind: StyleType::Custom, element: Element::Aqua, level: 3 },
            1,
            2,
            0x10000,
            true,
        );
        let save = read(&sram).unwrap();
        let mut side = Side::fresh(&content, "exe2").unwrap();
        let notes = import(compat, &content, "exe2", &mut side, &save);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(side.facts.get(&content, "style_type"), Some(Stated::Variant(Some("custom".into()))));
        assert_eq!(side.facts.get(&content, "style_element"), Some(Stated::Variant(Some("aqua".into()))));
        assert_eq!(side.facts.get(&content, "style_level"), Some(Stated::Number(3)));
        assert_eq!(side.facts.get(&content, "hp"), Some(Stated::Number(1000)));
        assert_eq!(side.facts.get(&content, "reg_up"), Some(Stated::Number(50)));
        assert_eq!(side.facts.get(&content, "buster_attack"), Some(Stated::Number(5)));
        assert_eq!(side.facts.get(&content, "buster_rapid"), Some(Stated::Number(5)));
        assert_eq!(side.facts.get(&content, "buster_charge"), Some(Stated::Number(5)));

        let folder = side.folder(&content);
        assert_eq!(folder.regular, Some(2));
        let named = |c: Option<FolderChip>| c.map(|c| (ids::local(&content.defs.chip(c.id).key).to_string(), c.code.letter()));
        assert_eq!(
            [named(folder.chips[0]), named(folder.chips[1]), named(folder.chips[2]), named(folder.chips[3])],
            [
                Some(("cannon".into(), 'A')),
                Some(("sword".into(), 'S')),
                Some(("areagrab".into(), '*')),
                Some(("firegspl".into(), 'X')),
            ]
        );
        let checked = Checked::of(&content, "exe2", &side);
        assert!(checked.problems.is_empty(), "{:?}", checked.problems);
        assert_eq!(checked.stats().map(|s| (s.hp, s.element, s.custom_level, s.mega_level)), Some((1000, 2, 7, 5)));

        // 2. HubStyle raw 0x3A78 image: halves HP to 500, grants 10 hand slots, 8 Navi cap, FirstBarrier, SuperArmor!
        let hub_bytes = build_save(
            Style { kind: StyleType::Hub, element: Element::Null, level: 1 },
            0,
            0, // Cannon A (16 MB <= 50 RegMB) as Regular chip
            IMAGE_SIZE,
            false,
        );
        let hub_save = read(&hub_bytes).unwrap();
        let mut hub_side = Side::fresh(&content, "exe2").unwrap();
        let hub_notes = import(compat, &content, "exe2", &mut hub_side, &hub_save);
        assert!(hub_notes.is_empty(), "{hub_notes:?}");
        let hub_checked = Checked::of(&content, "exe2", &hub_side);
        assert!(hub_checked.problems.is_empty(), "{:?}", hub_checked.problems);
        let st = hub_checked.stats().unwrap();
        assert_eq!((st.hp, st.element, st.custom_level, st.mega_level, st.super_armor, st.rapid), (500, 0, 10, 8, true, 0));
        assert!(st.first_barrier.is_some(), "HubStyle must start with FirstBarrier");
    }

    #[test]
    fn gracefully_notes_unknown_chip_and_clears_invalid_regular_slot() {
        let content = exe2_content();
        let compat = Compat::exe2();
        let mut buf = build_save(
            Style { kind: StyleType::Guts, element: Element::Heat, level: 2 },
            0,
            1,
            IMAGE_SIZE,
            false,
        );
        // Overwrite slot 1 (also Regular slot) with unknown chip ID 0x01FF and re-sign.
        buf[0x0AB0 + 4..0x0AB0 + 6].copy_from_slice(&0x01FFu16.to_le_bytes());
        let csum = compute_checksum(&buf);
        buf[0x114C..0x1150].copy_from_slice(&csum.to_le_bytes());

        let save = read(&buf).unwrap();
        let mut side = Side::fresh(&content, "exe2").unwrap();
        let notes = import(compat, &content, "exe2", &mut side, &save);
        assert!(notes.iter().any(|n| n.contains("0x1ff")), "{notes:?}");
        assert!(notes.iter().any(|n| n.contains("Regular chip")), "{notes:?}");
        assert_eq!(side.folder(&content).regular, None);
    }
}
