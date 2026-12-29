//! Standalone 240x160 GBA Battle Chip GP live screen demo & screenshot dumper.
//!
//! Run interactively (X toggles auto-confirm, Z advances a manual page):
//!   SAITO_EXEGP_ROM=/path/to/exegp.gba cargo run --locked -p saito-gp-render --example gp_screen
//!
//! Dump sample comparison PNGs headlessly (no window / no audio):
//!   SAITO_EXEGP_ROM=/path/to/exegp.gba cargo run --locked -p saito-gp-render --example gp_screen -- --dump /tmp/gp-frames

use exegp_compat::{Catalog, Deck};
use saito_gp_battle::{Side, Socket};
use saito_gp_render::{Frame, GpAssets, GpSession, HEIGHT, Lang, PixelFont, WIDTH, render_scene};
use std::{cell::RefCell, env, fs, path::Path, rc::Rc, sync::Arc};

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(file, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

fn upscale_nearest(rgba: &[u8], w: usize, h: usize, scale: usize) -> Vec<u8> {
    let sw = w * scale;
    let sh = h * scale;
    let mut out = vec![0u8; sw * sh * 4];
    for y in 0..sh {
        let sy = y / scale;
        for x in 0..sw {
            let sx = x / scale;
            let si = (sy * w + sx) * 4;
            let di = (y * sw + x) * 4;
            out[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
        }
    }
    out
}

fn demo_decks(catalog: &Catalog, left_navi: u8, right_navi: u8) -> [Deck; 2] {
    let left = [
        (0, left_navi),
        (1, 1),
        (3, 4),
        (6, 23),
        (7, 31),
        (exegp_compat::R, 4),
        (exegp_compat::L, 9),
    ]
    .into_iter()
    .fold(Deck::default(), |d, (s, id)| {
        d.replacing(catalog, s, id).unwrap_or(d)
    });
    let right = [
        (0, right_navi),
        (1, 1),
        (3, 145),
        (6, 19),
        (7, 188),
        (exegp_compat::R, 16),
        (exegp_compat::L, 1),
    ]
    .into_iter()
    .fold(Deck::default(), |d, (s, id)| {
        d.replacing(catalog, s, id).unwrap_or(d)
    });
    [left, right]
}

fn dump_samples(rom: &[u8], out_dir: &Path, bg_id: u8) {
    fs::create_dir_all(out_dir).expect("create dump dir");
    let catalog = Catalog::read(rom).expect("valid GP catalog");
    let mut assets = GpAssets::read(rom).expect("valid GP assets");
    let mut font = PixelFont::new();
    let decks = demo_decks(&catalog, 200, 226); // MegaMan vs ColoredMan!
    let mut session =
        GpSession::new(catalog.clone(), decks, 0xe2ea, 0, bg_id, false, Lang::ZhHans).unwrap();
    let mut frame = Frame::new();

    let save = |name: &str, f: &Frame| {
        write_png(
            &out_dir.join(name),
            &upscale_nearest(&f.rgba, WIDTH, HEIGHT, 3),
            (WIDTH * 3) as u32,
            (HEIGHT * 3) as u32,
        );
    };

    // 1. Opening `BATTLE START!` centered hold (clean full-height BG2).
    for _ in 0..24 {
        session.tick();
    }
    let s_hold = session.scene(&mut assets);
    render_scene(&mut assets, &mut font, &s_hold, &mut frame);
    save("01_battle_start_hold.png", &frame);

    // Follow the opening events so a longer greeting cannot shift the deck shot.
    let mut got_greeting = false;
    let mut got_deck = false;
    let mut got_guard = false;
    let mut got_cutin = false;
    let mut got_turn = false;
    let mut got_callout = false;
    let mut pressed = false;
    for _ in 0..6000 {
        if got_deck && !pressed && session.battle().can_press(Socket::R) {
            pressed = session.press(Side::Left, Socket::R);
        }
        session.tick();
        let sc = session.scene(&mut assets);
        if sc.portrait == saito_gp_render::Portrait::MrProg && sc.show_prompt_arrow {
            if !got_deck && !got_greeting {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
                save("01b_battle_greeting.png", &frame);
                got_greeting = true;
            } else if got_turn && !got_callout {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
                save("05b_turn_callout.png", &frame);
                got_callout = true;
            }
        }
        if !got_deck
            && sc
                .deck_selection
                .as_ref()
                .is_some_and(|d| d.slide_x == 0 && d.lit_steps == 3)
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("02_program_deck_select.png", &frame);
            got_deck = true;
        }
        if !got_guard
            && sc
                .fighters
                .iter()
                .any(|f| f.guard_fly_in.is_some_and(|t| (10..=26).contains(&t)))
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("03_guard_fly_in.png", &frame);
            got_guard = true;
        }
        if !got_cutin
            && sc.cut_in.is_some_and(|c| c.elapsed >= 18)
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("04_operator_cut_in.png", &frame);
            got_cutin = true;
        }
        if !got_turn
            && sc.banner.is_some_and(|b| {
                b.kind == saito_gp_render::BannerKind::TurnStart && b.elapsed >= 24
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("05_turn_start_banner.png", &frame);
            got_turn = true;
        }
        if got_guard && got_cutin && got_callout {
            break;
        }
    }

    // 6. Multi-hit ROM damage digits + hit flash + screen shake (`Vulcan3` chip 52).
    let mh_left = [(0, 200), (1, 52), (3, 52), (6, 52)]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| {
            d.replacing(&catalog, s, id).unwrap_or(d)
        });
    let mh_right = [(0, 203), (1, 1), (3, 1), (6, 1)]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| {
            d.replacing(&catalog, s, id).unwrap_or(d)
        });
    let mut mh_session = GpSession::new(
        catalog.clone(),
        [mh_left, mh_right],
        0xe2ea,
        0,
        bg_id,
        false,
        Lang::ZhHans,
    )
    .unwrap();
    for _ in 0..1500 {
        mh_session.tick();
        let sc = mh_session.scene(&mut assets);
        if sc.fighters[1].popups.len() >= 2 {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("06_multihit_rom_digits.png", &frame);
            break;
        }
    }

    // 7..12. Phase 4 Stage VFX verification stills (FlameMan vs HubStyle matching reference video:
    //        BubbleWrap, Invis+Reticle, Guardian+Lightning, Meteors+Orange Speedlines, Yo-Yo3, SwordSlash).
    let p4_left = [
        (0, 231), // FlameMan
        (1, 146), // BblWrap
        (3, 91),  // Meteor3
        (6, 137), // Invis3
        (exegp_compat::R, 77), // Yo-Yo3
        (exegp_compat::L, 23), // Sword
    ]
    .into_iter()
    .fold(Deck::default(), |d, (s, id)| {
        d.replacing(&catalog, s, id).unwrap_or(d)
    });
    let p4_right = [
        (0, 234), // HubStyle
        (1, 131), // Guardian (Ojizousan)
        (3, 129), // RockCube
        (6, 23),  // Sword
        (exegp_compat::R, 130), // Prism
    ]
    .into_iter()
    .fold(Deck::default(), |d, (s, id)| {
        d.replacing(&catalog, s, id).unwrap_or(d)
    });
    let mut p4_session = GpSession::new(
        catalog.clone(),
        [p4_left, p4_right],
        0xe2ea,
        0,
        bg_id,
        false,
        Lang::ZhHans,
    )
    .unwrap();
    let mut got_bubble = false;
    let mut got_guardian = false;
    let mut got_meteors = false;
    let mut got_yoyo = false;
    let mut got_reticle = false;
    let mut got_sword = false;
    let mut pressed_r = false;
    for _ in 0..5000 {
        if !pressed_r && p4_session.battle().can_press(Socket::R) {
            pressed_r = p4_session.press(Side::Left, Socket::R);
        }
        p4_session.tick();
        let sc = p4_session.scene(&mut assets);
        if !got_bubble
            && sc.fighters.iter().any(|f| {
                matches!(
                    f.defense_visual,
                    Some(saito_gp_render::DefenseVisual::Barrier { is_bubble: true, .. })
                )
            })
            && sc.fighters.iter().any(|f| {
                matches!(
                    f.defense_visual,
                    Some(saito_gp_render::DefenseVisual::Summon(
                        saito_gp_render::SummonKind::Guardian { .. }
                    ))
                )
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("07_bubblewrap_and_guardian.png", &frame);
            got_bubble = true;
        }
        if !got_guardian
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::ElecStrike { lightning: true })
                    && v.elapsed >= v.contact
                    && v.elapsed <= v.contact + 8
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("08_guardian_lightning.png", &frame);
            got_guardian = true;
        }
        if !got_meteors
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::Meteors)
                    && v.elapsed >= v.contact.saturating_sub(4)
                    && v.elapsed <= v.contact + 8
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("09_meteors_orange_speed.png", &frame);
            got_meteors = true;
        }
        if !got_yoyo
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::YoYoBlade { .. })
                    && v.elapsed >= v.contact.saturating_sub(6)
                    && v.elapsed <= v.contact + 4
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("10_yoyo_blue_speed.png", &frame);
            got_yoyo = true;
        }
        if !got_reticle
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::LockOnReticle)
                    && (18..=24).contains(&v.elapsed)
            })
            && sc.fighters.iter().any(|f| {
                matches!(f.defense_visual, Some(saito_gp_render::DefenseVisual::Invisible))
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("11_invis_reticle.png", &frame);
            got_reticle = true;
        }
        if !got_sword
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::SwordSlash { .. })
                    && v.elapsed >= v.contact
                    && v.elapsed <= v.contact + 6
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("12_sword_slash.png", &frame);
            got_sword = true;
        }
        if got_bubble && got_guardian && got_meteors && got_yoyo && got_reticle && got_sword {
            break;
        }
    }

    // 8. Dedicated Guardian Lightning Counter + Yo-Yo3 showcase (FlameMan vs MegaMan!)
    let gl_left = [
        (0, 231), // FlameMan
        (1, 77),  // Yo-Yo3
        (3, 1),   // Cannon (hits Guardian -> triggers electrified angry Guardian lightning!)
        (6, 1),
        (exegp_compat::R, 77),
    ]
    .into_iter()
    .fold(Deck::default(), |d, (s, id)| {
        d.replacing(&catalog, s, id).unwrap_or(d)
    });
    let gl_right = [
        (0, 200), // MegaMan (500 HP so Guardian survives to counter!)
        (1, 131), // Guardian (Ojizousan)
        (3, 131),
        (6, 131),
    ]
    .into_iter()
    .fold(Deck::default(), |d, (s, id)| {
        d.replacing(&catalog, s, id).unwrap_or(d)
    });
    let mut gl_session = GpSession::new(
        catalog,
        [gl_left, gl_right],
        0xe2ea,
        0,
        bg_id,
        false,
        Lang::ZhHans,
    )
    .unwrap();
    let mut got_chip_drain = false;
    let mut got_chip_dmg_text = false;
    let mut got_chip_del_static = false;
    let mut got_guard_broken = false;
    for _ in 0..4000 {
        gl_session.tick();
        let sc = gl_session.scene(&mut assets);
        if !got_guardian
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::ElecStrike { lightning: true })
                    && v.elapsed >= v.contact
                    && v.elapsed <= v.contact + 8
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("08_guardian_lightning.png", &frame);
            got_guardian = true;
        }
        if !got_yoyo
            && sc.vfx.iter().any(|v| {
                matches!(v.kind, saito_gp_render::StageVfxKind::YoYoBlade { .. })
                    && v.elapsed >= v.contact.saturating_sub(4)
                    && v.elapsed <= v.contact + 4
            })
        {
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            save("10_yoyo_blade.png", &frame);
            got_yoyo = true;
        }
        if let saito_gp_render::Portrait::Card {
            side,
            chip_id,
            hp,
            max_hp,
            fx,
        } = sc.portrait
        {
            if !got_chip_drain
                && side == Side::Left
                && chip_id != 231
                && fx == saito_gp_render::CardFx::RedFlash
                && sc.message.is_empty()
                && hp > 0
                && hp < max_hp
            {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
                save("13_chip_drain_redflash.png", &frame);
                got_chip_drain = true;
            }
            if !got_chip_dmg_text
                && side == Side::Left
                && chip_id != 231
                && fx == saito_gp_render::CardFx::Normal
                && sc.message.contains("芯片")
                && sc.message.contains("伤害")
                && sc.text_reveal.is_none_or(|n| n >= 18)
            {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
                save("14_chip_damage_text.png", &frame);
                got_chip_dmg_text = true;
            }
            if !got_chip_del_static
                && side == Side::Left
                && fx == saito_gp_render::CardFx::Static
                && sc.message.contains("程序卡组中被删除")
                && sc.text_reveal.is_none_or(|n| n >= 16)
            {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
                save("15_chip_deleted_static.png", &frame);
                got_chip_del_static = true;
            }
            if !got_guard_broken
                && side == Side::Right
                && chip_id == 131
                && fx == saito_gp_render::CardFx::Static
                && sc.message.contains("防御槽")
                && sc.text_reveal.is_none_or(|n| n >= 20)
            {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
                save("16_guard_broken_static.png", &frame);
                got_guard_broken = true;
            }
        }
        if got_guardian
            && got_yoyo
            && got_chip_drain
            && got_chip_dmg_text
            && got_chip_del_static
            && got_guard_broken
        {
            break;
        }
    }

    println!(
        "Wrote Phase 4 + chip-damage PNG frames to {} (bubble={got_bubble} guardian={got_guardian} meteors={got_meteors} yoyo={got_yoyo} reticle={got_reticle} sword={got_sword} drain={got_chip_drain} dmg_txt={got_chip_dmg_text} del={got_chip_del_static} guard_brk={got_guard_broken})",
        out_dir.display()
    );
}

slint::slint! {
    export component GpScreenWindow inherits Window {
        title: "EXEGP 240x160 Battle Screen";
        width: 720px;
        height: 480px;
        background: #000000;
        in property <image> screen;
        callback key-press(string);
        forward-focus: fs;

        fs := FocusScope {
            width: 100%;
            height: 100%;
            key-pressed(ev) => {
                if !ev.repeat { root.key-press(ev.text); }
                accept
            }
            Image {
                width: 100%;
                height: 100%;
                source: root.screen;
                image-rendering: pixelated;
                image-fit: contain;
            }
        }
    }
}

fn prepare_audio(rom: &[u8]) -> Option<(saito_audio::AudioOut, usize)> {
    const REQUIRED: &[u16] = &[
        saito_gp_render::BGM_NAVI_BATTLE,
        saito_gp_render::BGM_RIVAL_BATTLE,
        saito_gp_render::BGM_FINAL_BATTLE,
        saito_gp_render::BGM_VICTORY,
        saito_gp_render::SFX_SLOT_CUTIN,
        saito_gp_render::SFX_DECK_TICK,
        saito_gp_render::SFX_HP_TICK,
        saito_gp_render::SFX_BARRIER,
        saito_gp_render::SFX_IMPACT,
        saito_gp_render::SFX_HEAVY_HIT,
        saito_gp_render::SFX_HEAL_BUFF,
        saito_gp_render::SFX_DECK_CONFIRM,
        saito_gp_render::SFX_CARD_STATIC,
        saito_gp_render::SFX_KO,
    ];
    let (mut bank, _) = m4a::rom::extract(rom).ok()?;
    if bank.players.len() != 7
        || REQUIRED
            .iter()
            .any(|&id| bank.song(m4a::SongId(id)).is_none())
    {
        return None;
    }
    let music = bank.players[0];
    let empty = m4a::bank::PlayerConfig {
        max_tracks: 0,
        ..music
    };
    bank.players.resize(32, empty);
    bank.players.swap(0, 31);
    for song in bank.songs.iter_mut().flatten() {
        if song.player == m4a::PlayerId(0) {
            song.player = m4a::PlayerId(31);
        }
    }
    let count = bank.songs.len();
    let songs = saito_audio::Songs::numbers(count);
    let out = saito_audio::AudioOut::new(Arc::new(bank), songs).ok()?;
    out.set_volume(0.65);
    Some((out, count))
}

fn main() {
    let rom_path = env::var_os("SAITO_EXEGP_ROM")
        .or_else(|| env::var_os("SAITO_EXEGP_US_ROM"))
        .expect("set SAITO_EXEGP_ROM or SAITO_EXEGP_US_ROM to a valid 8 MiB GP ROM");
    let rom = fs::read(rom_path).expect("read GP ROM");

    let args: Vec<String> = env::args().skip(1).collect();
    let mut bg_id = 0u8;
    if let Some(pos) = args.iter().position(|a| a == "--bg")
        && let Some(v) = args.get(pos + 1)
    {
        bg_id = v.parse().unwrap_or(0);
    }
    if let Some(pos) = args.iter().position(|a| a == "--dump") {
        let dir = args
            .get(pos + 1)
            .map(Path::new)
            .expect("--dump requires an output directory");
        dump_samples(&rom, dir, bg_id);
        return;
    }

    let catalog = Catalog::read(&rom).expect("valid GP catalog");
    let assets = GpAssets::read(&rom).expect("valid GP assets");
    let decks = demo_decks(&catalog, 200, 226);
    let session = GpSession::new(catalog.clone(), decks, 0xe2ea, 0, bg_id, false, Lang::ZhHans)
        .expect("valid GP session");

    let ui = GpScreenWindow::new().expect("create Slint window");
    struct State {
        catalog: Catalog,
        assets: GpAssets,
        font: PixelFont,
        session: GpSession,
        frame: Frame,
        paused: bool,
        stage: u8,
        right_navi: u8,
        audio: Option<(saito_audio::AudioOut, usize)>,
        audio_on: bool,
    }
    let state = Rc::new(RefCell::new(State {
        catalog,
        assets,
        font: PixelFont::new(),
        session,
        frame: Frame::new(),
        paused: false,
        stage: 0,
        right_navi: 226,
        audio: None,
        audio_on: false,
    }));

    let st_key = Rc::clone(&state);
    ui.on_key_press(move |key| {
        let mut s = st_key.borrow_mut();
        match key.as_str() {
            "x" | "X" => {
                let auto = !s.session.auto_confirm();
                s.session.set_auto_confirm(auto);
            }
            "z" | "Z" if !s.paused => s.session.confirm(),
            "r" | "R" => {
                s.session.press(Side::Left, Socket::R);
            }
            "l" | "L" => {
                s.session.press(Side::Left, Socket::L);
            }
            " " => s.paused = !s.paused,
            "b" | "B" => {
                let next = s.session.bg_id().wrapping_add(1) % 57;
                s.session.set_bg_id(next);
            }
            "t" | "T" => {
                let next = match s.session.lang() {
                    Lang::ZhHans => Lang::Native,
                    Lang::Native => Lang::ZhHans,
                };
                s.session.set_lang(next);
            }
            "f" | "F" => {
                s.stage = (s.stage + 1) % 7;
                let bg = s.session.bg_id();
                let lang = s.session.lang();
                let decks = demo_decks(&s.catalog, 200, s.right_navi);
                if let Ok(next) = GpSession::new(s.catalog.clone(), decks, 0xe2ea, s.stage, bg, false, lang) {
                    s.session = next;
                }
            }
            "n" | "N" => {
                s.right_navi = if s.right_navi >= 248 { 200 } else { s.right_navi + 1 };
                let bg = s.session.bg_id();
                let lang = s.session.lang();
                let decks = demo_decks(&s.catalog, 200, s.right_navi);
                if let Ok(next) = GpSession::new(s.catalog.clone(), decks, 0xe2ea, s.stage, bg, false, lang) {
                    s.session = next;
                }
            }
            "m" | "M" => {
                s.audio_on = !s.audio_on;
                if s.audio_on && s.audio.is_none() {
                    s.audio = prepare_audio(s.assets.rom());
                } else if !s.audio_on && let Some((out, _)) = s.audio.as_mut() {
                    out.handle(&[saito_audio::SoundCue::StopMusic]);
                }
            }
            _ => {}
        }
    });

    let timer = slint::Timer::default();
    let weak = ui.as_weak();
    let st_tick = Rc::clone(&state);
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(16),
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = st_tick.borrow_mut();
            if !s.paused {
                s.session.tick();
                let cues = s.session.take_cues();
                if s.audio_on && let Some((out, count)) = s.audio.as_mut() {
                    let count = *count;
                    for cue in cues {
                        match cue {
                            saito_gp_render::AudioCue::Bgm(id) if usize::from(id) < count => {
                                out.handle(&[saito_audio::SoundCue::Music(saito_audio::SoundId(id))]);
                            }
                            saito_gp_render::AudioCue::Sfx(id) if usize::from(id) < count => {
                                out.handle(&[saito_audio::SoundCue::Effect(saito_audio::SoundId(id))]);
                            }
                            saito_gp_render::AudioCue::Stop => {
                                out.handle(&[saito_audio::SoundCue::StopMusic]);
                            }
                            _ => {}
                        }
                    }
                    if out.buffered() < 0.08 {
                        out.tick();
                    }
                }
            }
            let State {
                assets,
                font,
                session,
                frame,
                ..
            } = &mut *s;
            let scene = session.scene(assets);
            render_scene(assets, font, &scene, frame);
            let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &frame.rgba,
                WIDTH as u32,
                HEIGHT as u32,
            );
            ui.set_screen(slint::Image::from_rgba8(buf));
        },
    );

    println!("Controls: X = Auto-confirm | Z = Confirm | R/L = Slot-In | Space = Pause | B = Next BG | F = Next Field | N = Next Opponent Navi | T = Zh/Native | M = Toggle Audio");
    ui.run().expect("run Slint window");
}
