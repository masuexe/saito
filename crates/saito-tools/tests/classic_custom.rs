//! Check the actual GBA and DS selection panels through the battle renderer.
use saito_battle::Battle;
use saito_battle::custom::Lockstep;
use saito_battle::input::{PlayerTick, keys};
use saito_frontend::game::{Options, load};
use saito_match::{Match, build::Builds};
use saito_render::{Consoles, Enhancements, textlayer::Rect};
use std::path::PathBuf;

#[test]
#[ignore = "requires the original ROMs in SAITO_ROMS"]
fn classic_panels_and_link_labels() {
    let options = Options {
        content: Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")),
        enhancements: Enhancements { hud: true, text: true, ..Enhancements::NONE },
        lang: "zh-Hans".into(),
        sound: false,
        ..Default::default()
    };
    for game in ["exe1", "exe2", "exe3", "exe4", "oss"] {
        let loaded = load(game, &options).unwrap();
        let c = &loaded.game.content;
        let m = if game == "exe4" {
            saito_match::parse(c, include_str!("widescreen/m4.toml")).unwrap()
        } else {
            let mut m = Match::empty(c, game).unwrap();
            let side = Builds::of(c, game).unwrap().new_build(c, if game == "exe3" { "white" } else { "" }).unwrap();
            m.sides = [side.clone(), side];
            m.rounds[0].stage = Some(saito_match::link_battle_stages(c, game)[0]);
            m
        };
        let mut setup = m.round(c, 0x5EED);
        setup.settings.effects |= saito_battle::setup::effects::LINK;
        let mut b = Battle::new(setup, c.clone());
        if matches!(game, "exe1" | "exe2" | "exe3") {
            let mut fight = b.clone();
            let mut renderer = loaded.graphics.renderer(options.enhancements, loaded.font.clone());
            let hud = &loaded.graphics.bundle.hud.shapes;
            let rim = hud.gauge_frame.as_ref().unwrap().parts[0].drawing.hash;
            let cells = hud.gauge_cells.as_ref().unwrap();
            fight.gauge.enabled = true;
            let full = saito_battle::hud::CustomGauge::FULL;
            for value in [full / 2, full] {
                fight.gauge.value = value;
                let f = renderer.render(&fight, [None, None]);
                let drawn = |hash| f.text.iter().filter_map(|t| t.drawn.as_ref()).flat_map(|d| &d.pieces).any(|p| p.drawing.hash == hash);
                assert!(drawn(rim) && f.text.iter().any(|t| t.text == "·CUSTOM·"), "{game} gauge frame");
                if value == full {
                    assert!(cells.full.iter().any(|d| drawn(d.hash)), "{game} full bar");
                    assert!(cells.l_or_r.iter().any(|d| drawn(d.hash)) && f.text.iter().any(|t| t.text == "L or R"), "{game} prompt");
                } else {
                    assert!(drawn(cells.empty.hash) && drawn(cells.filled.hash), "{game} partial fill");
                }
            }
        }
        let mut layers = Lockstep::new(&b);
        for _ in 0..600 {
            if b.presented(0).is_some_and(|s| s.screen.phase == saito_battle::custom::Phase::Choosing) && !layers.layers[0].is_up() {
                break;
            }
            layers.tick(&mut b, &Default::default(), Default::default());
        }
        let mut renderer = loaded.graphics.renderer(options.enhancements, loaded.font.clone());
        let a = &loaded.graphics.bundle.custom;
        let emblem = a.window_emblem.as_ref().unwrap();
        assert_eq!(a.shapes.window_emblem.len(), emblem.frames.len(), "{game}");
        let at = (8.0 * f32::from(emblem.x), 8.0 * f32::from(emblem.y) + 4.0);
        let mut seen = std::collections::BTreeSet::new();
        for step in 0..=emblem.steps.len() {
            let k = emblem.frame(step);
            seen.insert(k);
            let mut layer = layers.layers[0];
            layer.look.drawn.emblem = Some((0, step as u8));
            let f = renderer.render(&b, [Some(&layer), Some(&layers.layers[1])]);
            let items = if game == "oss" { &f.custom_panels[0].text } else { &f.text };
            let face = &a.shapes.window_emblem[k];
            let drawn = items.iter().filter_map(|t| t.drawn.as_ref())
                .find(|d| d.pieces.iter().any(|p| p.drawing.hash == face.hash && p.at == at))
                .unwrap_or_else(|| panic!("{game} missing emblem frame {k} at step {step}"));
            // The same drawing must cover the rim too, including the partial tiles above and below.
            let cells = drawn.cells.as_ref().unwrap();
            for y in emblem.y..emblem.y + emblem.height {
                for x in emblem.x..emblem.x + emblem.width {
                    assert!(cells.contains(&[x, y]), "{game} frame {k} missing ({x}, {y})");
                }
            }
        }
        assert_eq!(seen.len(), emblem.frames.len(), "{game}");
        if game == "exe4" {
            continue;
        }
        let frame = renderer.render(&b, layers.layers.each_ref().map(Some));
        let panel = if game == "oss" { &frame.custom_panels[0].text } else { &frame.text };
        for label in ["CHIP SELECT", "OK", "ADD"] {
            assert_eq!(panel.iter().filter(|t| t.text == label).count(), 1, "{game} {label}");
        }
        if matches!(game, "exe1" | "exe2" | "oss") {
            // Center the outlines on each plate, including the space between O and K.
            let mut text = saito_render::vfont::TextRenderer::new(loaded.font.clone().unwrap());
            let labels: &[(&str, f32)] = if game == "oss" {
                &[("CHIP SELECT", 38.0)]
            } else {
                &[("CHIP SELECT", 60.0), ("OK", 100.0), ("ADD", 100.0)]
            };
            for &(name, expected) in labels {
                let item = panel.iter().find(|t| t.text == name).unwrap();
                let saito_render::vfont::Role::Lettering(style) = item.role else { panic!("{game} {name}") };
                assert_eq!(style.font, saito_render::vfont::LetteringFont::Display);
                assert!(style.weight < saito_render::vfont::Lettering::BOLD);
                let (lo, hi) = text.ink_extent(name, item.role, item.rect.w).unwrap();
                let center = item.rect.x as f32 + item.fine.0 as f32 / 65536.0 + (lo + hi) / 2.0;
                assert!((center - expected).abs() < 0.01, "{game} {name} centered at {center}");
                if name == "OK" {
                    let (left, right) = text.ink_extent("O", item.role, item.rect.w).unwrap();
                    let (start, end) = text.ink_extent("K", item.role, item.rect.w).unwrap();
                    let gap = hi - lo - (right - left) - (end - start);
                    assert!((gap - 4.0).abs() < 0.5, "{game} OK spacing {gap}");
                }
            }
        }
        if matches!(game, "exe1" | "exe2") {
            // The label straddles the chip card's right border. P2 needs
            // the whole strip upright, independently of the chip preview.
            for mode in [Enhancements::NONE, options.enhancements] {
                let mut both = loaded.graphics.renderer(mode, loaded.font.clone());
                both.consoles = Consoles::Both;
                let f = both.render(&b, layers.layers.each_ref().map(Some));
                if mode.hud {
                    let mut xs: Vec<_> = f.text.iter().filter(|t| t.text == "CHIP SELECT").map(|t| t.rect.x).collect();
                    xs.sort_unstable();
                    assert_eq!(xs.len(), 2, "{game}");
                    assert_eq!(xs[1] - xs[0], 120, "{game}");
                } else {
                    // EXE2's cursor can overlap the plate from y=101.
                    for y in 99..101 {
                        let i = y * 240 + 40;
                        assert_eq!(f.pixels[i..i + 40], f.pixels[i + 120..i + 160], "{game} CHIP SELECT row {y}");
                    }
                }
            }
        }
        let map = a.shapes.window_maps[0].as_ref().unwrap();
        assert!(map.covers(0, a.rows() - 1));
        assert_eq!(a.shapes.column_cells.len(), if game == "oss" { 4 } else { 2 });
        assert_eq!(a.shapes.cursor.len(), 4);
        assert!(a.shapes.empty_icon.is_some() && a.shapes.element_frame.is_some());
        // The neutral dot is part of the symbol even though twelve families share it.
        if game != "exe1" {
            let center = 7 * 8 + 7;
            assert_ne!(a.elements.pixels[4 * 256 + center], 0, "{game}");
        }
        if game == "oss" {
            assert!(a.shapes.empty_column_icon.is_some());
            // The grey rails meet the emblem at y=32. Check the composited
            // pixels since fitting the 176px panel can split that row.
            let mut text = saito_render::vfont::TextRenderer::new(loaded.font.clone().unwrap());
            let grey = saito_render::compose::to_rgb(a.frame_palettes[0][2]);
            for scale in [3, 4, 5, 6] {
                let (w, h) = (240 * scale, 160 * scale);
                let mut out = vec![0; w * h];
                let place = saito_render::present::present(&frame, Some(&mut text), &mut out, w, h);
                let panel = saito_render::present::panel_placement(&place, &frame.custom_panels[0]);
                let join = (32.0 * panel.scale) as usize;
                for center in [89.5, 117.5] {
                    let x = (center * panel.scale) as usize;
                    for y in join - 1..=join + 1 {
                        assert_eq!(out[y * w + x], grey, "OSS rail at ({x}, {y}), {scale}x");
                    }
                }
            }
            renderer.consoles = Consoles::Both;
            for (turn, count) in [(1, "15"), (7, "9"), (15, "1")] {
                let mut battle = b.clone();
                battle.round.turn = turn;
                let frame = renderer.render(&battle, layers.layers.each_ref().map(Some));
                assert_eq!(frame.custom_panels.len(), 2);
                let labels: Vec<_> = frame.text.iter().filter(|t| t.rect.y == 17).collect();
                assert_eq!(labels.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["剩余", count, "回合"]);
                assert!(labels.iter().all(|t| frame.custom_panels.iter().all(|p| t.depth < p.depth_key)));
                battle.round.max_mode = true;
                let hidden = renderer.render(&battle, layers.layers.each_ref().map(Some));
                assert!(!hidden.text.iter().any(|t| t.text == "剩余"));
            }
        }
        if matches!(game, "exe2" | "exe3") {
            for tick in 0..20 {
                let held = if tick == 10 { keys::START } else { 0 };
                layers.tick(&mut b, &[PlayerTick::buttons(held), PlayerTick::default()], Default::default());
            }
            let ok = renderer.render(&b, layers.layers.each_ref().map(Some));
            let line = |words: &str| ok.text.iter().find(|t| t.text == words).unwrap_or_else(|| panic!("{game} missing {words}"));
            let (first, second) = (line("请选择"), line("芯片！"));
            assert_eq!(first.role, second.role, "{game} caption font and cap height");
            assert_eq!((first.rect.x, first.rect.w), (second.rect.x, second.rect.w), "{game} caption span");
            assert!(first.rect.y + first.rect.h <= second.rect.y);
        }
        if matches!(game, "exe1" | "oss") {
            let mut renderer = loaded.graphics.renderer(options.enhancements, loaded.font.clone());
            for i in 0..42 {
                let held = match i { 10 | 20 => keys::A, 15 => keys::START, _ => 0 };
                layers.tick(&mut b, &[PlayerTick::buttons(held), PlayerTick::default()], Default::default());
            }
            let waiting = renderer.render(&b, layers.layers.each_ref().map(Some));
            assert!(waiting.text.iter().any(|t| t.text == "改装中…"), "{game}");
            if game == "exe1" {
                assert!(waiting.text.iter().any(|t| t.drawn.is_some() && t.rect == Rect::new(148, 64, 64, 16)));
                let mut original = loaded.graphics.renderer(Enhancements::NONE, None);
                let pixel = original.render(&b, layers.layers.each_ref().map(Some));
                // The frame starts after 12 transparent columns and two rows.
                assert_eq!(pixel.pixels[66 * 240 + 160], loaded.graphics.bundle.hud.waiting_palette[4]);
            }
        }
    }
}

#[test]
#[ignore = "requires the original ROMs in SAITO_ROMS"]
fn classic_program_advance_banners() {
    let content_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
    for (game, lang, want_text, want_logo) in [
        ("oss", "zh-Hans", "程序强化", false),
        ("oss", "ja", "プログラムアドバンス", false),
        ("oss", "en", "PROGRAM ADVANCE", false),
        ("exe1", "zh-Hans", "程序强化", false),
        ("exe1", "ja", "プログラムアドバンス", false),
        ("exe1", "en", "ADVANCE", true),
    ] {
        let options = Options {
            content: Some(content_dir.clone()),
            enhancements: Enhancements { hud: true, text: true, ..Enhancements::NONE },
            lang: lang.into(),
            sound: false,
            ..Default::default()
        };
        let loaded = load(game, &options).unwrap();
        let c = &loaded.game.content;
        let pa_id = c.defs.roles().banner(saito_battle::content::BannerRole::ProgramAdvance);
        let mut m = Match::empty(c, game).unwrap();
        let side = Builds::of(c, game).unwrap().new_build(c, "").unwrap();
        m.sides = [side.clone(), side];
        m.rounds[0].stage = Some(saito_match::link_battle_stages(c, game)[0]);
        let mut setup = m.round(c, 0x5EED);
        setup.settings.effects |= saito_battle::setup::effects::LINK;
        let mut b = Battle::new(setup, c.clone());
        let no_buttons = [PlayerTick::default(); 2];
        for _ in 0..600 {
            if b.round.mode == saito_battle::battle::mode::CUSTOM && b.round.init != 0 {
                break;
            }
            b.tick(&no_buttons, Default::default());
        }
        let steps = c.rules().effects.banner;
        b.custom.sides[0].screen.as_mut().unwrap().hud.start(pa_id, true, steps);
        for _ in 0..10 {
            b.tick(&no_buttons, Default::default());
        }
        let mut renderer = loaded.graphics.renderer(options.enhancements, loaded.font.clone());
        let frame = renderer.render(&b, [None, None]);
        let label = frame
            .text
            .iter()
            .find(|t| t.text == want_text)
            .unwrap_or_else(|| panic!("{game}/{lang}: missing vectorized PA text {want_text:?}"));
        let ink = label.ink.as_ref().expect("PA text must carry Ink");
        let pal = &loaded.graphics.bundle.hud.banner_palette;
        if game == "oss" {
            assert!(ink.fill.contains(&pal[5]) && ink.fill.contains(&pal[6]), "oss/{lang}: must preserve light-blue/white gradient");
            assert_eq!(ink.rim, Some(pal[2]), "oss/{lang}: must preserve blue rim");
        }
        if want_logo {
            let logo = loaded.graphics.bundle.hud.banners[1].logo.as_ref().expect("exe1/en PA logo");
            assert!(
                frame.text.iter().filter_map(|t| t.drawn.as_ref()).flat_map(|d| &d.pieces).any(|p| p.drawing.hash == logo.hash),
                "{game}/{lang}: missing vectorized PA arrowheads"
            );
        }
    }
}

#[test]
#[ignore = "requires the original ROMs in SAITO_ROMS"]
fn classic_battle_banners() {
    use saito_battle::content::BannerRole;
    let dump_dir = std::env::var("DUMP_BANNERS_DIR").ok().map(PathBuf::from);
    if let Some(dir) = &dump_dir {
        let _ = std::fs::create_dir_all(dir);
    }
    let content_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let cases: &[(&str, &str, &[(BannerRole, usize, &str)])] = &[
        (
            "oss",
            "zh-Hans",
            &[
                (BannerRole::RoundStart, 0, "BATTLE START!"),
                (BannerRole::Win, 2, "ENEMY DELETED"),
                (BannerRole::LoseJudged, 3, "ROCKMAN DELETED"),
                (BannerRole::MaxMode, 4, "FINAL MATCH"),
            ],
        ),
        (
            "exe1",
            "zh-Hans",
            &[
                (BannerRole::RoundStart, 0, "BATTLE START!"),
                (BannerRole::Win, 2, "ENEMY DELETED"),
                (BannerRole::LoseJudged, 3, "ROCKMAN DELETED"),
                (BannerRole::MaxMode, 4, "MAX MODE"),
            ],
        ),
        (
            "exe1",
            "en",
            &[
                (BannerRole::RoundStart, 0, "BATTLE START!"),
                (BannerRole::Win, 2, "ENEMY DELETED"),
                (BannerRole::LoseJudged, 3, "MEGAMAN DELETED"),
                (BannerRole::MaxMode, 4, "MAX MODE"),
            ],
        ),
    ];
    for &(game, lang, banners) in cases {
        let options = Options {
            content: Some(content_dir.clone()),
            enhancements: Enhancements { hud: true, text: true, ..Enhancements::NONE },
            lang: lang.into(),
            sound: false,
            ..Default::default()
        };
        let loaded = load(game, &options).unwrap();
        let c = &loaded.game.content;
        let mut m = Match::empty(c, game).unwrap();
        let side = Builds::of(c, game).unwrap().new_build(c, "").unwrap();
        m.sides = [side.clone(), side];
        m.rounds[0].stage = Some(saito_match::link_battle_stages(c, game)[0]);
        let mut setup = m.round(c, 0x5EED);
        setup.settings.effects |= saito_battle::setup::effects::LINK;
        let mut base_battle = Battle::new(setup, c.clone());
        let no_buttons = [PlayerTick::default(); 2];
        for _ in 0..40 {
            base_battle.tick(&no_buttons, Default::default());
        }
        let steps = c.rules().effects.banner;
        let mut text_r = saito_render::vfont::TextRenderer::new(loaded.font.clone().unwrap());
        let mut strip_rgba: Vec<u8> = Vec::new();
        let (w, h, crop_y0, crop_h) = (240 * 4, 160 * 4, 56 * 4, 32 * 4);
        for &(role, idx, want_text) in banners {
            let id = c.defs.roles().banner(role);
            let bar = loaded.graphics.bundle.hud.banners[idx]
                .bar
                .as_ref()
                .unwrap_or_else(|| panic!("{game}/{lang}: banner[{idx}] ({want_text}) missing extracted SVG bar"));
            let mut b = base_battle.clone();
            b.banner.start(id, true, steps);
            for _ in 0..8 {
                b.banner.tick();
            }
            let mut renderer = loaded.graphics.renderer(options.enhancements, loaded.font.clone());
            let frame = renderer.render(&b, [None, None]);
            let label = frame
                .text
                .iter()
                .find(|t| t.text == want_text)
                .unwrap_or_else(|| panic!("{game}/{lang}: missing vectorized banner text {want_text:?}"));
            assert!(label.ink.as_ref().and_then(|i| i.rim).is_some(), "{game}/{lang}: {want_text} must keep its rim");
            assert!(
                frame.text.iter().filter_map(|t| t.drawn.as_ref()).flat_map(|d| &d.pieces).any(|p| p.drawing.hash == bar.hash),
                "{game}/{lang}: {want_text} missing drawn SVG bar"
            );
            if dump_dir.is_some() {
                let mut out = vec![0u32; w * h];
                saito_render::present::present(&frame, Some(&mut text_r), &mut out, w, h);
                for &px in &out[crop_y0 * w..(crop_y0 + crop_h) * w] {
                    strip_rgba.extend_from_slice(&[(px >> 16) as u8, (px >> 8) as u8, px as u8, 255]);
                }
            }
        }
        if let Some(dir) = &dump_dir {
            let path = dir.join(format!("{game}-{lang}-hd.png"));
            let file = std::fs::File::create(&path).unwrap();
            let mut enc = png::Encoder::new(file, w as u32, (crop_h * banners.len()) as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&strip_rgba).unwrap();
        }
    }
}
