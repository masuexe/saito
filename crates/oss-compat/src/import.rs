//! Import a verified DS save into the OSS pack. The app settles the
//! resulting side onto battle defaults after the story stats are read.
use crate::{Compat, ROOT, save::Save};
use saito_battle::content::Content;
use saito_battle::custom::FolderChip;
use saito_battle::rules::Fact;
use saito_content_api::Value;
use saito_match::{Folder, Side, ids};

pub fn import(compat: &Compat, content: &Content, side: &mut Side, save: &Save) -> Result<Vec<String>, String> {
    let navi = ids::navi(content, ROOT, "megaman").ok_or("missing OSS player")?;
    side.set_navi(content, navi)?;
    side.set_fact(content, "character", &[Fact::Name(if save.star { "star" } else { "exe" })])?;
    let [attack, rapid, charge] = save.buster;
    for (name, value) in [
        ("hp", save.max_hp),
        ("buster_attack", u16::from(attack)),
        ("buster_rapid", u16::from(rapid)),
        ("buster_charge", u16::from(charge)),
    ] {
        side.set_fact(content, name, &[Fact::Value(Value::Int(i64::from(value)))])?;
    }
    let mut notes = Vec::new();
    let mut folder = Folder::EMPTY;
    for (i, entry) in save.folder.iter().enumerate() {
        let Some((key, code)) = compat.card(entry.id, entry.code) else {
            notes.push(format!("invalid OSS card in slot {} ({:#04x}, {:#04x})", i + 1, entry.id, entry.code));
            continue;
        };
        let chip = ids::chip(content, ROOT, key).ok_or_else(|| format!("missing OSS chip {key}"))?;
        folder.chips[i] = Some(FolderChip::new(chip, code));
    }
    side.set_folder(content, &folder)?;
    Ok(notes)
}
