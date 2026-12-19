//! Importing a verified EXE4.5 (`BR4J`) save file into a match side.

use crate::save::{ActionSlot, Save};
use crate::{Compat, ROOT, navi_key};
use saito_battle::content::{ChipCode, Content};
use saito_battle::custom::FolderChip;
use saito_battle::rules::Fact;
use saito_content_api::Value;
use saito_match::{Folder, Side, ids};

/// Read an EXE4.5 `.sav` file or an unmasked, unshifted raw save image.
///
/// Preserves checksum rejection for corrupted `.sav` files (both masked and `mask == 0`)
/// while accepting unmasked raw images (such as `Save::image()` with a non-zero mask byte
/// or zero-checksum templates).
pub fn read(file: &[u8]) -> Result<Save, String> {
    match Save::read(file) {
        Ok(save) => Ok(save),
        Err(err) => {
            if file.len() >= crate::save::IMAGE_SIZE
                && file[0x3C84] == 0
                && file[0x4B88..0x4B8C] != [0; 4]
            {
                return Err(err);
            }
            Save::from_image(file).map_err(|_| err)
        }
    }
}

/// Import the currently operated navi, its Controller-3 R/L action loadout,
/// stats, and 30-slot folder from `save` into `side`.
///
/// The app's `Builds::as_built` subsequently resets `hp`, `buster_attack`,
/// `buster_rapid`, and `buster_charge` to competitive defaults.
pub fn import(compat: &Compat, content: &Content, side: &mut Side, save: &Save) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();

    let raw_navi = save.current_navi();
    let (navi_slot, key) = match navi_key(raw_navi) {
        Some(key) => (raw_navi, key),
        None => {
            notes.push(format!("unrecognized EXE4.5 navi ID {raw_navi}, using MegaMan"));
            (0, "megaman")
        }
    };
    let navi = ids::navi(content, ROOT, key).ok_or_else(|| format!("EXE4.5 has no navi {key:?}"))?;
    side.set_navi(content, navi)?;

    let (action_r, action_l) = match (save.action_r(navi_slot), save.action_l(navi_slot)) {
        (Some(r), Some(l)) if r != l => (r, l),
        (Some(r), _) => {
            let fallback_l = if r == ActionSlot::Buster { ActionSlot::Charge } else { ActionSlot::Buster };
            notes.push(format!(
                "invalid or duplicate EXE4.5 R/L actions for {key}, using {} / {}",
                r.as_str(),
                fallback_l.as_str()
            ));
            (r, fallback_l)
        }
        (None, Some(l)) => {
            let fallback_r = if l == ActionSlot::Charge { ActionSlot::Buster } else { ActionSlot::Charge };
            notes.push(format!(
                "invalid EXE4.5 R action for {key}, using {} / {}",
                fallback_r.as_str(),
                l.as_str()
            ));
            (fallback_r, l)
        }
        (None, None) => {
            notes.push(format!("invalid EXE4.5 R/L actions for {key}, using charge / buster"));
            (ActionSlot::Charge, ActionSlot::Buster)
        }
    };
    side.set_fact(content, "action_r", &[Fact::Name(action_r.as_str())])?;
    side.set_fact(content, "action_l", &[Fact::Name(action_l.as_str())])?;

    if let Some(hp) = save.max_hp(navi_slot)
        && hp > 0
    {
        side.set_fact(content, "hp", &[Fact::Value(Value::Int(i64::from(hp)))])?;
    }
    if let Some(attack) = save.buster_ups(navi_slot).or_else(|| save.buster_attack(navi_slot)) {
        side.set_fact(content, "buster_attack", &[Fact::Value(Value::Int(i64::from(attack)))])?;
    }
    side.set_fact(content, "buster_rapid", &[Fact::Value(Value::Int(0))])?;
    side.set_fact(content, "buster_charge", &[Fact::Value(Value::Int(0))])?;

    let mut folder = Folder::EMPTY;
    let raw_folder = save.folder(navi_slot).unwrap_or([None; crate::save::FOLDER_SIZE]);
    for (i, entry) in raw_folder.into_iter().enumerate() {
        let Some(entry) = entry else {
            notes.push(format!("EXE4.5 folder slot {} is empty", i + 1));
            continue;
        };
        let code = ChipCode(entry.code);
        let chip = compat
            .card(entry.id)
            .filter(|(_, expected_code)| *expected_code == code)
            .and_then(|(key, _)| ids::chip(content, ROOT, key))
            .filter(|&id| content.chip(id).codes.contains(&code));
        if let Some(chip) = chip {
            folder.chips[i] = Some(FolderChip::new(chip, code));
        } else {
            notes.push(format!(
                "EXE4.5 folder slot {} cannot use chip {:#05x} code {}",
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
    use crate::save::{IMAGE_SIZE, NAME, compute_checksum};
    use saito_match::facts::Stated;

    fn make_save(navi: u8, r: u8, l: u8, chips: &[(u16, u8)]) -> Save {
        let mut img = vec![0u8; IMAGE_SIZE];
        img[0x4BA8..0x4BA8 + NAME.len()].copy_from_slice(NAME);
        img[0x4AD1] = navi;
        let idx = usize::from(navi);
        if idx < crate::save::NAVI_SLOTS {
            let fbase = 0x7500 + idx * 0x3C;
            for (i, &(id, code)) in chips.iter().take(30).enumerate() {
                let packed = (id & 0x1FF) | (u16::from(code) << 9);
                img[fbase + 2 * i..fbase + 2 * i + 2].copy_from_slice(&packed.to_le_bytes());
            }
            let sbase = 0x8530 + idx * 0x40;
            img[sbase + 0x05] = 2;
            img[sbase + 0x23] = navi;
            img[sbase + 0x30..sbase + 0x32].copy_from_slice(&1000u16.to_le_bytes());
            img[sbase + 0x32..sbase + 0x34].copy_from_slice(&1000u16.to_le_bytes());
            img[sbase + 0x34..sbase + 0x36].copy_from_slice(&1000u16.to_le_bytes());
            img[sbase + 0x38] = r;
            img[sbase + 0x39] = l;
            img[0x61CC + idx * 0x30 + 0x22] = 2;
        }
        let csum = compute_checksum(&img, 0);
        img[0x4B88..0x4B8C].copy_from_slice(&csum.to_le_bytes());
        Save::read(&img).unwrap()
    }

    #[test]
    fn imports_navi_actions_and_30_chip_folder() {
        let content = saito_match::testing::exe45_content();
        let compat = Compat::from_toml(include_str!("../../../content/exe45/compat/chips.toml")).unwrap();
        let chips: Vec<(u16, u8)> = (0..30).map(|i| ([1, 2, 4, 15, 55, 114, 117, 133, 137, 138][i % 10], 0)).collect();
        let save = make_save(7, 1, 2, &chips);
        let mut side = Side::fresh(&content, ROOT).unwrap();
        let notes = import(&compat, &content, &mut side, &save).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(side.stated_navi(&content), ids::navi(&content, ROOT, "protoman"));
        assert_eq!(side.facts.get(&content, "action_r"), Some(Stated::Variant(Some("shield".into()))));
        assert_eq!(side.facts.get(&content, "action_l"), Some(Stated::Variant(Some("charge".into()))));
        assert_eq!(side.facts.get(&content, "hp"), Some(Stated::Number(1000)));
        assert_eq!(side.facts.get(&content, "buster_attack"), Some(Stated::Number(2)));
        let folder = side.folder(&content);
        assert_eq!(folder.chips().count(), 30);
        assert_eq!(folder.regular, None);
        assert_eq!(folder.tags, None);
    }

    #[test]
    fn read_accepts_unmasked_raw_image_and_rejects_corrupted_zero_mask_save() {
        let mut raw = make_save(7, 1, 2, &[(55, 0)]).image().to_vec();
        // Simulate an unmasked image carrying a non-zero mask word at 0x3C84.
        raw[0x3C84..0x3C88].copy_from_slice(&[0x4D, 0x7C, 0xB2, 0x5F]);
        let parsed = read(&raw).expect("unmasked raw image with non-zero mask byte must read");
        assert_eq!(parsed.current_navi(), 7);
        assert_eq!(parsed.action_r(7), Some(ActionSlot::Shield));

        // Corrupted mask-0 save (valid signature, non-zero stored checksum, flipped byte) must still fail.
        let mut zero_mask = make_save(7, 1, 2, &[(55, 0)]).image().to_vec();
        zero_mask[0] ^= 1;
        assert!(read(&zero_mask).unwrap_err().contains("checksum"));
    }

    #[test]
    fn invalid_chips_and_duplicate_actions_degrade_cleanly_with_notes() {
        let content = saito_match::testing::exe45_content();
        let compat = Compat::from_toml(include_str!("../../../content/exe45/compat/chips.toml")).unwrap();
        // Empty (0), PA (0x140 = 320), non-A code (Cannon B), valid VarSwrd A.
        let save = make_save(0, 2, 2, &[(0, 0), (320, 0), (1, 1), (55, 0)]);
        let mut side = Side::fresh(&content, ROOT).unwrap();
        let notes = import(&compat, &content, &mut side, &save).unwrap();
        assert!(!notes.is_empty());
        assert_eq!(side.facts.get(&content, "action_r"), Some(Stated::Variant(Some("charge".into()))));
        assert_eq!(side.facts.get(&content, "action_l"), Some(Stated::Variant(Some("buster".into()))));
        let folder = side.folder(&content);
        assert!(folder.chips[..3].iter().all(Option::is_none));
        assert_eq!(
            folder.chips[3],
            Some(FolderChip::new(ids::chip(&content, ROOT, "varswrd").unwrap(), ChipCode(0)))
        );
    }
}
