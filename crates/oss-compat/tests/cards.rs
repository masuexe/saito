use oss_compat::{Compat, GAME_CODE, ROOT, decode_code};
use saito_battle::content::{ChipClass, ChipCode, Element, Recipe};
use saito_match::{ids, testing::oss_content};
use std::collections::BTreeSet;
use std::path::Path;

fn table() -> Compat {
    Compat::of_content(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"))).unwrap()
}

#[test]
fn the_wildcard_is_1b_and_must_be_printed_on_the_card() {
    let c = table();
    assert_eq!(decode_code(25), Some(ChipCode(25)));
    assert_eq!(decode_code(26), None);
    assert_eq!(decode_code(27), Some(ChipCode::ASTERISK));
    assert_eq!(decode_code(255), None);
    assert_eq!(c.card(147, 27), Some(("barrier", ChipCode::ASTERISK)));
    assert!(c.card(147, 26).is_none());
    assert!(c.card(147, 17).is_none());
    assert!(c.card(1, 27).is_none());
    assert_eq!(c.card(163, 6), Some(("gutsman", ChipCode(6))));
    assert_eq!(c.card(163, 27), Some(("gutsman", ChipCode::ASTERISK)));
    assert_eq!(c.key(239), Some("dblhero2"));
    assert!(c.card(239, 1).is_none());
    assert!(c.card(0, 0).is_none());
    assert!(c.key(255).is_none());
}

#[test]
fn all_cards_and_coded_recipes_match_the_playable_library() {
    let c = table();
    let content = oss_content();
    let mut printed = BTreeSet::new();
    let mut counts = [0; 5];
    let mut differences = Vec::new();
    for (key, entry) in c.chips() {
        let handle = ids::chip(&content, ROOT, key).unwrap_or_else(|| panic!("missing {key}"));
        let chip = content.chip(handle);
        if entry.id == 0 {
            continue;
        }
        if entry.library != 0xff {
            assert!(printed.insert(entry.library), "{key}");
            assert!(!entry.codes.is_empty(), "{key}");
            let class = if entry.id < 148 { ChipClass::Standard } else { ChipClass::Mega };
            assert_eq!(chip.class, class, "{key}");
            counts[0] += chip.codes.len();
            counts[1] += usize::from(chip.codes.contains(&ChipCode::ASTERISK));
            counts[2] += usize::from(entry.lock_on > 0);
            counts[3] += usize::from(class == ChipClass::Mega);
        } else {
            assert_eq!(chip.class, ChipClass::ProgramAdvance, "{key}");
            counts[4] += 1;
        }
        let actual = (&chip.codes, chip.element, chip.rarity, chip.damage);
        let expected = (&entry.codes, entry.element, entry.rarity, entry.power);
        if actual != expected {
            differences.push(format!("{key}: {actual:?} expected {expected:?}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(printed, (1..=181).collect());
    // The table's 43rd lock-on record is internal sword #36, not a folder entry.
    assert_eq!(counts, [680, 39, 42, 54, 38]);
    let mut by_length = [0; 3];
    let mut recipes = BTreeSet::new();
    for pa in content.program_advances() {
        let Recipe::CodedSequence(seq) = &pa.recipe else { panic!("uncoded PA") };
        assert!(!pa.operation_battle_only);
        by_length[seq.len() - 3] += 1;
        let mut inputs = Vec::new();
        for part in seq {
            assert!(content.chip(part.id).codes.contains(&part.code), "{part:?} in {seq:?}");
            inputs.push((part.id.0, part.code.0));
        }
        assert!(recipes.insert(inputs), "duplicate {seq:?}");
    }
    assert_eq!(by_length, [42, 93, 34]);
}

/// Opt in with SAITO_ROMS pointing at the player's own DS image.
#[test]
#[ignore = "requires B6XJ"]
fn printed_values_and_recipe_order_match_both_ds_overlays() {
    let source = saito_extract::RomSource::from_env().unwrap();
    let roms = source.find(&[GAME_CODE.to_owned()]).map_err(|(missing, _)| missing).unwrap();
    let bytes = roms[0].read().unwrap();
    let image = saito_extract::nds::NitroFs::for_recipe(&bytes).unwrap();
    let (core, base) = image.overlay(0).unwrap();
    let c = table();
    let start = (0x0208_2e44 - base) as usize;
    let data = &core[start..start + 240 * 32];
    let names = &core[(0x020b_017c - base) as usize..];
    let text: toml::Value = toml::from_str(include_str!("../../../content/oss/compat/text.toml")).unwrap();
    let glyphs = text["glyphs"].as_array().unwrap();
    let ja: toml::Value = toml::from_str(include_str!("../../../content/oss/locales/ja.toml")).unwrap();
    assert_eq!(data.chunks_exact(32).filter(|row| row[12..14] != [0, 0]).count(), 43);
    assert_eq!(&data[36 * 32 + 12..36 * 32 + 14], &[2, 0]);
    let elements = [Element::Null, Element::Elec, Element::Fire, Element::Aqua, Element::Wood];
    for (id, raw) in data.chunks_exact(32).enumerate() {
        assert_eq!(c.key(id as u8).is_some(), id == 0 || raw[9] != 255 || id >= 202);
    }
    for (key, entry) in c.chips() {
        let raw = &data[entry.id as usize * 32..];
        let codes: Vec<_> = raw[..5].iter().filter(|&&v| v != 0xff).map(|&v| decode_code(v).unwrap()).collect();
        assert_eq!(entry.codes, codes, "{key}");
        assert_eq!(entry.element, elements[raw[5] as usize], "{key}");
        assert_eq!(entry.rarity, raw[8], "{key}");
        assert_eq!(entry.library, raw[9], "{key}");
        assert_eq!(entry.lock_on, u16::from_le_bytes([raw[12], raw[13]]), "{key}");
        assert_eq!(entry.power, u16::from_le_bytes([raw[14], raw[15]]), "{key}");
        if entry.id != 0 {
            let i = 2 * entry.id as usize;
            let offset = u16::from_le_bytes([names[i], names[i + 1]]) as usize;
            let encoded = names[offset..].split(|&c| c == 0xe7).next().unwrap();
            let name: String = encoded.iter().map(|&g| glyphs[g as usize].as_str().unwrap()).collect();
            assert_eq!(ja["chips"][key]["long_name"].as_str().unwrap(), name, "{key}");
        }
    }
    let (battle, base) = image.overlay(9).unwrap();
    let content = oss_content();
    let chip = |id: u8| ids::chip(&content, ROOT, c.key(id).unwrap()).unwrap();
    let mut recipes = content.program_advances().iter();
    for len in 3..=5 {
        let p = (0x021d_0088 - base) as usize + (len - 3) * 4;
        let at = u32::from_le_bytes(battle[p..p + 4].try_into().unwrap()) - base;
        for row in battle[at as usize..].chunks_exact(2 * len + 2).take_while(|r| r[0] != 0xff) {
            let pa = recipes.next().unwrap();
            assert_eq!(pa.result, chip(row[2 * len]));
            assert_eq!(row[2 * len + 1], 0);
            let Recipe::CodedSequence(seq) = &pa.recipe else { panic!("uncoded PA") };
            assert_eq!(seq.len(), len);
            for (item, pair) in seq.iter().zip(row.chunks_exact(2)) {
                assert_eq!((item.id, item.code), (chip(pair[0]), decode_code(pair[1]).unwrap()));
            }
        }
    }
    assert!(recipes.next().is_none());
}
