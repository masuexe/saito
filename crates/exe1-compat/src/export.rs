//! Export a checked EXE1 build on a fresh copy of the Japanese completion save.

use crate::{Armor, Compat, save};
use saito_battle::content::Content;
use saito_match::facts::Stated;
use saito_match::{Side, ids};

pub fn export_sav(compat: &Compat, content: &Content, side: &Side) -> Result<Vec<u8>, String> {
    let armor = match side.facts.get(content, "armor") {
        Some(Stated::Variant(Some(name))) => compat
            .records
            .armors
            .get(&name)
            .copied()
            .and_then(Armor::from_u8)
            .ok_or_else(|| format!("unknown EXE1 armor {name:?}"))?,
        _ => Armor::Normal,
    };
    let folder = side
        .folder(content)
        .saved()
        .ok_or("incomplete EXE1 folder")?;
    let mut slots = [save::FolderChip { id: 0, code: 0 }; save::FOLDER_SIZE];
    for (slot, chip) in slots.iter_mut().zip(folder.chips) {
        let key = ids::local(&content.defs.chip(chip.id).key);
        let entry = compat
            .chip_entry(key)
            .ok_or_else(|| format!("EXE1 compat has no chip {key:?}"))?;
        let id = u8::try_from(entry.id).map_err(|_| format!("invalid EXE1 chip ID for {key:?}"))?;
        let code = chip.code.0;
        if id == 0 || code >= 26 || !entry.codes.iter().any(|s| s.as_bytes() == [b'A' + code]) {
            return Err(format!("invalid EXE1 chip {key:?} with code {code}"));
        }
        *slot = save::FolderChip { id, code };
    }
    Ok(save::jp_sav(armor, slots))
}
