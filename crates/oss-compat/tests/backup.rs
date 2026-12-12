use oss_compat::{Compat, ROOT, import, save::Save};
use saito_match::{Side, facts::Stated, ids, testing::oss_content};
use std::path::Path;

fn empty() -> Vec<u8> {
    let mut v = vec![0; 0x8000];
    v[..12].copy_from_slice(b"exe1ds_v1001");
    for (offset, n) in [(20, 0x8000u32), (24, 0xe508_b907), (28, 2), (32, 0x3280), (36, 0x80)] {
        v[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
    }
    v
}

fn bank(v: &mut [u8], index: usize, generation: u32, flags: u8) {
    let b = &mut v[0x80 + 0x3280 * index..];
    b[..28].fill(0);
    b[..4].copy_from_slice(b"BANK");
    b[4] = index as u8;
    b[8..12].copy_from_slice(&generation.to_le_bytes());
    b[20..28].copy_from_slice(&[0x60, 0x28, 0, 0, 0x60, 0x28, 0, 0]);
    let header = crc32fast::hash(&b[..28]);
    let data = &mut b[0x80..0x28e0];
    data[0x14..0x17].copy_from_slice(&[2, 3, 4]);
    data[0x1e..0x20].copy_from_slice(&180u16.to_le_bytes());
    data[0x20..0x22].copy_from_slice(&380u16.to_le_bytes());
    data[0x10d9] = flags;
    data[0x11c..0x158].copy_from_slice(&[1, 0, 4, 18, 147, 27].repeat(10));
    let payload = crc32fast::hash(data);
    b[12..16].copy_from_slice(&header.to_le_bytes());
    b[16..20].copy_from_slice(&payload.to_le_bytes());
}

#[test]
fn incomplete_writes_leave_the_previous_bank_available() {
    let mut v = empty();
    assert!(Save::read(&v).is_err());
    bank(&mut v, 0, 1, 0);
    bank(&mut v, 1, 2, 0x18);
    assert_eq!(Save::read(&v).unwrap().generation, 2);
    for offset in [0x3300, 0x3304, 0x3308, 0x330c, 0x3310, 0x3314, 0x3318, 0x3380, 0x5bdf] {
        let mut bad = v.clone();
        bad[offset] ^= 1;
        let save = Save::read(&bad).unwrap();
        assert_eq!(save.generation, 1, "{offset:#x}");
        assert!(!save.star);
        bad[0x295f] ^= 1;
        assert!(Save::read(&bad).is_err());
    }
    bank(&mut v, 0, 2, 0);
    assert!(!Save::read(&v).unwrap().star);
    bank(&mut v, 0, 3, 0x40);
    assert_eq!(Save::read(&v).unwrap().generation, 3);
    bank(&mut v, 0, 0, 0);
    assert_eq!(Save::read(&v).unwrap().generation, 2);
}

#[test]
fn rejects_uninitialized_short_or_foreign_volumes() {
    let mut v = empty();
    bank(&mut v, 0, 0, 0);
    bank(&mut v, 1, 0, 0);
    assert!(Save::read(&v).is_err());
    bank(&mut v, 0, 1, 0);
    for n in [0, 16, 44, 0x21c, 0x2960, 0x7fff] {
        assert!(Save::read(&v[..n]).is_err());
    }
    for offset in [0, 11, 20, 24, 28, 32, 36, 40] {
        let mut bad = v.clone();
        bad[offset] ^= 1;
        assert!(Save::read(&bad).is_err(), "{offset:#x}");
    }
    let expected = Save::read(&v).unwrap();
    v.resize(65536, 0xff);
    v.extend_from_slice(b"|-DESMUME SAVE-|");
    assert_eq!(Save::read(&v).unwrap(), expected);
}

#[test]
fn uses_the_status_screen_character_and_only_valid_pairs_in_their_own_slots() {
    let mut v = empty();
    for (flags, star) in [
        (0, false),
        (0x08, false),
        (0x10, false),
        (0x28, false),
        (0x40, true),
        (0x18, true),
        (0x38, true),
    ] {
        bank(&mut v, 0, 1, flags);
        assert_eq!(Save::read(&v).unwrap().star, star);
    }
    let mut save = Save::read(&v).unwrap();
    assert_eq!(save.buster, [3, 4, 5]);
    assert_eq!(save.max_hp, 380);
    save.folder[0].code = 0x1b; // No Cannon *.
    save.folder[3].id = 36; // Internal sword.
    save.folder[4].id = 239; // PA.
    save.folder[5].code = 0x1a; // Reserved.
    let c = oss_content();
    let compat = Compat::of_content(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"))).unwrap();
    let mut side = Side::fresh(&c, ROOT).unwrap();
    let notes = import::import(&compat, &c, &mut side, &save).unwrap();
    assert_eq!(notes.len(), 4);
    let folder = side.folder(&c);
    assert_eq!(folder.chips().count(), 26);
    for i in [0, 3, 4, 5] {
        assert!(!folder.has(i));
    }
    let slot = folder.chips[2].unwrap();
    assert_eq!(slot.id, ids::chip(&c, ROOT, "barrier").unwrap());
    assert_eq!(slot.code.letter(), '*');
    assert_eq!(side.facts.get(&c, "character"), Some(Stated::Variant(Some("star".into()))));
    for (key, n) in [("hp", 380), ("buster_attack", 3), ("buster_rapid", 4), ("buster_charge", 5)] {
        assert_eq!(side.facts.get(&c, key), Some(Stated::Number(n)));
    }
}

/// Start a disposable game, save once, swap slots 1 and 5 and save again.
/// SAITO_OSS_TEST_SAVE names the second dump, with both banks present.
#[test]
#[ignore = "requires a two-generation disposable B6XJ backup and SAITO_ROMS"]
fn emulator_folder_matches_the_ds_starter_before_and_after_a_swap() {
    let file = std::fs::read(std::env::var_os("SAITO_OSS_TEST_SAVE").unwrap()).unwrap();
    let source = saito_extract::RomSource::from_env().unwrap();
    let roms = source.find(&[oss_compat::GAME_CODE.to_owned()]).map_err(|(missing, _)| missing).unwrap();
    let rom = roms[0].read().unwrap();
    let (core, base) = saito_extract::nds::NitroFs::for_recipe(&rom).unwrap().overlay(0).unwrap();
    let at = (0x0208_4c44 - base) as usize;
    let mut cards = core[at..at + 60].to_vec();
    let second = Save::read(&file).unwrap();
    assert_eq!(second, Save::read(&file[..65536]).unwrap());
    assert_eq!(second.generation, 2);
    assert!(!second.star);
    assert_eq!((second.max_hp, second.buster), (100, [1, 1, 1]));
    let mut broken = file;
    broken[0x349c] ^= 1;
    let first = Save::read(&broken).unwrap();
    assert_eq!(first.generation, 1);
    let pairs = |s: &Save| s.folder.iter().flat_map(|e| [e.id, e.code]).collect::<Vec<_>>();
    assert_eq!(pairs(&first), cards);
    cards.swap(0, 8);
    cards.swap(1, 9);
    assert_eq!(pairs(&second), cards);
    let c = oss_content();
    let compat = Compat::of_content(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"))).unwrap();
    for save in [first, second] {
        let mut side = Side::fresh(&c, ROOT).unwrap();
        assert!(import::import(&compat, &c, &mut side, &save).unwrap().is_empty());
        assert_eq!(side.folder(&c).chips().count(), 30);
    }
}
