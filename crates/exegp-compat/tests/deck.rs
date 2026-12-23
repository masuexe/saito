use exegp_compat::{Catalog, Deck, Error, L, R};
use std::{env, fs};

mod common;
use common::rom;

#[test]
fn bounded_tables_and_names() {
    let mut r = rom();
    assert!(Catalog::read(&r[..512]).is_err());
    let c = Catalog::read(&r).unwrap();
    assert_eq!(c.entries().count(), 239);
    assert_eq!(c.get(1).unwrap().name, "ア");
    assert!(c.get(191).is_none());
    assert_eq!(c.get(202).unwrap().mb, 350);
    r[0x140002] = 2;
    assert!(Catalog::read(&r).is_err());
    r[0x2a624c..0x2a6250].fill(255);
    assert!(Catalog::read(&r).is_err());
}

#[test]
fn limits_apply_after_replacement_and_navi_switch() {
    let c = Catalog::read(&rom()).unwrap();
    let mut d = Deck::default();
    for slot in 1..=9 {
        d = d.replacing(&c, slot, 1).unwrap();
    }
    d = d.replacing(&c, R, 3).unwrap().replacing(&c, L, 3).unwrap();
    assert_eq!(d.used(&c), 270);
    assert_eq!(
        d.replacing(&c, 0, 201),
        Err(Error::Capacity {
            used: 270,
            max: 260
        })
    );
    assert_eq!(d.replacing(&c, 1, 3).unwrap().used(&c), 320);
    assert_eq!(
        d.replacing(&c, L, 2),
        Err(Error::SlotIn { used: 81, max: 80 })
    );
    assert_eq!(d.replacing(&c, 0, 0), Err(Error::MissingNavi));
    for id in [191, 199, 200, 249] {
        assert_eq!(d.replacing(&c, 2, id), Err(Error::InvalidChip));
    }
    assert_eq!(d.replacing(&c, 12, 1), Err(Error::Slot));
    assert_eq!(d.replacing(&c, 1, 0).unwrap().used(&c), 240);
    assert_eq!(d, toml::from_str(&toml::to_string(&d).unwrap()).unwrap());
}

#[test]
fn rearrange_checks_only_the_final_layout_and_preserves_the_navi() {
    let c = Catalog::read(&rom()).unwrap();
    let mut d = Deck::default().replacing(&c, 1, 3).unwrap();
    for slot in 2..=9 {
        d = d.replacing(&c, slot, 1).unwrap();
    }
    assert_eq!(d.used(&c), 320);
    assert!(matches!(d.replacing(&c, 2, 3), Err(Error::Capacity { .. })));
    let reordered = d.swapping(&c, 1, 2).unwrap();
    assert_eq!(&reordered.slots()[..3], &[200, 1, 3]);
    assert_eq!(reordered.used(&c), 320);
    let moved = reordered.swapping(&c, 2, R).unwrap();
    assert_eq!(
        (moved.slots()[2], moved.slots()[R], moved.used(&c)),
        (0, 3, 240)
    );
    assert_eq!(moved.swapping(&c, R, 2).unwrap(), reordered);
    assert_eq!(moved.swapping(&c, R, L).unwrap().slots()[L], 3);
    let full = reordered.replacing(&c, L, 3).unwrap();
    assert_eq!(
        full.swapping(&c, L, 1),
        Err(Error::Capacity {
            used: 370,
            max: 330
        })
    );
    let heavy = full.replacing(&c, 2, 2).unwrap();
    assert_eq!(
        heavy.swapping(&c, 2, L),
        Err(Error::SlotIn { used: 81, max: 80 })
    );
    for (a, b) in [(0, 1), (R, 0), (1, 12), (usize::MAX, L)] {
        assert_eq!(d.swapping(&c, a, b), Err(Error::Slot));
    }
}

fn sample_save(entry: u8) -> Vec<u8> {
    let mut s = vec![0; 32768];
    // Only file 2's mirror is valid. Its equipped deck is the third.
    let b = &mut s[3 * 8192..];
    b[..4].copy_from_slice(b"INTI");
    b[8..12].copy_from_slice(&0x1734u32.to_le_bytes());
    b[12..16].copy_from_slice(&[0, 2, 1, 1]);
    b[16 + 0x36c + 3 * 144] = 2;
    let deck = &mut b[16 + 0x36c + 2 * 144..];
    deck[1] = 201;
    deck[2..14].fill(255);
    deck[2] = 0;
    deck[3] = entry;
    deck[20] = 200;
    deck[24] = 1;
    deck[25] = 1;
    let sum: u32 = b[16..16 + 0x1734].iter().map(|&x| u32::from(x)).sum();
    b[4..8].copy_from_slice(&sum.to_le_bytes());
    s
}

#[test]
fn sram_mirror_navi_precedence_and_bad_slots() {
    let c = Catalog::read(&rom()).unwrap();
    let mut s = sample_save(1);
    assert_eq!(
        &Deck::import_sram(&c, &s, 1).unwrap().slots()[..2],
        &[200, 1]
    );
    assert_eq!(
        Deck::import_sram_deck(&c, &s, 1, Some(2)),
        Deck::import_sram(&c, &s, 1)
    );
    assert!(Deck::import_sram_deck(&c, &s, 1, Some(0)).is_err());
    assert_eq!(Deck::import_sram_deck(&c, &s, 1, Some(3)), Err(Error::Save));
    assert_eq!(Deck::import_sram(&c, &s, 0), Err(Error::Save));
    assert_eq!(Deck::import_sram(&c, &sample_save(30), 1), Err(Error::Save));
    assert_eq!(Deck::import_sram(&c, &sample_save(0), 1), Err(Error::Save));
    s[3 * 8192 + 16] ^= 1;
    assert_eq!(Deck::import_sram(&c, &s, 1), Err(Error::Save));
    assert_eq!(Deck::import_sram(&c, &s[..1024], 1), Err(Error::Save));
}

#[test]
#[ignore = "local A89J and the disposable round-2 research save"]
fn research_deck() {
    let c = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let s = fs::read(env::var_os("SAITO_EXEGP_TEST_SAVE").unwrap()).unwrap();
    let d = Deck::import_sram(&c, &s, 0).unwrap();
    assert_eq!(d.slots(), &[200, 4, 31, 52, 6, 36, 68, 8, 30, 85, 4, 9]);
    assert_eq!((d.used(&c), d.capacity(&c), d.limit()), (270, 330, 80));
    for chip in c.entries() {
        let text = chip.zh_hans().unwrap();
        let element = ["无属性", "火属性", "水属性", "木属性", "电属性"][chip.element as usize];
        assert!(
            text.stats.starts_with(element),
            "element mismatch for {}",
            chip.id
        );
    }
    assert_eq!(c.get(4).unwrap().name, "ショットガン");
    assert!(c.get(52).unwrap().matches_query("三重 トリプル 052"));
    assert!(c.get(248).unwrap().name.ends_with('X'));
}

#[test]
fn bilingual_filters_keep_original_names_and_numeric_drafts() {
    let catalog = Catalog::read(&rom()).unwrap();
    let program = catalog.get(4).unwrap();
    assert_eq!(program.name, "ア");
    assert_eq!(program.display_name(), "散弹枪");
    assert!(program.matches_query(" 散弹  ア 004 "));
    assert!(!program.matches_query("散弹 005"));
    assert!(program.matches_query("后排 004"));
    assert!(!program.matches_query("散弹 30"));
    assert!(catalog.get(3).unwrap().matches_query("mega加农炮"));
    assert!(catalog.get(205).unwrap().matches_query("圆环镖"));
    let navi = catalog.get(206).unwrap();
    assert!(navi.matches_query("戈斯炮 gs"));
    assert!(navi.matches_query("戈斯巴鲁加农炮"));
    assert!(!navi.matches_query("洛克人"));
    let deck = Deck::default().replacing(&catalog, 1, program.id).unwrap();
    let draft = toml::to_string(&deck).unwrap();
    assert!(draft.is_ascii());
    assert_eq!(toml::from_str::<Deck>(&draft).unwrap().slots()[1], 4);
}

#[test]
fn regional_catalog_uses_its_own_pointers_and_glyphs() {
    let mut r = rom();
    r[0xac..0xb0].copy_from_slice(b"A89E");
    assert!(Catalog::read(&r).is_err());
    for id in 0..249 {
        let ptr = 0x22bb8c + id * 4;
        r[ptr..ptr + 4].copy_from_slice(&0x080ea49cu32.to_le_bytes());
    }
    for (i, code) in [0x5eu16, 0x109, 0xeb, 0x104, 0x8004]
        .into_iter()
        .enumerate()
    {
        let at = 0xea49c + i * 2;
        r[at..at + 2].copy_from_slice(&code.to_le_bytes());
    }
    r[0x22741c] = 60;
    let cat = Catalog::read(&r).unwrap();
    assert_eq!(cat.region().code(), "A89E");
    let card = cat.get(1).unwrap();
    assert_eq!((card.name.as_str(), card.hp), ("A-az", 60));
    assert!(card.matches_query("a-AZ"));
    r[0xea49c] = 11;
    assert!(Catalog::read(&r).is_err());
    r[0xaf] = b'P';
    assert!(Catalog::read(&r).is_err());
}

#[test]
#[ignore = "requires local A89J and A89E"]
fn regional_catalogs_share_every_program_and_navi_record() {
    let [jp, us] = ["SAITO_EXEGP_ROM", "SAITO_EXEGP_US_ROM"]
        .map(|key| fs::read(env::var_os(key).unwrap()).unwrap());
    let cat = Catalog::read(&us).unwrap();
    assert_eq!(cat.get(1).unwrap().name, "Cannon");
    assert_eq!(cat.entries().count(), 239);
    for chip in cat.entries() {
        let record = |bytes: &Vec<u8>| {
            let at = exegp_compat::Region::from_rom(bytes)
                .unwrap()
                .chip_data_offset()
                + usize::from(chip.id) * 16;
            <[u8; 16]>::try_from(&bytes[at..at + 16]).unwrap()
        };
        assert_eq!(record(&jp), record(&us), "chip {}", chip.id);
    }
}
