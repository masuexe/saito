//! Importing a verified EXE1 SRAM image into a match side.

use crate::save::Save;
use crate::{Armor, Compat, ROOT, setup};
use saito_battle::content::{ChipCode, Content};
use saito_battle::custom::FolderChip;
use saito_battle::rules::Fact;
use saito_content_api::Value;
use saito_match::{Folder, Side, ids};

/// Preserve the active folder's slot numbers, leaving an editable gap for
/// entries this pack cannot use. The app applies its battle defaults later.
pub fn import(
    compat: &Compat,
    content: &Content,
    side: &mut Side,
    save: &Save,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    let navi = ids::navi(content, ROOT, "megaman").ok_or("EXE1 has no MegaMan")?;
    side.set_navi(content, navi)?;
    let armor = save.armor().unwrap_or_else(|| {
        notes.push("unrecognized EXE1 armor, using Normal".into());
        Armor::Normal
    });
    side.set_fact(content, "armor", &[setup::armor_fact(armor)])?;
    let (attack, rapid, charge) = save.buster_levels();
    for (name, value) in [
        ("hp", save.max_hp()),
        ("buster_attack", u16::from(attack)),
        ("buster_rapid", u16::from(rapid)),
        ("buster_charge", u16::from(charge)),
    ] {
        side.set_fact(content, name, &[Fact::Value(Value::Int(i64::from(value)))])?;
    }

    let mut folder = Folder::EMPTY;
    for (i, entry) in save.folder().into_iter().enumerate() {
        let Some(entry) = entry else {
            notes.push(format!(
                "EXE1 folder slot {} has an empty chip or invalid code",
                i + 1
            ));
            continue;
        };
        let code = ChipCode(entry.code);
        let chip = compat
            .chip_key(u16::from(entry.id))
            .and_then(|key| ids::chip(content, ROOT, key));
        // PAs and internal chips have no folder codes in EXE1.
        if let Some(chip) = chip.filter(|&id| content.chip(id).codes.contains(&code)) {
            folder.chips[i] = Some(FolderChip::new(chip, code));
        } else {
            notes.push(format!(
                "EXE1 folder slot {} cannot use chip {:#04x} {}",
                i + 1,
                entry.id,
                code.letter()
            ));
        }
    }
    side.set_folder(content, &folder)?;
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{FOLDER_SIZE, IMAGE_SIZE, NAME_JP, compute_checksum};
    use saito_match::facts::Stated;

    fn save(armor: u8, slots: &[[u8; 2]]) -> Save {
        let mut image = vec![0u8; IMAGE_SIZE];
        image[0x03FC..0x0410].copy_from_slice(NAME_JP);
        image[0x0224..0x0228].copy_from_slice(&[1, 2, 3, armor]);
        image[0x022E..0x0230].copy_from_slice(&240u16.to_le_bytes());
        for (i, slot) in image[0x01C0..0x01FC].chunks_exact_mut(2).enumerate() {
            slot.copy_from_slice(slots.get(i).unwrap_or(&[1, 0]));
        }
        let sum = compute_checksum(&image);
        image[0x03F0..0x03F4].copy_from_slice(&sum.to_le_bytes());
        Save::read(&image).unwrap()
    }

    #[test]
    fn every_folder_chip_and_code_round_trips_by_rom_number() {
        let content = saito_match::testing::exe1_content();
        let tables = Compat::exe1();
        let mut slots = Vec::new();
        for entry in tables.chips.values() {
            for code in &entry.codes {
                slots.push([u8::try_from(entry.id).unwrap(), code.as_bytes()[0] - b'A']);
            }
        }
        assert_eq!(slots.len(), 127 * 5 + 49);
        for group in slots.chunks(FOLDER_SIZE) {
            let mut side = Side::fresh(&content, ROOT).unwrap();
            let original = save(0, group);
            let notes = import(tables, &content, &mut side, &original).unwrap();
            assert!(notes.is_empty(), "{notes:?}");
            let folder = side.folder(&content);
            let exported = crate::export::export_sav(tables, &content, &side).unwrap();
            assert_eq!(Save::read(&exported).unwrap().folder(), original.folder());
            for (c, &[id, code]) in folder.chips().zip(group) {
                let key = ids::local(&content.defs.chip(c.id).key);
                assert_eq!(tables.chip_key(u16::from(id)), Some(key));
                assert_eq!(c.code.0, code);
            }
        }
    }

    #[test]
    fn armor_and_upgrade_levels_are_read_before_battle_defaults() {
        let content = saito_match::testing::exe1_content();
        for (raw, armor) in [
            (0, "normal"),
            (1, "normal"),
            (2, "heat"),
            (3, "aqua"),
            (4, "wood"),
        ] {
            let mut side = Side::fresh(&content, ROOT).unwrap();
            let notes = import(Compat::exe1(), &content, &mut side, &save(raw, &[])).unwrap();
            assert_eq!(notes.len(), usize::from(raw == 1));
            assert_eq!(
                side.facts.get(&content, "armor"),
                Some(Stated::Variant(Some(armor.into())))
            );
            for (name, expected) in [
                ("hp", 240),
                ("buster_attack", 2),
                ("buster_rapid", 3),
                ("buster_charge", 4),
            ] {
                assert_eq!(
                    side.facts.get(&content, name),
                    Some(Stated::Number(expected))
                );
            }
        }
    }

    #[test]
    fn missing_internal_pa_and_invalid_codes_leave_only_their_own_slots_empty() {
        let content = saito_match::testing::exe1_content();
        let mut side = Side::fresh(&content, ROOT).unwrap();
        // Buster, unused, PA, invalid placeholder, unknown, '*', Cannon Z, Roll R.
        let save = save(
            0,
            &[
                [0, 0],
                [66, 0],
                [237, 1],
                [239, 3],
                [255, 1],
                [1, 26],
                [1, 25],
                [160, 17],
            ],
        );
        let notes = import(Compat::exe1(), &content, &mut side, &save).unwrap();
        assert_eq!(notes.len(), 7);
        let folder = side.folder(&content);
        assert!(folder.chips[..7].iter().all(Option::is_none));
        assert_eq!(
            folder.chips[7],
            Some(FolderChip::new(
                ids::chip(&content, ROOT, "roll").unwrap(),
                ChipCode(17)
            ))
        );
        assert_eq!(folder.chips().count(), FOLDER_SIZE - 7);
    }
}
