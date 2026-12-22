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
                ["school-comp", "oven-comp", "waterworks-comp", "traffic-comp", "power-plant-comp", "www-comp", "internet", "small-comp", "lans-pc", "rocket-comp"],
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

#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn exe1_help_drawings_cover_each_wide_card() {
    let loaded = saito_frontend::game::Game::load(&roms(), Some(&content()), "exe1", &[]).unwrap();
    let c = &loaded.graphics.custom;
    for name in ["ok", "ok-picked", "add"] {
        let (_, drawing) = c.shapes.pictures.iter().find(|(key, _)| key == name).unwrap();
        assert_eq!(drawing.size, [64, 56], "{name}");
        let labels = saito_assets::shapes::labels(drawing);
        let left = match name {
            "ok" => 3,
            "ok-picked" => 1,
            _ => 2,
        };
        let bottom = if name == "add" { 24 } else { 25 };
        for i in [2 * 64 + 32, bottom * 64 + 32, 10 * 64 + left, 10 * 64 + 63 - left] {
            assert_eq!(labels[i], Some((0, 4)), "{name} frame at {i}");
        }
    }
}

#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn exe1_neutral_icon_uses_the_japanese_slash_inside_the_us_frame() {
    let recipe = recipe("exe1");
    let extracted = recipe.extract(&full_set(&recipe)).unwrap();
    let custom = &extracted.graphics.custom;
    let neutral = custom.element_icon(12).unwrap();
    let at = |x: usize, y: usize| (y / 8 * 2 + x / 8) * 64 + y % 8 * 8 + x % 8;
    for x in 4..=10 {
        assert_eq!(neutral.pixels[at(x, 15 - x)], 2, "slash at x={x}");
        assert_eq!(custom.element_frame.pixels[at(x, 15 - x)], 3, "the shared frame stays blank");
    }
    assert_eq!(neutral.pixels[at(7, 1)], 2, "top edge of the ring");
    let wood = custom.element_icon(3).unwrap();
    assert_eq!(wood.pixels[at(7, 7)], 10, "leaf vein");
}

#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn custom_emblems_and_versioned_beast_buttons_have_matching_drawings() {
    for (game, count) in [("exe5", 13), ("exe6", 12)] {
        let loaded = saito_frontend::game::Game::load(&roms(), Some(&content()), game, &[]).unwrap();
        let c = &loaded.graphics.custom;
        assert_eq!(c.emblems.len(), count);
        for e in &c.emblems {
            let Some((_, drawing)) = c.shapes.emblems.iter().find(|(key, _)| key == &e.navi) else {
                panic!("{game}: missing emblem for {}", e.navi);
            };
            assert_eq!(drawing.size, [16, 16]);
            assert!(drawing.colors.iter().all(|&(_, k)| e.tiles.pixels.contains(&k)));
        }
        if game == "exe6" {
            for version in ["gregar", "falzar"] {
                let name = c.versioned.name("beast_out", Some(version));
                let (_, sets) = c.shapes.buttons.iter().find(|(key, _)| *key == name).unwrap();
                assert_eq!(sets.len(), 2, "{version} selectable and unavailable");
                assert!(sets.iter().all(|d| d.size == [32, 16]));
                assert_ne!(sets[0].hash, sets[1].hash);
            }
        }
    }
}

#[test]
#[ignore = "requires the original ROMs: $SAITO_ROMS, else the Legacy Collection installed through Steam"]
fn exe45_tactics_emblems_have_matching_drawings() {
    let loaded = saito_frontend::game::Game::load(&roms(), Some(&content()), "exe45", &[]).unwrap_or_else(|e| panic!("exe45: {e}\n{}", e.report));
    assert!(!loaded.report.has_errors(), "exe45: {}", loaded.report);
    let c = &loaded.graphics.custom;
    let t = loaded.graphics.hud.tactics.as_ref().expect("exe45 tactics");
    assert_eq!(c.emblems.len(), 21);
    assert_eq!(t.shapes.emblems.len(), 21);
    for e in &c.emblems {
        let Some((_, drawing)) = t.shapes.emblems.iter().find(|(key, _)| key == &e.navi) else {
            panic!("exe45: missing tactics emblem for {}", e.navi);
        };
        assert_eq!(drawing.size, [16, 16], "{}", e.navi);
        assert!(drawing.colors.iter().all(|&(_, k)| e.tiles.pixels.contains(&k)), "{}", e.navi);
    }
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

#[test]
#[ignore = "requires EXE1 GBA and OSS NDS ROMs"]
fn exe1_and_oss_extract_oss_battle_voices_when_b6xj_is_available() {
    let source = roms();
    let oss_recipe = recipe("oss");
    let oss = oss_recipe.extract(&source.read(&oss_recipe).unwrap()).unwrap();
    let oss_voices = oss.ds_voices.as_ref().expect("OSS must extract 104 SSAR battle voices");
    assert_eq!(oss_voices.len(), 104);
    assert!(oss_voices.clip(0x132).is_some(), "missing Lan PA banner voice");
    assert!(oss_voices.clip(0x14F).is_some(), "missing Lan Double Rockman PA voice");
    assert!(oss_voices.clip(0x1C8).is_some(), "missing EXE MegaMan battle start");
    assert!(oss_voices.clip(0x1D5).is_some(), "missing EXE MegaMan deletion");
    assert!(oss_voices.clip(0x1FE).is_some(), "missing SS MegaMan battle start");
    assert!(oss_voices.clip(0x20B).is_some(), "missing SS MegaMan deletion");

    // EXE1 without B6XJ succeeds cleanly with no DS voice bank.
    let exe1_recipe = recipe("exe1");
    let mut base_set = exe1_recipe.rom_set();
    for image in source.find(exe1_recipe.roms()).unwrap() {
        base_set.insert(image.read().unwrap()).unwrap();
    }
    let standalone = exe1_recipe.extract(&base_set).unwrap();
    assert!(standalone.ds_voices.is_none(), "standalone EXE1 without B6XJ must not have ds_voices");

    // EXE1 with optional B6XJ extracts the full 104-clip OSS voice bank.
    let with_oss = exe1_recipe.extract(&source.read(&exe1_recipe).unwrap()).unwrap();
    let exe1_voices = with_oss.ds_voices.as_ref().expect("EXE1 with B6XJ must extract OSS voices");
    assert_eq!(exe1_voices.len(), 104);
    assert_eq!(exe1_voices, oss_voices);

    // A damaged optional B6XJ donor must skip voices without discarding valid optional EXE2 assets.
    let exe2_recipe = recipe("exe2");
    if let Ok(exe2_images) = source.find(exe2_recipe.roms()) {
        let mut mixed = exe1_recipe.rom_set();
        for image in source.find(exe1_recipe.roms()).unwrap() {
            mixed.insert(image.read().unwrap()).unwrap();
        }
        for image in exe2_images {
            mixed.insert(image.read().unwrap()).unwrap();
        }
        let mut bad_oss = vec![0u8; 0x400];
        bad_oss[0x0C..0x10].copy_from_slice(b"B6XJ");
        bad_oss[0x20..0x24].copy_from_slice(&0x200u32.to_le_bytes());
        bad_oss[0x2C..0x30].copy_from_slice(&0x10u32.to_le_bytes());
        bad_oss[0x40..0x44].copy_from_slice(&0x220u32.to_le_bytes());
        bad_oss[0x44..0x48].copy_from_slice(&0x10u32.to_le_bytes());
        bad_oss[0x48..0x4C].copy_from_slice(&0x240u32.to_le_bytes());
        bad_oss[0x4C..0x50].copy_from_slice(&0x08u32.to_le_bytes());
        mixed.insert(bad_oss).unwrap();
        let extracted = exe1_recipe.extract(&mixed).unwrap();
        assert!(extracted.ds_voices.is_none(), "corrupted optional B6XJ must be skipped cleanly");
        let saito_extract::SoundBank::M4a(bank) = extracted.sound else { panic!() };
        assert_ne!(bank.songs[0x127], bank.songs[0xe3], "valid EXE2 optional cut-in chime must be preserved");
    }
}

#[test]
#[ignore = "requires the original EXE1 and OSS ROMs in $SAITO_ROMS"]
fn draw_banner_is_distinct_from_the_turn_16_banner() {
    for game in ["exe1", "oss"] {
        let r = recipe(game);
        let extracted = r.extract(&full_set(&r)).unwrap();
        let slot = |name: &str| usize::from(extracted.index.banners[name] / 4);
        for language in ["en", "ja", "zh-Hans"] {
            let hud = extracted.graphics.clone().for_language(language).hud;
            let draw = &hud.banners[slot("draw")];
            let max_mode = &hud.banners[slot("max-mode")];
            assert!(draw.glyphs != max_mode.glyphs, "{game}/{language}: Draw reused the turn 16 artwork");
            assert!(draw.glyphs.pixels.iter().any(|&c| c != 0), "{game}/{language}: empty pixel banner");
            assert_eq!(draw.x as usize + draw.glyphs.len() * 2, 120);
            assert!(draw.logo.is_some(), "{game}/{language}: missing sharp DRAW logo");
        }
    }
}
