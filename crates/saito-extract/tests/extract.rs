mod common;

use common::{content, full_set, games, recipe, roms};
use std::path::Path;
use std::sync::Arc;

/// Each game's assets, extracted from its full set by its recipe, load with its content (every asset the content
/// names is there: `saito_content::load::asset_numbers`), and they answer every lookup the content audit
/// (saito-tool's `--audit-content`) makes, in each language the content has strings in.
#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn full_sets_pass_the_content_audit() {
    use saito_frontend::game::Game;
    for game in games() {
        let loaded = Game::load(&roms(), Some(&content()), &game, &[]).unwrap_or_else(|e| panic!("{game}: {e}\n{}", e.report));
        assert!(!loaded.report.has_errors(), "{game}: {}", loaded.report);
        let own = saito_content::locale::OWN;
        let mut languages = vec![(own.to_string(), None)];
        for lang in saito_content::locale::languages(&loaded.dir).into_iter().filter(|l| l != own) {
            let strings = saito_content::locale::load_for(&loaded.dir, std::slice::from_ref(&loaded.name), &lang).unwrap();
            languages.push((lang, strings.map(Arc::new)));
        }
        let found = saito_tools::content_audit::audit(&loaded.content, (*loaded.graphics).clone(), &loaded.numbers, Some(&loaded.sound), &languages);
        assert!(found.problems.is_empty(), "{game}: {:#?}", found.problems);
        if matches!(game.as_str(), "exe1" | "oss") {
            let graphics = loaded.graphics(own).unwrap().game_graphics();
            let view = graphics.view();
            let c = &loaded.content;
            // The two PCs differ in their colors, WWW and Rocket in their
            // front edge (GBA) or panel pattern (DS). Clock reuses Comp.
            let styles = view.panel_styles(c).into_iter().map(|id| c.background_of(id).unwrap().1).collect::<Vec<_>>();
            assert_eq!(
                styles,
                ["comp", "school-comp", "waterworks-comp", "traffic-comp", "power-plant-comp", "www-comp", "internet", "lans-pc", "dexs-pc", "rocket-comp"],
                "{game}: preserve all ten distinct panel sets in cartridge order"
            );
            let own = c.game_pool_backgrounds();
            assert_eq!(own.len(), if game == "oss" { 18 } else { 17 });
            for &id in &own {
                assert!(view.panel_style(c, id).is_some());
                let (_, name) = c.background_of(id).unwrap();
                let bg = view.background(c, id).unwrap_or_else(|| panic!("{game}/{name}: missing background"));
                assert_eq!((bg.map_width, bg.map_height), (32, 32), "{game}/{name}: must crop 46x36 map to 32x32 screenblock");
                assert_eq!(bg.map.len(), 32 * 32, "{game}/{name}: map len mismatch");
                assert!(bg.map.iter().all(|e| e.palette == 0), "{game}/{name}: map entries must normalize to palette 0");
            }
            let bg_by_name = |name: &str| view.background(c, c.background_handle(&game, name).unwrap()).unwrap();
            assert_eq!(bg_by_name("internet").scroll, (-8, -4), "{game}/internet scroll");
            assert_eq!(bg_by_name("www-comp").scroll, (-8, 0), "{game}/www-comp scroll");
            assert_eq!(bg_by_name("rocket-comp").scroll, (-32, 0), "{game}/rocket-comp scroll");
            assert_eq!(bg_by_name("waterworks-comp").scroll, (0, -4), "{game}/waterworks-comp scroll");
            assert_eq!(bg_by_name("waterworks-comp").anims.len(), 1, "{game}/waterworks-comp installs one non-conflicting anim");
            if game == "oss" {
                let clock = bg_by_name("clock-comp");
                assert_eq!(clock.scroll, (-8, -4), "oss/clock-comp scroll");
                assert_eq!(clock.anims.len(), 5, "oss/clock-comp anim count");
            }
        }
        if game == "exe2" {
            assert_eq!(loaded.graphics.hud.hp_palettes[0][1], 0x7fff, "EXE2 HUD text ink (index 1) must be white");
            assert_eq!(loaded.graphics.hud.hp_palettes[0][7], 0x3acb, "EXE2 HP-box green border relocated to index 7");
            assert_eq!(loaded.graphics.custom.advance_name_colors.len(), 3, "EXE2 Program Advance cycling name palettes");
            let zh = (*loaded.graphics).clone().for_language("zh-Hans");
            assert_eq!(zh.hud.language(), "en", "zh-Hans keeps English PixelText");
            assert_eq!(zh.hud.banners[3].number_at, Some((104, 64)), "zh-Hans uses AE2J centered TURN {{n}} START! layout");
            for (i, b) in zh.hud.banners.iter().enumerate() {
                if i == 7 {
                    continue; // program-advance logo has no bar
                }
                assert!(b.bar.is_some(), "EXE2 banner {i} must have an extracted SVG bar");
                let bl = zh.hud.letters.words.banners[i].as_ref().expect("EXE2 banner letters");
                assert_eq!(bl.letters.rim, Some(2), "EXE2 banner {i} keeps dark purple rim");
                let want_face = if i == 8 { 4 } else { 3 };
                assert!(bl.letters.fill.iter().all(|&c| c == want_face), "EXE2 banner {i} fill must not leak bar colors: {:?}", bl.letters.fill);
            }
        }
    }
}

/// A game's set takes its own ROMs, each once, recognized by the codes in their headers: another game's, an image
/// with no game code and a second copy are refused.
#[test]
fn rejects_unknown_and_duplicate_roms() {
    let six = recipe("exe6");
    let mut roms = six.rom_set();
    assert!(roms.insert(Vec::new()).unwrap_err().to_string().contains("no game code"));
    let mut other = vec![0; 8 * 1024 * 1024];
    other[0xac..0xb0].copy_from_slice(b"BRBE");
    let e = roms.insert(other).unwrap_err().to_string();
    assert!(e.contains("not a ROM of exe6") && e.contains("BRBE") && e.contains("BR6E, BR5E, BR6J, BR5J"), "{e}");
    let mut bytes = vec![0; 8 * 1024 * 1024];
    bytes[0xac..0xb0].copy_from_slice(b"BR6E");
    roms.insert(bytes.clone()).unwrap();
    assert!(roms.contains("BR6E"));
    assert!(roms.insert(bytes).unwrap_err().to_string().contains("duplicate"));
}

/// A ROM's game code is read from its header alone, the first `HEADER_LEN` bytes: each game's four, as its recipe
/// states them; a header cut short, or with no letters and digits there, has none.
#[test]
fn a_roms_code_is_read_from_its_header() {
    for game in games() {
        for code in recipe(&game).roms() {
            let mut header = vec![0; saito_extract::HEADER_LEN];
            if code == "B6XJ" {
                header[0x0c..0x10].copy_from_slice(code.as_bytes());
                // An ARM9 image, a filename table and a file allocation table.
                for (at, word) in [(0x20, 0x200u32), (0x2c, 0x100), (0x40, 0x300), (0x44, 0x20), (0x48, 0x320), (0x4c, 8)] {
                    header[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
            } else {
                header[0xac..0xb0].copy_from_slice(code.as_bytes());
            }
            assert_eq!(saito_extract::header_code(&header), Some(code.as_str()));
        }
    }
    let mut other = vec![0; saito_extract::HEADER_LEN];
    other[0xac..0xb0].copy_from_slice(b"A6BE");
    assert_eq!(saito_extract::header_code(&other), Some("A6BE"));
    assert_eq!(saito_extract::header_code(&other[..0xae]), None, "a header cut short");
    assert_eq!(saito_extract::header_code(&[0; saito_extract::HEADER_LEN]), None, "no game code");
}

/// A recipe is the content's, as its load read it: a copy of the content's has the same ROMs; and what the recipe
/// runs is what the load read, though its file changes after.
#[test]
fn a_recipe_is_the_contents() {
    let copy = tempfile::tempdir().unwrap();
    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.path().is_dir() {
                copy_dir(&entry.path(), &to.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }
    for pack in ["exe6", "exelib"] {
        copy_dir(&content().join(pack), &copy.path().join(pack));
    }
    let (c, _) = saito_content::load::load_battle(copy.path(), "exe6").unwrap_or_else(|r| panic!("{r}"));
    let same = saito_content::load::recipe(&c).unwrap();
    assert_eq!(same.roms(), recipe("exe6").roms());
    std::fs::write(copy.path().join("exe6/extract/names.luau"), "return {").unwrap();
    assert_eq!(saito_content::load::recipe(&c).unwrap().roms(), same.roms(), "the recipe's modules are those the load read");
    let e = saito_content::load::load_battle(copy.path(), "exe6").err().unwrap().to_string();
    assert!(e.contains("syntax error") && e.contains(&copy.path().display().to_string()), "{e}");
}

/// An extraction says how far it is, from 0 to 1 and never back.
#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn an_extraction_reports_how_far_it_is() {
    let mut said = Vec::new();
    let six = recipe("exe6");
    six.extract_reporting(&full_set(&six), &mut |f| said.push(f)).unwrap();
    assert!(said.windows(2).all(|w| w[0] <= w[1]), "{said:?}");
    assert!(said.iter().all(|f| (0.0..=1.0).contains(f)), "{said:?}");
    assert_eq!(said.last(), Some(&1.0), "{said:?}");
}

/// EXE3 extracts its Program Advance cycling text palettes (BG9 white / BG10 lime green / BG11 coral),
/// its NetBattle "Customizing" / "カスタム中…" waiting label + palette + parsed letters (so sharp HUD
/// renders localized "改装中…" after confirming / PA), and its real 5x2 "PAUSE" graphic.
#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn exe3_pa_colors_waiting_and_pause_extract() {
    use saito_frontend::game::Game;
    let loaded = Game::load(&roms(), Some(&content()), "exe3", &[]).unwrap_or_else(|e| panic!("exe3: {e}\n{}", e.report));
    assert!(!loaded.report.has_errors(), "exe3: {}", loaded.report);

    let pa_colors = &loaded.graphics.custom.advance_name_colors;
    assert_eq!(pa_colors.len(), 3, "EXE3 PA cycling name palettes (BG9/10/11)");
    assert_ne!(pa_colors[0][1], pa_colors[1][1], "PA palette 0 (white) and 1 (green) must differ");
    assert_ne!(pa_colors[1][1], pa_colors[2][1], "PA palette 1 (green) and 2 (coral) must differ");
    assert_ne!(pa_colors[0][1], pa_colors[2][1], "PA palette 0 (white) and 2 (coral) must differ");
    assert_eq!(pa_colors[0][2], pa_colors[1][2], "PA text charcoal outline is shared across BG9/10/11");

    let hud = &loaded.graphics.hud;
    assert_eq!(hud.waiting.len(), 20, "EXE3 US waiting label ('Customizing') is 10x2 = 20 tiles");
    assert!(hud.letters.words.waiting.is_some(), "EXE3 waiting label letters must parse for sharp HUD");
    assert_ne!(hud.waiting_palette[1], 0, "EXE3 waiting palette ink must be non-zero");
    assert_ne!(hud.waiting_palette[6], 0, "EXE3 waiting palette shadow must be non-zero");

    assert_eq!(hud.pause.len(), 10, "EXE3 PAUSE is 5x2 = 10 tiles");
    assert_eq!(hud.layout.pause, (100, 72), "EXE3 PAUSE OAM position at (100, 72)");
    assert!(hud.letters.pause.is_some(), "EXE3 PAUSE letters must parse for sharp HUD");

    let ja = (*loaded.graphics).clone().for_language("ja");
    assert_eq!(ja.hud.waiting.len(), 14, "EXE3 JP waiting label ('カスタム中…') is 7x2 = 14 tiles");
    assert!(ja.hud.letters.words.waiting.is_some(), "EXE3 JP waiting label letters must parse");

    let zh = (*loaded.graphics).clone().for_language("zh-Hans");
    assert!(zh.hud.letters.words.waiting.is_some(), "EXE3 zh-Hans keeps waiting label letters for '改装中…'");
}

#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS (EXE1 GBA + OSS NDS)"]
fn exe1_and_oss_backgrounds_crop_to_32x32_and_scroll_accurately() {
    use saito_frontend::game::Game;
    for game in ["exe1", "oss"] {
        let loaded = Game::load(&roms(), Some(&content()), game, &[]).unwrap_or_else(|e| panic!("{game}: {e}\n{}", e.report));
        assert!(!loaded.report.has_errors(), "{game}: {}", loaded.report);
        let graphics = loaded.graphics(saito_content::locale::OWN).unwrap().game_graphics();
        let view = graphics.view();
        let c = &loaded.content;
        let own = c.game_pool_backgrounds();
        assert_eq!(own.len(), if game == "oss" { 18 } else { 17 });
        for &id in &own {
            let (_, name) = c.background_of(id).unwrap();
            let bg = view.background(c, id).unwrap_or_else(|| panic!("{game}/{name}: missing background"));
            assert_eq!((bg.map_width, bg.map_height), (32, 32), "{game}/{name}: must crop 46x36 map to 32x32 screenblock");
            assert_eq!(bg.map.len(), 32 * 32, "{game}/{name}: map len mismatch");
            assert!(bg.map.iter().all(|e| e.palette == 0), "{game}/{name}: map entries must normalize to palette 0");
            assert!(view.panel_style(c, id).is_some(), "{game}/{name}: missing panel style");
        }
        let bg_by_name = |name: &str| view.background(c, c.background_handle(game, name).unwrap()).unwrap();
        assert_eq!(bg_by_name("internet").scroll, (-8, -4), "{game}/internet scroll");
        assert_eq!(bg_by_name("www-comp").scroll, (-8, 0), "{game}/www-comp scroll");
        assert_eq!(bg_by_name("rocket-comp").scroll, (-32, 0), "{game}/rocket-comp scroll");
        assert_eq!(bg_by_name("waterworks-comp").scroll, (0, -4), "{game}/waterworks-comp scroll");
        assert_eq!(bg_by_name("waterworks-comp").anims.len(), 1, "{game}/waterworks-comp installs one non-conflicting anim");
        if game == "oss" {
            let clock = bg_by_name("clock-comp");
            assert_eq!(clock.scroll, (-8, -4), "oss/clock-comp scroll");
            assert_eq!(clock.anims.len(), 5, "oss/clock-comp anim count");
        }
    }
}

#[test]
#[ignore = "requires EXE1 and EXE2 ROMs"]
fn exe1_cut_in_uses_the_installed_exe2_effect_or_the_standalone_fallback() {
    let first = recipe("exe1");
    let second = recipe("exe2");
    let mut set = first.rom_set();
    let source = roms();
    for image in source.find(first.roms()).unwrap() {
        set.insert(image.read().unwrap()).unwrap();
    }
    let standalone = first.extract(&set).unwrap();
    let saito_extract::SoundBank::M4a(base) = &standalone.sound else { panic!() };
    assert_eq!(base.songs[0x127], base.songs[0xe3]);
    assert_eq!(standalone.graphics.sprite(1, 0x59).unwrap().animations[0].len(), 15);

    let donor = second.extract(&source.read(&second).unwrap()).unwrap();
    let mut marker = donor.graphics.sprite(0x14, 0x0a).unwrap().clone();
    (marker.category, marker.index) = (1, 0x59);
    let saito_extract::SoundBank::M4a(chimes) = donor.sound else { panic!() };
    // Japanese only, then with the US cartridge also available.
    for image in source.find(second.roms()).unwrap().into_iter().rev() {
        set.insert(image.read().unwrap()).unwrap();
        let imported = first.extract(&set).unwrap();
        assert_eq!(imported.graphics.sprite(1, 0x59), Some(&marker));
        let saito_extract::SoundBank::M4a(bank) = imported.sound else { panic!() };
        assert_eq!(bank.songs[0xe3], base.songs[0xe3]);
        assert_eq!(bank.songs[0x127].as_ref().unwrap().tracks, chimes.songs[0x127].as_ref().unwrap().tracks);
        assert_ne!(bank.songs[0x127], bank.songs[0xe3]);
    }
}
