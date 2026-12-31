//! Pixel-accurate `240x160` GBA Battle Chip GP battle renderer and 60Hz live player.
//!
//! Pure software framebuffer rendering with zero UI/window dependencies, designed
//! to plug directly into Saito's main battle viewport, menu demo reel, and replay viewer.

pub mod assets;
pub mod render;
pub mod session;
pub mod text;

pub use assets::{
    BannerArt, BannerKind, BattleVfxAssets, CardStatic, DamageDigitsAssets, GpAssets,
    OperatorCutIn, ProgramDeckAssets, RomDefenseVisual, RomImpactStep, RomObj15Step, RomPose,
    RomSprite, RomVfxTables, SpeedlineStrip, VfxSheet,
};
pub use render::{
    BannerOverlay, BgFade, BgFadeTone, CardFx, CardOverlay, CutInOverlay, DamagePopup,
    DeckSelectionView, DefenseVisual, FighterView, Frame, HEIGHT, HpTone, PipState, PopupKind,
    Portrait, RenderScene, RomDefenseSlot, RomDefenseState, RomVfxEffect, SpeedlineBg, StageVfx,
    StageVfxKind, SummonKind, WIDTH, card_overlay, render_scene,
};
pub use session::{
    AudioCue, BGM_FINAL_BATTLE, BGM_NAVI_BATTLE, BGM_RIVAL_BATTLE, BGM_VICTORY, GpSession, Lang,
    ReplayInput, ReplaySummary, SFX_AQUA, SFX_BARRIER, SFX_BUSTER, SFX_BUSTER_CHARGE, SFX_CANNON,
    SFX_CARD_STATIC, SFX_DAMAGE, SFX_DASH, SFX_DECK_CONFIRM, SFX_DECK_TICK, SFX_ELEC, SFX_FLAME,
    SFX_GUARD, SFX_HEAL_BUFF, SFX_HEAVY_HIT, SFX_HIT, SFX_HP_TICK, SFX_IMPACT, SFX_IMPACT_ALT,
    SFX_IMPACT_ELEM, SFX_KO, SFX_RECOVER, SFX_SHOT, SFX_SLOT_CUTIN, SFX_SLOT_IN, SFX_SLOT_MISS, SFX_SWORD,
    SFX_SWORD_SLASH, SFX_THROW, SFX_THROW_ALT, SFX_WARP, SFX_WIND, summarize_replay,
};
pub use text::PixelFont;

#[cfg(test)]
mod tests {
    use super::*;
    use exegp_compat::{Catalog, Deck};
    use saito_gp_battle::{Side, Socket};
    use std::{env, fs};

    // Full battles include the greeting, actor and result pages, even in replay.
    const BATTLE_TIMEOUT: u32 = 60 * 10 * 60;

    #[test]
    fn rejects_invalid_or_truncated_rom() {
        assert!(GpAssets::read(&[]).is_none());
        assert!(GpAssets::read(&vec![0xff; 0x800000]).is_none());
    }

    #[test]
    fn card_overlay_mirrors_dialog_card_visibility() {
        let fighter = FighterView {
            navi_id: 200,
            hp: 500,
            max_hp: 500,
            hp_tone: HpTone::White,
            pips: [PipState::Ready; 3],
            active_pip: None,
            pose_token: 0,
            offset_x: 0,
            offset_y: 0,
            visible: true,
            hit_flash: false,
            defense_chip: None,
            defense_visual: None,
            rom_defense: None,
            guard_fly_in: None,
            paralyzed: false,
            popups: Vec::new(),
        };
        let mut scene = RenderScene {
            tick: 0,
            bg_id: 0,
            speedlines: None,
            bg_fade: None,
            stage: 0,
            turn: 1,
            shake_x: 0,
            shake_y: 0,
            fighters: [fighter.clone(), fighter],
            vfx: Vec::new(),
            rom_vfx: Vec::new(),
            gauges: [0, 0],
            slot_in_entry: [None, None],
            entry_offset: [12; 2],
            slot_in_flash: None,
            deck_selection: None,
            cut_in: None,
            slot_flash_alpha: 0,
            native_text: false,
            prog_speaking: false,
            portrait: Portrait::None,
            message: String::new(),
            dialog_slide_y: 0,
            text_reveal: None,
            show_prompt_arrow: false,
            banner: None,
            auto_confirm: false,
            in_action: false,
        };
        assert_eq!(card_overlay(&scene), None);

        scene.portrait = Portrait::Card { side: Side::Left, chip_id: 1, hp: 100, max_hp: 100, fx: CardFx::Normal };
        scene.dialog_slide_y = 12;
        scene.slot_flash_alpha = 64;
        assert_eq!(
            card_overlay(&scene),
            Some(CardOverlay { chip_id: 1, x: 0, y: 100, fx: CardFx::Normal, flash_alpha: 64 }),
        );

        scene.portrait = Portrait::Card { side: Side::Right, chip_id: 206, hp: 500, max_hp: 500, fx: CardFx::RedFlash };
        scene.dialog_slide_y = 0;
        assert_eq!(
            card_overlay(&scene),
            Some(CardOverlay { chip_id: 206, x: 176, y: 88, fx: CardFx::RedFlash, flash_alpha: 64 }),
        );

        // Static noise, hidden slide, cut-in, and deck selection hide the HD card overlay.
        scene.portrait = Portrait::Card { side: Side::Left, chip_id: 1, hp: 0, max_hp: 100, fx: CardFx::Static };
        assert_eq!(card_overlay(&scene), None);

        scene.portrait = Portrait::Card { side: Side::Left, chip_id: 1, hp: 100, max_hp: 100, fx: CardFx::Normal };
        scene.dialog_slide_y = 64;
        assert_eq!(card_overlay(&scene), None);

        scene.dialog_slide_y = 0;
        scene.cut_in = Some(CutInOverlay { side: Side::Left, operator_idx: 0, elapsed: 0, duration: 24 });
        assert_eq!(card_overlay(&scene), None);

        scene.cut_in = None;
        scene.deck_selection = Some(DeckSelectionView {
            slide_x: 0,
            slots: [[0; 12]; 2],
            spent: [[false; 12]; 2],
            paths: [[0; 3]; 2],
            lit_steps: 0,
            active_step: None,
        });
        assert_eq!(card_overlay(&scene), None);
    }

    #[test]
    fn subrect_blitters_reject_overflowing_rects_without_panicking() {
        let mut frame = Frame::new();
        let src = [255u8; 4];
        frame.blit_subrect(&src, 1, usize::MAX, 0, 1, 1, 0, 0, false, false, 255);
        frame.blit_subrect(&src, 0, 0, 0, 1, 1, 0, 0, false, false, 255);
        frame.blit_subrect(&src, usize::MAX, 0, 0, 1, 1, 0, 0, false, false, 255);
        frame.blit_subrect_tinted(
            &src,
            1,
            usize::MAX,
            0,
            1,
            1,
            0,
            0,
            false,
            false,
            [255, 255, 255, 255],
            255,
        );
        frame.blit_subrect_tinted(
            &src,
            usize::MAX,
            0,
            0,
            1,
            1,
            0,
            0,
            false,
            false,
            [255, 255, 255, 255],
            255,
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn decodes_all_hud_floors_backgrounds_and_navis_on_both_regions() {
        for var in ["SAITO_EXEGP_ROM", "SAITO_EXEGP_US_ROM"] {
            let Some(path) = env::var_os(var) else {
                continue;
            };
            let rom = fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom)
                .unwrap_or_else(|| panic!("{var}: failed to decode GpAssets"));
            assert_eq!(assets.top_hud.tiles.len(), 96);
            assert_eq!(assets.dialog.prog_tiles.len(), 40);
            assert_eq!(assets.dialog.chip_hp_bar.len(), 7);
            assert_eq!(assets.banners.len(), 11);
            assert_eq!(assets.banner(BannerKind::BattleStart).width, 136);
            assert_eq!(assets.banner(BannerKind::BattleStart).height, 16);
            assert_eq!(assets.banner(BannerKind::TurnStart).width, 120);
            assert_eq!(assets.banner(BannerKind::NetNaviLogout).width, 144);
            assert_eq!(assets.card_static.tiles.len(), 16);
            assert_eq!(assets.damage_digits.digits.len(), 10);
            assert_eq!(assets.vfx.speed_blue.width, 256);
            assert_eq!(assets.vfx.speed_orange.width, 256);
            assert_eq!(assets.vfx.smoke_ring.variants.len(), 4);
            assert_eq!(assets.vfx.hit_splash.variants.len(), 4);
            assert_eq!(assets.vfx.sword_slash.width, 112);
            assert_eq!(assets.vfx.yoyo.variants.len(), 3);
            assert_eq!(assets.program_deck.tiles.len(), 48);
            assert_eq!(assets.cut_ins.len(), 7);
            for op in &assets.cut_ins {
                assert_eq!((op.width, op.height), (64, 160));
            }
            assert!(assets.gauge.entry_text.len() >= 6);
            assert!(assets.gauge.chip_ok_text.len() >= 6);
            assert_eq!(assets.floors.len(), 7);
            for bg_id in 0..57u8 {
                let bg = assets.background(bg_id);
                assert!(bg.is_some(), "{var}: failed to decode BG {bg_id}");
            }
            for chip_id in 1..=190u8 {
                let icon = assets.chip_icon(chip_id);
                assert!(icon.is_some(), "{var}: failed to decode ChipIcon {chip_id}");
            }
            for navi_id in 200..=248u8 {
                let navi = assets.navi(navi_id)
                    .unwrap_or_else(|| panic!("{var}: failed to decode Navi {navi_id}"));
                let slot = assets::NaviSprite::sprite_slot(navi_id).unwrap();
                assert_eq!(
                    navi.scripts[11].len(),
                    usize::from(session::CANNON_WINDUP[slot]),
                    "{var}: Cannon windup for Navi {navi_id}"
                );
                let icon = assets.chip_icon(navi_id);
                assert!(icon.is_some(), "{var}: failed to decode Navi ChipIcon {navi_id}");
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn renders_240x160_battle_frames_and_accepts_realtime_slot_in() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        let left = [(0, 200), (1, 1), (3, 4), (6, 23), (exegp_compat::R, 4), (exegp_compat::L, 9)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 226), (1, 1), (3, 145), (6, 19)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        // Opening frame renders cleanly with non-zero pixels across top HUD, stage, and dialogue box.
        let s0 = session.scene(&mut assets);
        render_scene(&mut assets, &mut font, &s0, &mut frame);
        assert_eq!(frame.rgba.len(), WIDTH * HEIGHT * 4);
        assert!(frame.rgba.iter().any(|&b| b != 0));

        // Queue a real-time R Slot-In press and run until the battle finishes cleanly.
        let mut pressed = false;
        for _ in 0..BATTLE_TIMEOUT {
            session.tick();
            if !pressed && session.battle().can_press(Socket::R) {
                assert!(session.press(Side::Left, Socket::R));
                pressed = true;
            }
            if session.finished().is_some() {
                break;
            }
        }
        assert!(pressed, "expected live Slot-In press window");
        assert!(session.finished().is_some(), "expected battle to reach KO/Decision");

        let end_scene = session.scene(&mut assets);
        render_scene(&mut assets, &mut font, &end_scene, &mut frame);
        assert_eq!(frame.rgba.len(), WIDTH * HEIGHT * 4);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn invalid_slot_press_never_deadlocks_and_high_hp_never_overflows() {
        let mut rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        // P1-2: Set Navi 200 HP and Chip 1 HP to 16384 (u16 * 4 would overflow u16).
        let navi_hp_off = 0x2a1ae0 + 200 * 16;
        let chip_hp_off = 0x2a1ae0 + 16;
        rom[navi_hp_off..navi_hp_off + 2].copy_from_slice(&16384u16.to_le_bytes());
        rom[chip_hp_off..chip_hp_off + 2].copy_from_slice(&16384u16.to_le_bytes());
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // P1-1: Only R socket is populated; L socket is empty.
        let left = [(0, 200), (1, 1), (exegp_compat::R, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let mut session =
            GpSession::new(catalog, [left, Deck::default()], 0xe2ea, 0, 0, false, Lang::ZhHans)
                .unwrap();

        // Must render without u16 multiplication overflow.
        let s0 = session.scene(&mut assets);
        assert_eq!(s0.fighters[0].hp, 16384);

        // Pressing empty L socket must be rejected so pressing valid R still succeeds.
        assert!(!session.press(Side::Left, Socket::L));
        assert!(session.press(Side::Left, Socket::R));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn deterministic_replay_and_seek_match_live_battle_exactly() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();

        let left = [
            (0, 200),
            (1, 1),
            (3, 4),
            (6, 23),
            (exegp_compat::R, 4),
            (exegp_compat::L, 9),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 226), (1, 1), (3, 145), (6, 19), (exegp_compat::R, 16)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut live =
            GpSession::new(catalog.clone(), [left, right], 0xe2ea, 0, 17, false, Lang::ZhHans)
                .unwrap();
        let mut pressed_r = false;
        let mut pressed_l = false;
        for _ in 0..BATTLE_TIMEOUT {
            if !pressed_r && live.battle().can_press(Socket::R) {
                pressed_r = live.press(Side::Left, Socket::R);
            } else if pressed_r && !pressed_l && live.battle().can_press(Socket::L) {
                pressed_l = live.press(Side::Left, Socket::L);
            }
            live.tick();
            if live.finished().is_some() {
                break;
            }
        }
        assert!(pressed_r, "expected live R Slot-In");
        let stop = live.finished().expect("live battle finished");
        let inputs = live.recorded_inputs().to_vec();
        assert!(!inputs.is_empty(), "expected recorded Slot-In inputs");

        // Headless summary must match live battle outcome & step count.
        let summary = summarize_replay(&catalog, [left, right], 0xe2ea, 0, false, &inputs).unwrap();
        assert_eq!(summary.stop, Some(stop));
        assert_eq!(summary.total_steps, live.step_index());
        assert!(!summary.turn_starts.is_empty());

        // Playback session must reproduce exact final HP, turn, and Stop outcome.
        let mut playback = GpSession::replay(
            catalog.clone(),
            [left, right],
            0xe2ea,
            0,
            17,
            false,
            Lang::ZhHans,
            inputs.clone(),
        )
        .unwrap();
        // Live presses are ignored in replay mode.
        assert!(!playback.press(Side::Left, Socket::R));
        for _ in 0..BATTLE_TIMEOUT {
            playback.tick();
            if playback.finished().is_some() {
                break;
            }
        }
        assert_eq!(playback.finished(), Some(stop));
        assert_eq!(playback.battle().state().health, live.battle().state().health);
        assert_eq!(playback.battle().state().turn, live.battle().state().turn);

        // Seeking backward to midpoint and playing to end reproduces exact outcome.
        let mid = summary.total_steps / 2;
        playback.seek_to_step(mid).unwrap();
        assert_eq!(playback.step_index(), mid);
        for _ in 0..BATTLE_TIMEOUT {
            playback.tick();
            if playback.finished().is_some() {
                break;
            }
        }
        assert_eq!(playback.finished(), Some(stop));
        assert_eq!(playback.battle().state().health, live.battle().state().health);

        // Seeking to 100% (summary.total_steps) must land directly in Finished(stop).
        playback.seek_to_step(0).unwrap();
        assert_eq!(playback.finished(), None);
        playback.seek_to_step(summary.total_steps).unwrap();
        assert_eq!(playback.finished(), Some(stop));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn phase1_banners_mirrored_cards_rolling_hp_and_ko_static() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        // Strong P1 deck vs low-HP P2 deck so we hit Opening, Left/Right cards, Turn Start,
        // rolling HP, and KO static + NETNAVI LOGOUT!
        let left = [(0, 200), (1, 32), (3, 32), (6, 32), (exegp_compat::R, 32)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 234), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        // Opening shows BATTLE START! banner with no bottom dialog box.
        let s0 = session.scene(&mut assets);
        assert_eq!(s0.portrait, Portrait::None);
        assert_eq!(s0.banner.map(|b| b.kind), Some(BannerKind::BattleStart));
        render_scene(&mut assets, &mut font, &s0, &mut frame);

        let mut saw_left_card = false;
        let mut saw_right_card = false;
        let mut saw_rolling_hp = false;
        let mut saw_logout_banner = false;
        let mut saw_win_banner = false;
        let mut saw_static_card = false;
        let mut saw_first_line = false;

        for _ in 0..4000 {
            session.tick();
            let sc = session.scene(&mut assets);
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            if let Portrait::Card { side, fx, .. } = sc.portrait {
                if side == Side::Left {
                    saw_left_card = true;
                } else {
                    saw_right_card = true;
                }
                if fx == CardFx::Static {
                    saw_static_card = true;
                }
            }
            if let Some((first, _)) = sc.message.split_once('\n')
                && sc.text_reveal == Some(first.chars().filter(|c| !c.is_control()).count())
            {
                saw_first_line = true;
            }
            let target_hp = session.battle().state().health.navis;
            if sc.fighters[0].hp != target_hp[0] || sc.fighters[1].hp != target_hp[1] {
                saw_rolling_hp = true;
            }
            if sc.banner.map(|b| b.kind) == Some(BannerKind::NetNaviLogout) {
                saw_logout_banner = true;
            }
            if sc.banner.map(|b| b.kind) == Some(BannerKind::Win) {
                saw_win_banner = true;
            }
            if session.outro_done() {
                break;
            }
        }

        assert!(saw_left_card, "expected Left-side mirrored card");
        assert!(saw_right_card, "expected Right-side mirrored card");
        assert!(saw_rolling_hp, "expected smooth rolling HP transition");
        assert!(saw_first_line, "expected a complete first line before the next one");
        assert!(saw_static_card, "expected ROM CRT static card on KO");
        assert!(saw_logout_banner, "expected NETNAVI LOGOUT banner on KO");
        assert!(saw_win_banner, "expected WIN banner before outro_done()");
        assert!(session.outro_done(), "expected outro_done() to settle cleanly");

        // Regression: resuming after seek_to_step must not rewind typewriter on the sought step.
        session.seek_to_step(1).unwrap();
        assert_eq!(session.scene(&mut assets).text_reveal, None);
        session.tick();
        assert_eq!(
            session.scene(&mut assets).text_reveal,
            None,
            "resuming a sought step must keep its settled full text until the next event"
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn mr_prog_announces_each_turn_between_the_banner_and_first_action() {
        for (var, first, last, ink_pixels) in [
            (
                "SAITO_EXEGP_ROM",
                "1ターン!! ファイト!",
                "10ターン!! ファイト!",
                151,
            ),
            (
                "SAITO_EXEGP_US_ROM",
                "Turn 1!! Fight!",
                "Turn 10!! Fight!",
                203,
            ),
        ] {
            let Some(path) = env::var_os(var) else {
                continue;
            };
            let rom = fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let catalog = Catalog::read(&rom).unwrap();
            // Mirrored Barriers keep both players alive through FINAL TURN.
            let decks = [200, 239].map(|navi| {
                (0..=9).fold(Deck::default(), |d, slot| {
                    d.replacing(&catalog, slot, if slot == 0 { navi } else { 145 })
                        .unwrap()
                })
            });
            let mut session =
                GpSession::replay(catalog, decks, 0x3f52, 0, 0, true, Lang::Native, vec![])
                    .unwrap();
            let mut font = PixelFont::new();
            let mut frame = Frame::new();
            let mut turns = Vec::new();
            let mut banner = None;
            let mut page_start = None;
            let mut final_step = None;
            for _ in 0..BATTLE_TIMEOUT {
                session.tick();
                let sc = session.scene(&mut assets);
                if let Some(b) = sc.banner
                    && matches!(b.kind, BannerKind::TurnStart | BannerKind::FinalTurn)
                {
                    banner = Some(b.kind);
                    page_start = Some(sc.tick + 1);
                }
                let Some(elapsed) = page_start.map(|t| sc.tick.saturating_sub(t)) else {
                    continue;
                };
                if !(2..32).contains(&elapsed) {
                    continue;
                }
                assert!(sc.banner.is_none() && sc.deck_selection.is_none() && !sc.in_action);
                assert_eq!(sc.portrait, Portrait::MrProg);
                assert_eq!(sc.show_prompt_arrow, (12..22).contains(&elapsed));
                match elapsed {
                    2 => {
                        let kind = if sc.turn == 10 {
                            BannerKind::FinalTurn
                        } else {
                            BannerKind::TurnStart
                        };
                        assert_eq!(banner.take(), Some(kind));
                        assert_eq!(sc.dialog_slide_y, 48);
                        turns.push(sc.turn);
                    }
                    10 => assert_eq!(sc.text_reveal, Some(0)),
                    11 => assert_eq!(sc.text_reveal, Some(sc.message.chars().count())),
                    16 => {
                        assert_eq!(sc.dialog_slide_y, 0);
                        assert_eq!(sc.text_reveal, Some(sc.message.chars().count()));
                        if sc.turn == 1 {
                            assert_eq!(session.step_index(), 0);
                            assert_eq!(sc.message, first);
                            render_scene(&mut assets, &mut font, &sc, &mut frame);
                            // Native ink in the first 8x16 row at x=64, from A89J/A89E captures.
                            let rows = frame.rgba.as_chunks::<4>().0.as_chunks::<WIDTH>().0;
                            assert_eq!(rows[103][67], assets.dialog.box_pal[3]); // first glyph
                            assert_eq!(rows[128][22], assets.dialog.prog_pal[3]); // closed mouth
                            assert_eq!(rows[141][225], assets.dialog.box_pal[14]); // middle arrow
                            let pixels = rows[96..112].iter().flat_map(|row| &row[64..224]);
                            assert_eq!(
                                pixels.filter(|p| **p == assets.dialog.box_pal[3]).count(),
                                ink_pixels
                            );
                        } else if sc.turn == 10 {
                            assert_eq!(sc.message, last);
                            assert!(
                                last.chars()
                                    .all(|c| assets.region.battle_glyph(c).is_some())
                            );
                            final_step = Some(session.step_index());
                            break;
                        }
                    }
                    26 => assert_eq!((sc.dialog_slide_y, sc.text_reveal), (16, Some(0))),
                    _ => {}
                }
            }
            assert_eq!(turns, (1..=10).collect::<Vec<_>>());
            let final_step = final_step.expect("finished printing the last turn");
            session.seek_to_step(final_step).unwrap();
            session.set_lang(Lang::ZhHans);
            let page = (0..200)
                .find_map(|_| {
                    session.tick();
                    let sc = session.scene(&mut assets);
                    (sc.portrait == Portrait::MrProg && sc.show_prompt_arrow).then_some(sc)
                })
                .expect("resumed final turn after seeking");
            assert_eq!(session.step_index(), final_step);
            assert_eq!(page.message, "第10回合，开始！");
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn phase2_program_deck_slot_in_cutin_entry_bar_and_guard_fly_in() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        // Barrier (145) triggers GUARD badge fly-in; R=Cannon(4) & L=9 trigger Slot-In Entry + Cut-In!
        let left = [
            (0, 200),
            (1, 145),
            (3, 4),
            (6, 23),
            (exegp_compat::R, 4),
            (exegp_compat::L, 9),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 203), (1, 145), (3, 1), (6, 19), (exegp_compat::R, 16)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        let mut saw_battle_start = false;
        let mut saw_deck_selection = false;
        let mut saw_turn1_start_after_deck = false;
        let mut saw_guard_fly_in = false;
        let mut saw_slot_entry_bar = false;
        let mut saw_cut_in = false;
        let mut pressed = false;

        for _ in 0..10000 {
            if !pressed && session.battle().can_press(Socket::R) {
                pressed = session.press(Side::Left, Socket::R);
            }
            session.tick();
            let sc = session.scene(&mut assets);
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            if sc.banner.map(|b| b.kind) == Some(BannerKind::BattleStart) {
                saw_battle_start = true;
            }
            if saw_battle_start && sc.deck_selection.as_ref().is_some_and(|d| d.lit_steps >= 2) {
                saw_deck_selection = true;
            }
            if saw_deck_selection
                && sc.turn == 1
                && sc.deck_selection.is_none()
                && sc.banner.map(|b| b.kind) == Some(BannerKind::TurnStart)
            {
                saw_turn1_start_after_deck = true;
            }
            if sc.fighters.iter().any(|f| f.guard_fly_in.is_some()) {
                saw_guard_fly_in = true;
            }
            if sc.slot_in_entry[0].is_some() || sc.slot_in_entry[1].is_some() {
                saw_slot_entry_bar = true;
            }
            if sc.cut_in.is_some() {
                saw_cut_in = true;
            }
            if saw_turn1_start_after_deck
                && saw_guard_fly_in
                && saw_slot_entry_bar
                && saw_cut_in
            {
                break;
            }
        }

        assert!(saw_deck_selection, "expected dual PROGRAM DECK route selection");
        assert!(
            saw_turn1_start_after_deck,
            "expected Turn 1 TURN START! banner immediately after PROGRAM DECK closes"
        );
        assert!(saw_guard_fly_in, "expected GUARD badge fly-in animation");
        assert!(saw_slot_entry_bar, "expected row 19 native Slot-In Entry strip");
        assert!(saw_cut_in, "expected full-height Operator Slot-In Cut-In");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn phase3_rom_damage_digits_multihit_stagger_shake_and_sfx() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        // Chip 52 (Vulcan3 / 3-hit) + Chip 32 (HeroSwrd) + Chip 145 (Barrier) + Chip 110 (Recover)
        let left = [(0, 200), (1, 52), (3, 32), (6, 52), (exegp_compat::R, 52)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 203), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        let mut saw_deck_sfx = false;
        let mut saw_launch_sfx = false;
        let mut saw_impact_sfx = false;
        let mut saw_multihit_popups = false;
        let mut saw_shake = false;

        for _ in 0..2500 {
            session.tick();
            for cue in session.take_cues() {
                match cue {
                    AudioCue::Sfx(SFX_DECK_TICK | SFX_DECK_CONFIRM) => saw_deck_sfx = true,
                    AudioCue::Sfx(
                        SFX_CANNON
                        | SFX_SHOT
                        | SFX_SWORD
                        | SFX_FLAME
                        | SFX_THROW
                        | SFX_THROW_ALT
                        | SFX_WARP
                        | SFX_BUSTER,
                    ) => saw_launch_sfx = true,
                    AudioCue::Sfx(SFX_IMPACT | SFX_HEAVY_HIT | SFX_KO) => saw_impact_sfx = true,
                    _ => {}
                }
            }
            let sc = session.scene(&mut assets);
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            if sc.shake_x != 0 || sc.shake_y != 0 {
                saw_shake = true;
            }
            if sc.fighters.iter().any(|f| {
                f.popups
                    .iter()
                    .filter(|p| matches!(p.kind, PopupKind::Damage(_)))
                    .count()
                    >= 2
            }) {
                saw_multihit_popups = true;
            }
            if saw_deck_sfx && saw_launch_sfx && saw_impact_sfx && saw_multihit_popups && saw_shake
            {
                break;
            }
        }

        assert!(saw_deck_sfx, "expected ROM Program Deck selection SFX");
        assert!(saw_launch_sfx, "expected ROM attack launch SFX");
        assert!(saw_impact_sfx, "expected ROM hit impact SFX");
        assert!(
            saw_multihit_popups,
            "expected staggered multi-hit ROM bitmap damage popups"
        );
        assert!(saw_shake, "expected arena impact screen shake");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn phase4_stage_vfx_barriers_summons_invis_reticle_and_speedlines() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        // Deck packed with signature Phase 4 chips:
        // Left: FlameMan(231), BblWrap(146), Invis3(137), Meteor3(91), R=Yo-Yo3(77), L=Sword(23)
        // Right: HubStyle(234), Guardian(131), RockCube(129), HeatShot(12), R=Prism(130)
        let left = [
            (0, 231),
            (1, 146),
            (3, 137),
            (6, 91),
            (exegp_compat::R, 77),
            (exegp_compat::L, 23),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [
            (0, 234),
            (1, 131),
            (3, 129),
            (6, 12),
            (exegp_compat::R, 130),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        let mut saw_bubble = false;
        let mut saw_invis = false;
        let mut saw_summon = false;
        let mut saw_reticle = false;
        let mut saw_speedlines = false;
        let mut saw_attack_vfx = false;
        let mut pressed = false;

        // Slot-In occurs on step 38, after the actor and result pages.
        for _ in 0..14000 {
            if !pressed && session.battle().can_press(Socket::R) {
                pressed = session.press(Side::Left, Socket::R);
            }
            session.tick();
            let sc = session.scene(&mut assets);
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            for f in &sc.fighters {
                match f.defense_visual {
                    Some(DefenseVisual::Barrier { is_bubble: true, .. }) => saw_bubble = true,
                    Some(DefenseVisual::Invisible) => saw_invis = true,
                    Some(DefenseVisual::Summon(_)) => saw_summon = true,
                    _ => {}
                }
            }
            saw_speedlines |= sc.speedlines.is_some();
            for fx in &sc.vfx {
                if matches!(fx.kind, StageVfxKind::LockOnReticle) {
                    saw_reticle = true;
                }
                if matches!(
                    fx.kind,
                    StageVfxKind::Meteors
                        | StageVfxKind::YoYoBlade { .. }
                        | StageVfxKind::FireBreath
                        | StageVfxKind::ElecStrike { .. }
                        | StageVfxKind::SwordSlash { .. }
                        | StageVfxKind::ShotBolt
                ) {
                    saw_attack_vfx = true;
                }
            }
            for fx in &sc.rom_vfx {
                if matches!(fx, RomVfxEffect::Impact { impact_id: 58, .. }) {
                    saw_reticle = true;
                }
                if matches!(fx, RomVfxEffect::Impact { .. } | RomVfxEffect::Sprite { .. }) {
                    saw_attack_vfx = true;
                }
            }
            if session.outro_done()
                || (saw_speedlines && saw_attack_vfx && saw_reticle && saw_bubble && saw_invis && saw_summon)
            {
                break;
            }
        }

        assert!(saw_bubble, "expected BubbleWrap translucent sphere visual");
        assert!(saw_invis, "expected Invis ghosting defense visual");
        assert!(saw_summon, "expected Guardian/RockCube/Prism stage summon visual");
        assert!(saw_reticle, "expected Lock-On reticle VFX");
        assert!(saw_speedlines, "expected ROM horizontal speedline BG2 takeover");
        assert!(saw_attack_vfx, "expected choreographed stage attack VFX");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn per_chip_damage_drain_delete_and_guard_break_sequence() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();

        // Left: FlameMan(231) with low-HP chips (Invis3=137 hp=40, FstGauge=161 hp=120, Cannon=1 hp=60)
        // Right: MegaMan(200) with Guardian(131) -> counters Cannon for 150 dmg + splash_all onto Left's deck!
        let left = [(0, 231), (1, 137), (3, 1), (6, 161)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 200), (1, 131), (3, 131), (6, 131)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();
        let mut frame = Frame::new();

        let mut saw_navi_dmg_card = false;
        let mut saw_chip_drain_redflash = false;
        let mut saw_chip_intermediate_hp = false;
        let mut saw_chip_dmg_text = false;
        let mut saw_chip_deleted_static = false;
        let mut saw_guard_broken = false;
        let mut hp_tick_frames = Vec::new();
        let mut saw_card_static_sfx = false;
        let mut saw_wrong_damage_107 = false;

        for frame_idx in 0..4000u32 {
            session.tick();
            for cue in session.take_cues() {
                if cue == AudioCue::Sfx(SFX_HP_TICK) {
                    hp_tick_frames.push(frame_idx);
                } else if cue == AudioCue::Sfx(SFX_CARD_STATIC) {
                    saw_card_static_sfx = true;
                } else if cue == AudioCue::Sfx(SFX_DAMAGE) {
                    saw_wrong_damage_107 = true;
                }
            }
            let sc = session.scene(&mut assets);
            render_scene(&mut assets, &mut font, &sc, &mut frame);
            if let Portrait::Card {
                side,
                chip_id,
                hp,
                max_hp,
                fx,
            } = sc.portrait
            {
                if side == Side::Left && chip_id == 231 && sc.message.contains("受到了") {
                    saw_navi_dmg_card = true;
                }
                if side == Side::Left && matches!(chip_id, 1 | 137 | 161) {
                    if fx == CardFx::RedFlash && sc.message.is_empty() {
                        saw_chip_drain_redflash = true;
                    }
                    if sc.message.is_empty() && hp > 0 && hp < max_hp {
                        saw_chip_intermediate_hp = true;
                    }
                    if fx == CardFx::Normal && sc.message.contains("芯片") && sc.message.contains("伤害") {
                        saw_chip_dmg_text = true;
                    }
                    if fx == CardFx::Static && hp == 0 && sc.message.contains("程序卡组中被删除") {
                        saw_chip_deleted_static = true;
                    }
                }
                if side == Side::Right && chip_id == 131 && fx == CardFx::Static && sc.message.contains("防御槽") {
                    saw_guard_broken = true;
                }
            }
            if saw_navi_dmg_card
                && saw_chip_drain_redflash
                && saw_chip_intermediate_hp
                && saw_chip_dmg_text
                && saw_chip_deleted_static
                && saw_guard_broken
                && hp_tick_frames.len() >= 10
                && saw_card_static_sfx
            {
                break;
            }
        }

        assert!(saw_navi_dmg_card, "expected defender Navi damage card readout");
        assert!(saw_chip_drain_redflash, "expected crimson RedFlash during chip HP-drain animation");
        assert!(saw_chip_intermediate_hp, "expected smoothly interpolating intermediate chip HP bar ticks");
        assert!(saw_chip_dmg_text, "expected per-chip damage amount readout");
        assert!(saw_chip_deleted_static, "expected CRT static deletion card when chip HP reaches 0");
        assert!(saw_guard_broken, "expected Guard Box shatter/removal static beat for Guardian");
        assert!(
            hp_tick_frames.len() >= 10 && hp_tick_frames.windows(2).any(|w| w[1] - w[0] == 3),
            "expected repeating 3-frame SFX 118 cues during card HP drain, got {hp_tick_frames:?}"
        );
        assert!(saw_card_static_sfx, "expected ROM SFX 167 cue when card transitions to CRT static");
        assert!(!saw_wrong_damage_107, "must not emit unused SFX 107 during card HP drain");

        // Regression (Astra P1): resuming after seek_to_step on a multi-chip damage event
        // must advance promptly within ~35 frames (never stall for hundreds of invisible report frames).
        let target_step = session.step_index();
        session.seek_to_step(target_step).unwrap();
        let mut ticks_to_advance = 0u32;
        while session.step_index() == target_step && ticks_to_advance < 120 {
            session.tick();
            ticks_to_advance += 1;
        }
        assert!(
            ticks_to_advance <= 40,
            "expected prompt advance after seek_to_step resume, took {ticks_to_advance} ticks"
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn speedlines_only_activate_on_slot_in_and_match_side_color() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // PvP battle with Meteors(91) & high-AP HeroSwrd(179), NO Slot-In presses:
        // BG2 must NEVER switch to speedlines during normal Program or Navi attacks.
        let left = [(0, 231), (1, 91), (3, 179), (6, 91), (exegp_compat::R, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 200), (1, 91), (3, 179), (6, 1), (exegp_compat::R, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut no_slot = GpSession::new(
            catalog.clone(),
            [left, right],
            0xe2ea,
            0,
            0,
            true,
            Lang::ZhHans,
        )
        .unwrap();
        for _ in 0..2000 {
            no_slot.tick();
            let sc = no_slot.scene(&mut assets);
            assert_eq!(
                sc.speedlines, None,
                "normal Program/Navi attacks without Slot-In must not activate speedlines"
            );
            if no_slot.finished().is_some() {
                break;
            }
        }

        // Now trigger Left Slot-In (Blue) and Right Slot-In (Orange) in PvP and verify colors & turn reset.
        // Give both sides FstGauge (161, +50% gauge) and R+L sockets so Slot-In reliably inserts!
        let s_left = [
            (0, 231),
            (1, 161),
            (3, 161),
            (6, 1),
            (exegp_compat::R, 4),
            (exegp_compat::L, 4),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let s_right = [
            (0, 200),
            (1, 161),
            (3, 161),
            (6, 1),
            (exegp_compat::R, 4),
            (exegp_compat::L, 4),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let mut with_slot =
            GpSession::new(catalog, [s_left, s_right], 0xe2ea, 0, 0, true, Lang::ZhHans).unwrap();
        let mut saw_blue = false;
        let mut saw_orange = false;
        let mut saw_reset_after = false;
        for _ in 0..8000 {
            let gauges = with_slot.battle().state().gauges.unwrap_or([0, 0]);
            if !saw_blue && gauges[0] >= 50 {
                let _ = with_slot.press(Side::Left, Socket::R)
                    || with_slot.press(Side::Left, Socket::L);
            } else if saw_blue && !saw_orange && gauges[1] >= 50 {
                let _ = with_slot.press(Side::Right, Socket::R)
                    || with_slot.press(Side::Right, Socket::L);
            }
            with_slot.tick();
            let sc = with_slot.scene(&mut assets);
            if sc.speedlines == Some(SpeedlineBg::Blue) {
                saw_blue = true;
            }
            if sc.speedlines == Some(SpeedlineBg::Orange) {
                saw_orange = true;
            }
            if saw_orange && sc.speedlines.is_none() {
                saw_reset_after = true;
                break;
            }
            if with_slot.finished().is_some() {
                break;
            }
        }
        assert!(saw_blue, "expected Left Slot-In to activate Blue speedlines");
        assert!(saw_orange, "expected Right Slot-In to activate Orange speedlines");
        if with_slot.finished().is_none() {
            assert!(
                saw_reset_after,
                "expected speedlines to reset to normal BG at turn end/next turn"
            );
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn deleted_chips_never_resurrect_on_next_turn_program_deck() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // Populate all 9 tree slots with low-HP chips (Cannon id=1, 30 HP) on P2 vs high-AP
        // deck-splash attacks (Yo-Yo3 id=56 / Meteors id=60) on P1, with a high-HP Navi on P2
        // (FlameMan id=231, 600 HP) so the battle spans multiple turns after chips are deleted.
        let left = [
            (0, 200),
            (1, 56),
            (2, 56),
            (3, 56),
            (4, 56),
            (5, 56),
            (6, 56),
            (7, 56),
            (8, 56),
            (9, 56),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [
            (0, 231),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 1),
            (6, 1),
            (7, 1),
            (8, 1),
            (9, 1),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, true, Lang::ZhHans).unwrap();

        let mut ever_deleted = [[false; 12]; 2];
        let mut verified_next_turn_off_path_x = false;

        for _ in 0..16000 {
            session.tick();
            let st = session.battle().state();
            for side in 0..2 {
                for slot in 1..12usize {
                    if st.destroyed[side][slot] {
                        ever_deleted[side][slot] = true;
                    } else {
                        assert!(
                            !ever_deleted[side][slot],
                            "deleted chip at side={side} slot={slot} resurrected in battle state"
                        );
                    }
                }
            }
            let sc = session.scene(&mut assets);
            if let Some(deck) = &sc.deck_selection
                && sc.turn >= 2
                && deck.lit_steps >= 1
            {
                for side in 0..2 {
                    for slot in 1..12usize {
                        if ever_deleted[side][slot] && deck.slots[side][slot] != 0 {
                            assert!(
                                deck.spent[side][slot],
                                "deleted chip at side={side} slot={slot} resurrected on Turn {} PROGRAM DECK (path={:?})",
                                sc.turn,
                                deck.paths[side]
                            );
                            if !deck.paths[side].contains(&slot) {
                                verified_next_turn_off_path_x = true;
                            }
                        }
                    }
                }
            }
            if verified_next_turn_off_path_x || session.finished().is_some() {
                break;
            }
        }

        assert!(
            verified_next_turn_off_path_x,
            "expected at least one chip deleted on an earlier turn to stay X off-path on a later turn's PROGRAM DECK"
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn rom_anim_table_drives_sword_warp_and_verified_sfx_across_regions() {
        let jp_rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let jp_cat = Catalog::read(&jp_rom).unwrap();
        if let Some(us_path) = env::var_os("SAITO_EXEGP_US_ROM") {
            let us_rom = fs::read(us_path).unwrap();
            let us_cat = Catalog::read(&us_rom).unwrap();
            for jp_chip in jp_cat.entries() {
                let us_chip = us_cat.get(jp_chip.id).unwrap();
                assert_eq!(
                    jp_chip.anim, us_chip.anim,
                    "JP/US ROM animation table mismatch on chip {}",
                    jp_chip.id
                );
            }
        }
        // Spot-check verified ROM action classes (`0x081CCD04`):
        // Cannon (1) -> Action 1, ShotGun (4) -> Action 2, JungleBomb (20) -> Action 4,
        // Sword (23) -> Action 5, Barrier (145) -> Action 6, GutsPnch (46) -> Action 7,
        // DashAtk (48) -> Action 11, Vulcan (51) -> Action 12, FlameCrash (62) -> Action 14.
        assert_eq!(jp_cat.get(1).unwrap().anim[0], 1);
        assert_eq!(jp_cat.get(4).unwrap().anim[0], 2);
        assert_eq!(jp_cat.get(20).unwrap().anim[0], 4);
        assert_eq!(jp_cat.get(23).unwrap().anim[0], 5);
        assert_eq!(jp_cat.get(145).unwrap().anim[0], 6);
        assert_eq!(jp_cat.get(46).unwrap().anim[0], 7);
        assert_eq!(jp_cat.get(48).unwrap().anim[0], 11);
        assert_eq!(jp_cat.get(51).unwrap().anim[0], 12);
        assert_eq!(jp_cat.get(62).unwrap().anim[0], 14);

        let mut assets = GpAssets::read(&jp_rom).unwrap();
        // Left: MegaMan (200) with Sword (23), Cannon (1), ShotGun (4) -> tests Action 5 warp (+54px) + SFX 152/135/128/164/155!
        let left = [(0, 200), (1, 23), (3, 1), (6, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&jp_cat, s, id).unwrap());
        let right = [(0, 202), (1, 23), (3, 1), (6, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&jp_cat, s, id).unwrap());
        let mut session =
            GpSession::new(jp_cat, [left, right], 0xe2ea, 0, 0, true, Lang::ZhHans).unwrap();

        let mut saw_sword_warp_54 = false;
        let mut saw_warp_sfx = false;
        let mut saw_sword_sfx = false;
        let mut saw_cannon_sfx = false;
        let mut saw_shot_sfx = false;
        let mut saw_impact_155 = false;

        for _ in 0..4500 {
            session.tick();
            for cue in session.take_cues() {
                match cue {
                    AudioCue::Sfx(SFX_WARP) => saw_warp_sfx = true,
                    AudioCue::Sfx(SFX_SWORD_SLASH) => saw_sword_sfx = true,
                    AudioCue::Sfx(SFX_CANNON) => saw_cannon_sfx = true,
                    AudioCue::Sfx(SFX_SHOT) => saw_shot_sfx = true,
                    AudioCue::Sfx(SFX_IMPACT) => saw_impact_155 = true,
                    _ => {}
                }
            }
            let sc = session.scene(&mut assets);
            if sc.fighters[0].offset_x == 54 || sc.fighters[1].offset_x == -54 {
                saw_sword_warp_54 = true;
            }
            if saw_sword_warp_54
                && saw_warp_sfx
                && saw_sword_sfx
                && saw_cannon_sfx
                && saw_shot_sfx
                && saw_impact_155
            {
                break;
            }
            if session.finished().is_some() {
                break;
            }
        }

        assert!(saw_sword_warp_54, "expected Sword/GutsMan warp to +/-54px");
        assert!(saw_warp_sfx, "expected ROM SFX_WARP (152)");
        assert!(saw_sword_sfx, "expected ROM SFX_SWORD_SLASH (129)");
        assert!(saw_cannon_sfx, "expected ROM SFX_CANNON (128)");
        assert!(saw_shot_sfx, "expected ROM SFX_SHOT (164)");
        assert!(saw_impact_155, "expected ROM SFX_IMPACT (155)");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn navi_idle_follows_rom_script0_loop_and_hold_tokens() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // Animated 0xFE idle loops: FlameMan (231: 0/17 every 3t) and HeatMan (225: 15..=19 every 2t).
        let fm = assets.navi(231).unwrap();
        assert!(fm.script_loops[0]);
        assert_eq!((0..6u64).map(|t| fm.idle_token(t)).collect::<Vec<_>>(), vec![0, 0, 0, 17, 17, 17]);
        let hm = assets.navi(225).unwrap();
        assert!(hm.script_loops[0]);
        assert_eq!(hm.idle_token(0), 15);
        assert_eq!(hm.idle_token(8), 19);

        // Hold-last 0xFF idle Navis: Style-Change HeatGuts (235) holds token 1; SharkMan (218) holds token 2.
        let hg = assets.navi(235).unwrap();
        assert!(!hg.script_loops[0]);
        assert_eq!(hg.idle_token(0), 1);
        assert_eq!(hg.idle_token(100), 1);
        let sm = assets.navi(218).unwrap();
        assert!(!sm.script_loops[0]);
        assert_eq!(sm.idle_token(0), 2);
        assert_eq!(sm.idle_token(100), 2);

        // Verify live GpSession Opening phase cycles FlameMan's idle pose tokens over consecutive ticks.
        let left = [(0, 231), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 235), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, false, Lang::ZhHans).unwrap();

        let mut fm_tokens = Vec::new();
        for _ in 0..8 {
            let sc = session.scene(&mut assets);
            fm_tokens.push(sc.fighters[0].pose_token);
            assert_eq!(
                sc.fighters[1].pose_token, 1,
                "HeatGuts (235) must hold ROM script 0 token 1 while idle"
            );
            session.tick();
        }
        assert!(
            fm_tokens.contains(&0) && fm_tokens.contains(&17),
            "FlameMan (231) must animate between script 0 tokens 0 and 17 while idle, got {fm_tokens:?}"
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn hurt_navi_returns_to_idle_after_script3_completes() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // FireMan (209): script 0 idle tokens are 0..=5; script 3 hurt ends on token 10 (39t).
        // Hit FireMan with Cannon (1) + Yo-Yo3 (56) so a long multi-beat damage report follows contact.
        let left = [(0, 209), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 200), (1, 56), (3, 56), (6, 56)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, true, Lang::ZhHans).unwrap();

        let mut saw_hurt_pose = false;
        let mut saw_return_to_idle_same_step = false;
        let mut hurt_step = None;

        for _ in 0..5000 {
            session.tick();
            let sc = session.scene(&mut assets);
            let tok = sc.fighters[0].pose_token;
            let step = session.step_index();
            if tok == 23 || tok == 24 || tok == 25 {
                saw_hurt_pose = true;
                hurt_step = Some(step);
            } else if saw_hurt_pose && hurt_step == Some(step) && tok <= 5 {
                saw_return_to_idle_same_step = true;
                break;
            }
            if session.finished().is_some() {
                break;
            }
        }

        assert!(saw_hurt_pose, "expected FireMan to enter script 3 hurt recoil on hit");
        assert!(
            saw_return_to_idle_same_step,
            "expected FireMan to return to script 0 idle (0..=5) during the same step once script 3 finishes"
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn rom_vfx_bank_and_impact_engine_decode_and_render() {
        let jp_rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let mut jp_assets = GpAssets::read(&jp_rom).unwrap();

        // Decode EVERY single ROM VFX meta-sprite across cat 2 (92), cat 3 (20), cat 4 (19), cat 5 (5).
        for (cat, count) in [(2u8, 92u8), (3, 20), (4, 19), (5, 5)] {
            for sub in 0..count {
                let sp = jp_assets
                    .vfx_sprite(cat, sub)
                    .unwrap_or_else(|| panic!("JP cat {cat} sub {sub} failed to decode"));
                assert!(!sp.poses.is_empty(), "JP cat {cat} sub {sub} has no poses");
                assert!(!sp.scripts.is_empty(), "JP cat {cat} sub {sub} has no scripts");
            }
        }
        assert_eq!(jp_assets.rom_vfx.impact_scripts.len(), 139);
        assert_eq!(jp_assets.rom_vfx.obj15_table.len(), 65);
        assert_eq!(jp_assets.rom_vfx.obj5_defenses.len(), 32);

        // Verify byte-for-byte parity with US ROM when present (`SAITO_EXEGP_US_ROM`, with `SAITO_BNBCC_ROM` alias).
        if let Some(us_path) = env::var_os("SAITO_EXEGP_US_ROM")
            .or_else(|| env::var_os("SAITO_BNBCC_ROM"))
        {
            let us_rom = fs::read(us_path).unwrap();
            let mut us_assets = GpAssets::read(&us_rom).unwrap();
            assert_eq!(jp_assets.rom_vfx.impact_scripts, us_assets.rom_vfx.impact_scripts);
            assert_eq!(jp_assets.rom_vfx.obj14_table, us_assets.rom_vfx.obj14_table);
            assert_eq!(jp_assets.rom_vfx.obj15_table, us_assets.rom_vfx.obj15_table);
            assert_eq!(jp_assets.rom_vfx.obj5_defenses, us_assets.rom_vfx.obj5_defenses);
            assert_eq!(jp_assets.rom_vfx.def_sub_map, us_assets.rom_vfx.def_sub_map);
            assert_eq!(jp_assets.rom_vfx.obj7_to_impact, us_assets.rom_vfx.obj7_to_impact);
            assert_eq!(jp_assets.rom_vfx.act3_obj6, us_assets.rom_vfx.act3_obj6);
            assert_eq!(jp_assets.rom_vfx.act9_obj6, us_assets.rom_vfx.act9_obj6);
            assert_eq!(jp_assets.rom_vfx.act10_obj6, us_assets.rom_vfx.act10_obj6);
            assert_eq!(jp_assets.rom_vfx.act11_obj6, us_assets.rom_vfx.act11_obj6);
            assert_eq!(jp_assets.rom_vfx.act12_obj10, us_assets.rom_vfx.act12_obj10);
            assert_eq!(jp_assets.rom_vfx.act13_obj10, us_assets.rom_vfx.act13_obj10);
            for (cat, count) in [(2u8, 92u8), (3, 20), (4, 19), (5, 5)] {
                for sub in 0..count {
                    assert!(
                        us_assets.vfx_sprite(cat, sub).is_some(),
                        "US cat {cat} sub {sub} failed to decode"
                    );
                }
            }
        }

        // Live battle covering Action 1 (Cannon), Action 2 (ShotGun), Action 3 (MiniBomb),
        // Action 5 (Sword), Action 6 (Recover + Barrier + RockCube), and `def_action == 2` ROM defenses!
        let catalog = Catalog::read(&jp_rom).unwrap();
        let left = [
            (0, 200),
            (1, 23),  // Sword (Action 5 -> impact 30, SFX 129)
            (2, 16),  // MiniBomb (Action 3 -> obj9 arc + impact 15)
            (3, 1),   // Cannon (Action 1 -> cat 2 sub 0 + impact 1)
            (4, 117), // Recover10 (Action 6 -> impact 57, SFX 126)
            (5, 4),   // ShotGun (Action 2 -> cat 2 sub 5 + impact 2)
            (6, 152), // Barrier (Action 6 -> impact 58, def_action == 2)
            (7, 129), // RockCube (def_action == 2)
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [
            (0, 209),
            (1, 152), // Barrier
            (2, 114), // BubbleWrap (def_action == 2)
            (3, 23),  // Sword
            (4, 16),  // MiniBomb
            (5, 4),   // ShotGun
            (6, 62),  // FlameCrash (Action 14 -> impact 136)
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(jp_assets.rom_vfx.clone());
        let mut font = PixelFont::new();
        let mut frame = Frame::new();

        let mut saw_rom_impact = false;
        let mut saw_rom_sprite = false;
        let mut saw_rom_defense = false;
        let mut saw_sword_129 = false;
        let mut saw_deploy_120 = false;

        for _ in 0..6000 {
            session.tick();
            for cue in session.take_cues() {
                match cue {
                    AudioCue::Sfx(129) => saw_sword_129 = true,
                    AudioCue::Sfx(120) => saw_deploy_120 = true,
                    _ => {}
                }
            }
            let sc = session.scene(&mut jp_assets);
            if sc.fighters.iter().any(|f| f.rom_defense.is_some()) {
                saw_rom_defense = true;
            }
            for fx in &sc.rom_vfx {
                match fx {
                    RomVfxEffect::Impact { .. } => saw_rom_impact = true,
                    RomVfxEffect::Sprite { .. } | RomVfxEffect::Obj15 { .. } => {
                        saw_rom_sprite = true
                    }
                }
            }
            if !sc.rom_vfx.is_empty() || sc.fighters.iter().any(|f| f.rom_defense.is_some()) {
                render_scene(&mut jp_assets, &mut font, &sc, &mut frame);
            }
            if saw_rom_impact && saw_rom_sprite && saw_rom_defense && saw_sword_129 && saw_deploy_120 {
                break;
            }
            if session.finished().is_some() {
                break;
            }
        }

        assert!(saw_rom_impact, "expected RomVfxEffect::Impact playback");
        assert!(saw_rom_sprite, "expected RomVfxEffect::Sprite (Cannon/ShotGun/Bomb)");
        assert!(saw_rom_defense, "expected FighterView::rom_defense (obj[5] cat 3)");
        assert!(saw_sword_129, "expected ROM Sword slash SFX 129");
        assert!(saw_deploy_120, "expected ROM Barrier/Defense deploy SFX 120");

        // Regression checks for Astra review findings:
        // 1) Sword (23) emits SFX 129 exactly ONCE per Sword step (no duplicate at contact-6 & contact-3),
        //    and seeking to that Sword step + ticking never replays stale SFX 129.
        let sword_left = [(0, 200), (1, 23), (3, 23), (6, 23)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&Catalog::read(&jp_rom).unwrap(), s, id).unwrap());
        let sword_right = [(0, 200), (1, 145), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&Catalog::read(&jp_rom).unwrap(), s, id).unwrap());
        let cat2 = Catalog::read(&jp_rom).unwrap();
        let mut s_sess = GpSession::new(cat2.clone(), [sword_left, sword_right], 0xe2ea, 0, 0, true, Lang::ZhHans)
            .unwrap()
            .with_rom_vfx(jp_assets.rom_vfx.clone());
        let mut sword_step: Option<u32> = None;
        let mut sfx129_on_step = 0u32;
        let mut saw_defense_break_state = false;
        let mut saw_defense_idle_starts_near_zero = false;
        for _ in 0..4000 {
            s_sess.tick();
            let cur_step = s_sess.step_index();
            let sc = s_sess.scene(&mut jp_assets);
            for f in &sc.fighters {
                if let Some(rd) = f.rom_defense {
                    if rd.state == RomDefenseState::Break {
                        saw_defense_break_state = true;
                    }
                    if rd.state == RomDefenseState::Idle && rd.elapsed <= 2 {
                        saw_defense_idle_starts_near_zero = true;
                    }
                }
            }
            let is_sword_step = sc.rom_vfx.iter().any(|fx| matches!(fx, RomVfxEffect::Impact { impact_id: 30, .. }));
            if is_sword_step && sword_step.is_none() {
                sword_step = Some(cur_step);
            }
            for cue in s_sess.take_cues() {
                if cue == AudioCue::Sfx(129) && sword_step == Some(cur_step) {
                    sfx129_on_step += 1;
                }
            }
            if sword_step.is_some_and(|st| cur_step > st) && saw_defense_break_state && saw_defense_idle_starts_near_zero {
                break;
            }
            if s_sess.finished().is_some() {
                break;
            }
        }
        assert_eq!(sfx129_on_step, 1, "Sword step must emit SFX 129 exactly once, got {sfx129_on_step}");
        assert!(saw_defense_break_state, "expected consumed defense to transition to RomDefenseState::Break");
        assert!(saw_defense_idle_starts_near_zero, "expected freshly deployed defense idle elapsed to start near 0");

        let target_sword_step = sword_step.expect("expected a Sword step");
        s_sess.seek_to_step(target_sword_step).unwrap();
        let _ = s_sess.take_cues();
        s_sess.tick();
        assert!(
            !s_sess.take_cues().contains(&AudioCue::Sfx(129)),
            "resuming after seek_to_step must not replay stale SFX 129"
        );
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn life_aura_and_defenses_only_materialize_on_incoming_attack() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();

        // Left deploys LifeAura (154) first, then acts with Cannon (1); Right attacks with Cannon (1).
        let left = [(0, 200), (1, 154), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [(0, 200), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog, [left, right], 0xe2ea, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone());

        let mut saw_badge_without_stage_aura = false;
        let mut saw_appear = false;
        let mut saw_absorb_hold = false;
        let mut saw_dismiss = false;

        for _ in 0..3500 {
            session.tick();
            let sc = session.scene(&mut assets);
            let f = &sc.fighters[0];
            if f.defense_chip == Some(154) && f.rom_defense.is_none() && f.defense_visual.is_none() {
                saw_badge_without_stage_aura = true;
            }
            if let Some(rd) = f.rom_defense {
                match rd.state {
                    RomDefenseState::Idle => saw_appear = true,
                    RomDefenseState::Hit => saw_absorb_hold = true,
                    RomDefenseState::Break => saw_dismiss = true,
                }
            }
            if saw_badge_without_stage_aura && saw_appear && saw_absorb_hold && saw_dismiss {
                break;
            }
            if session.finished().is_some() {
                break;
            }
        }

        assert!(
            saw_badge_without_stage_aura,
            "LifeAura (154) must stay hidden on stage when idle/deploying while corner GUARD badge is shown"
        );
        assert!(saw_appear, "expected LifeAura obj[5] stage 0 (appear) on incoming attack");
        assert!(saw_absorb_hold, "expected LifeAura obj[5] stage 1 (absorb hold) on contact");
        assert!(saw_dismiss, "expected LifeAura obj[5] stage 2 (dismiss) after absorbing");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn knightman_life_aura_follows_the_card_and_cannon_on_both_sides() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let deck = [(0, 220), (1, 154), (3, 3), (6, 3)]
            .into_iter()
            .fold(Deck::default(), |d, (slot, id)| d.replacing(&catalog, slot, id).unwrap());
        let battle = |seed| {
            GpSession::new(catalog.clone(), [deck, deck], seed, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone())
        };
        let mut session = battle(0xe2ea);
        let mut miss = battle(0x2b3c);
        let mut frame = Frame::new();
        let mut font = PixelFont::new();
        // A89J mirror match: both Guard Boxes already contain LifeAura3.
        for (step, target, x) in [(3, 0, 79), (4, 1, 161)] {
            session.seek_to_step(step - 1).unwrap();
            for _ in 0..120 {
                session.tick();
                if session.step_index() == step {
                    break;
                }
            }
            assert_eq!(session.step_index(), step);
            let mut spawn = None;
            let mut cannon_sfx = Vec::new();
            let mut contact = None;
            let mut dismiss = None;
            for _ in 0..220 {
                let sc = session.scene(&mut assets);
                let defender = &sc.fighters[target];
                if session.take_cues().contains(&AudioCue::Sfx(SFX_CANNON)) {
                    cannon_sfx.push(sc.tick);
                }
                assert_eq!(defender.defense_chip, Some(154));
                assert!(sc.fighters[1 - target].rom_defense.is_none());
                if let Some(rd) = defender.rom_defense {
                    if rd.state == RomDefenseState::Idle && rd.elapsed == 0 {
                        assert!(
                            sc.text_reveal.unwrap() >= "骑士人 发射了MEGA加农炮！".chars().count()
                        );
                        spawn = Some(sc.tick);
                        render_scene(&mut assets, &mut font, &sc, &mut frame);
                        // Bright core spans exactly 48 pixels on this scanline.
                        let row = &frame.rgba[58 * WIDTH * 4..59 * WIDTH * 4];
                        let core: Vec<_> = row.as_chunks::<4>().0.iter().enumerate()
                            .filter_map(|(i, px)| (*px == [247, 148, 255, 255]).then_some(i))
                            .collect();
                        let start = x - 24 + target;
                        assert_eq!(core, (start..start + 48).collect::<Vec<_>>());
                    }
                    if rd.state == RomDefenseState::Break {
                        dismiss = Some(sc.tick);
                        break;
                    }
                } else {
                    assert!(defender.defense_visual.is_none());
                    assert!(sc.rom_vfx.is_empty() && sc.vfx.is_empty());
                }
                if sc.rom_vfx.iter().any(|fx| matches!(fx, RomVfxEffect::Impact {
                    impact_id: 1, guarded: true, elapsed: 0, ..
                })) {
                    contact = Some(sc.tick);
                }
                session.tick();
            }
            let spawn = spawn.unwrap();
            assert_eq!(cannon_sfx, [spawn + 32]);
            assert_eq!(contact, Some(spawn + 34));
            assert_eq!(dismiss, Some(spawn + 48));
            session.seek_to_step(step).unwrap();
            let sc = session.scene(&mut assets);
            assert_eq!(sc.fighters[target].rom_defense.unwrap().state, RomDefenseState::Hit);
        }

        // A miss still leaves the chip in the box and must never spawn the sphere.
        miss.seek_to_step(3).unwrap();
        let mut saw_miss = false;
        for _ in 0..350 {
            miss.tick();
            if miss.step_index() == 4 {
                let sc = miss.scene(&mut assets);
                let defender = &sc.fighters[1];
                assert_eq!(defender.defense_chip, Some(154));
                assert!(defender.rom_defense.is_none() && defender.defense_visual.is_none());
                saw_miss |= sc.rom_vfx.iter().any(|fx| matches!(fx, RomVfxEffect::Impact {
                    impact_id: 1, missed: true, ..
                }));
            }
        }
        assert!(saw_miss);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn stage2_obj6_obj10_and_navi_rom_vfx_render_and_sfx() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();
        let mut frame = Frame::new();

        // 1) Action 0 (VarSwrd 38), Action 3 sub 19..24 (55, 43), Action 9 (66),
        //    Action 10 (Yo-Yo3 77), Action 11 (DashAtk 48), Action 12 (Vulcan 51), Action 13 (Meteors 91).
        let left = [
            (0, 200), // MegaMan -> Obj15[63] + impact 135
            (1, 77),  // Yo-Yo3 -> Act 10 -> obj6[5] (cat 2 sub 29) + impact 92
            (2, 48),  // DashAtk -> Act 11 -> obj6[9] (cat 2 sub 34) + impact 65
            (3, 91),  // Meteors -> Act 13 -> obj10[3] (cat 2 sub 42/43) + impact 74
            (4, 51),  // Vulcan -> Act 12 -> obj10[0] (cat 2 sub 36) + impact 67
            (5, 66),  // Wave -> Act 9 -> obj6[4] (cat 2 sub 31) + impact 64
            (6, 38),  // VarSwrd -> Act 0 -> impact 30
            (7, 55),  // Act 3 sub 19 -> obj6[7] (cat 2 sub 32) + impact 64
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let right = [
            (0, 209), // FireMan -> DirectImpact 91 (owns_launch)
            (1, 77),
            (2, 48),
            (3, 91),
            (4, 51),
            (5, 66),
            (6, 38),
            (7, 43), // Act 3 sub 22 -> obj6[8] (cat 2 sub 33) + impact 64
        ]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());

        let mut session =
            GpSession::new(catalog.clone(), [left, right], 0xe2ea, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone());

        let mut seen_impacts = std::collections::BTreeSet::new();
        let mut seen_subs = std::collections::BTreeSet::new();
        let mut max_megaman_obj15_elapsed = 0u32;

        for _ in 0..8000 {
            session.tick();
            let sc = session.scene(&mut assets);
            for fx in &sc.rom_vfx {
                match *fx {
                    RomVfxEffect::Impact { impact_id, .. } => {
                        seen_impacts.insert(impact_id);
                    }
                    RomVfxEffect::Sprite { cat: 2, sub, .. } => {
                        seen_subs.insert(sub);
                    }
                    RomVfxEffect::Obj15 {
                        obj15_id: 63,
                        elapsed,
                        ..
                    } => {
                        max_megaman_obj15_elapsed = max_megaman_obj15_elapsed.max(elapsed);
                    }
                    _ => {}
                }
            }
            if !sc.rom_vfx.is_empty() {
                render_scene(&mut assets, &mut font, &sc, &mut frame);
            }
            if session.finished().is_some() {
                break;
            }
        }

        // MegaMan charge obj15[63] (25t step 0 + 15t step 1 = 40t) must reach step 1 (elapsed >= 25).
        assert!(
            max_megaman_obj15_elapsed >= 25,
            "expected MegaMan obj15[63] to reach step 1 (elapsed >= 25), got {max_megaman_obj15_elapsed}"
        );
        assert!(seen_impacts.contains(&135), "expected MegaMan impact 135, got {seen_impacts:?}");
        assert!(
            seen_impacts.contains(&92) || seen_impacts.contains(&65) || seen_impacts.contains(&74),
            "expected Stage 2 chip impacts (92/65/74), got {seen_impacts:?}"
        );
        assert!(
            seen_subs.contains(&29) || seen_subs.contains(&34) || seen_subs.contains(&42),
            "expected Stage 2 cat 2 sprites (29/34/42), got {seen_subs:?}"
        );

        // 2) Verify all 5 NaviRomVfx variants + Astra review regression assertions:
        //    - ProtoMan (203 -> Obj6[1] impact 2)
        //    - BowlMan (230 -> Obj10[11] impact 128)
        //    - DrillMan (229 -> DrillMan sub 87 + 3x repeated impact 131)
        //    - AquaCustom (238 -> Obj4[4] impact 6)
        //    - FireMan (209 -> DirectImpact 91)
        //    - NormalNavi (239 -> Action 2 Obj4[0] muzzle sub 5 + impact 2 + SFX 164)
        //    - HeatGuts (235 -> obj6[24] impact 95 with arena-centered origin (0, 0))
        //    - WoodMan (211 -> impact 85 synchronized so contact waits until tick 35)
        //    - CutMan (214 -> impact 71 + independent launch SFX 165 preserved)
        for (navi_id, expected_imp, expected_sub) in [
            (203u8, 2u8, Some(12u8)),
            (230, 128, Some(85)),
            (229, 131, Some(87)),
            (238, 6, Some(5)),
            (209, 91, None),
            (239, 2, Some(5)),
            (235, 95, Some(58)),
            (211, 85, None),
            (214, 71, None),
        ] {
            let d_l = [(0, navi_id), (1, 1), (3, 1), (6, 1)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            let d_r = [(0, 202), (1, 1), (3, 1), (6, 1)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            let mut s = GpSession::new(catalog.clone(), [d_l, d_r], 0x1234, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone());
            let mut saw_imp = false;
            let mut saw_sub = expected_sub.is_none();
            let mut saw_heatguts_zero_origin = navi_id != 235;
            let mut saw_cutman_165 = navi_id != 214;
            let mut saw_normal_164 = navi_id != 239;
            let mut saw_woodman_sync_35 = navi_id != 211;
            let mut saw_drillman_multi_131 = navi_id != 229;
            for _ in 0..4500 {
                s.tick();
                for cue in s.take_cues() {
                    if navi_id == 214 && cue == AudioCue::Sfx(165) {
                        saw_cutman_165 = true;
                    }
                    if navi_id == 239 && cue == AudioCue::Sfx(164) {
                        saw_normal_164 = true;
                    }
                }
                let sc = s.scene(&mut assets);
                let mut drill_131_count = 0usize;
                for fx in &sc.rom_vfx {
                    match *fx {
                        RomVfxEffect::Impact {
                            impact_id,
                            base_x_fp,
                            base_y_fp,
                            elapsed,
                            ..
                        } if impact_id == expected_imp => {
                            saw_imp = true;
                            if navi_id == 235 && base_x_fp == 0 && base_y_fp == 0 {
                                saw_heatguts_zero_origin = true;
                            }
                            if navi_id == 211 && elapsed == 35 && !sc.fighters[1].popups.is_empty() {
                                saw_woodman_sync_35 = true;
                            }
                            if navi_id == 211 && elapsed < 35 {
                                assert!(
                                    sc.fighters[1].popups.is_empty(),
                                    "WoodMan damage popup must not appear before impact 85 hit at tick 35 (got elapsed={elapsed})"
                                );
                            }
                            if navi_id == 229 {
                                drill_131_count += 1;
                            }
                        }
                        RomVfxEffect::Sprite { cat: 2, sub, .. }
                            if Some(sub) == expected_sub =>
                        {
                            saw_sub = true;
                        }
                        _ => {}
                    }
                }
                if drill_131_count >= 2 {
                    saw_drillman_multi_131 = true;
                }
                if !sc.rom_vfx.is_empty() {
                    render_scene(&mut assets, &mut font, &sc, &mut frame);
                }
                if saw_imp
                    && saw_sub
                    && saw_heatguts_zero_origin
                    && saw_cutman_165
                    && saw_normal_164
                    && saw_woodman_sync_35
                    && saw_drillman_multi_131
                {
                    break;
                }
                if s.finished().is_some() {
                    break;
                }
            }
            assert!(saw_imp, "Navi {navi_id}: expected impact {expected_imp}");
            assert!(saw_sub, "Navi {navi_id}: expected cat 2 sub {expected_sub:?}");
            assert!(saw_heatguts_zero_origin, "HeatGuts impact 95 must use arena-centered origin (0, 0)");
            assert!(saw_cutman_165, "CutMan (214) must still emit independent launch SFX 165");
            assert!(saw_normal_164, "NormalNavi (239) must dispatch Action 2 with SFX 164");
            assert!(saw_woodman_sync_35, "WoodMan (211) damage must sync to impact 85 tick 35");
            assert!(saw_drillman_multi_131, "DrillMan (229) must emit repeated impact 131 per drill");
        }

        // 3) Vulcan1 (51, 2 hits) & Vulcan3 (53, 4 hits): per-hit repeated impact 67 + SFX 123 aligned to MULTI_HIT_STRIDE (7t),
        //    and Wind (132): 1-frame caster cat 2 sub 78 stays held visibly for >10 ticks.
        for (chip_id, expected_hits) in [(51u8, 2usize), (53u8, 4usize)] {
            let d_l = [(0, 200), (1, chip_id), (3, chip_id), (6, chip_id)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            let d_r = [(0, 231), (1, 1), (3, 1), (6, 1)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
            let mut s = GpSession::new(catalog.clone(), [d_l, d_r], 0x5678, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone());
            let mut vulcan_step: Option<u32> = None;
            let mut sfx123_ticks = Vec::new();
            let mut max_imp67 = 0usize;
            for tick in 0..4500u32 {
                s.tick();
                let cur_step = s.step_index();
                let sc = s.scene(&mut assets);
                let imp67 = sc
                    .rom_vfx
                    .iter()
                    .filter(|fx| matches!(fx, RomVfxEffect::Impact { impact_id: 67, .. }))
                    .count();
                if imp67 > 0 && vulcan_step.is_none() {
                    vulcan_step = Some(cur_step);
                }
                if vulcan_step == Some(cur_step) {
                    max_imp67 = max_imp67.max(imp67);
                    for cue in s.take_cues() {
                        if cue == AudioCue::Sfx(123) {
                            sfx123_ticks.push(tick);
                        }
                    }
                } else {
                    let _ = s.take_cues();
                }
                if vulcan_step.is_some_and(|st| cur_step > st) {
                    break;
                }
                if s.finished().is_some() {
                    break;
                }
            }
            assert_eq!(
                max_imp67, expected_hits,
                "Vulcan chip {chip_id} must emit {expected_hits} impact 67 instances, got {max_imp67}"
            );
            assert_eq!(
                sfx123_ticks.len(),
                expected_hits,
                "Vulcan chip {chip_id} must emit {expected_hits} SFX 123 hit cues, got {sfx123_ticks:?}"
            );
            for w in sfx123_ticks.windows(2) {
                assert_eq!(w[1] - w[0], 7, "Vulcan hit cues must align to 7-tick MULTI_HIT_STRIDE: {sfx123_ticks:?}");
            }
        }

        // Wind (132): single-frame caster cat 2 sub 78 stays visible with hold_last=true for >10 ticks.
        let w_l = [(0, 200), (1, 132), (3, 132), (6, 132)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let w_r = [(0, 231), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&catalog, s, id).unwrap());
        let mut ws = GpSession::new(catalog, [w_l, w_r], 0x9999, 0, 0, true, Lang::ZhHans)
            .unwrap()
            .with_rom_vfx(assets.rom_vfx.clone());
        let mut caster78_ticks = 0u32;
        for _ in 0..4500 {
            ws.tick();
            let sc = ws.scene(&mut assets);
            if sc.rom_vfx.iter().any(|fx| {
                matches!(
                    fx,
                    RomVfxEffect::Sprite {
                        cat: 2,
                        sub: 78,
                        hold_last: true,
                        ..
                    }
                )
            }) {
                caster78_ticks += 1;
                render_scene(&mut assets, &mut font, &sc, &mut frame);
            }
            if caster78_ticks >= 15 || ws.finished().is_some() {
                break;
            }
        }
        assert!(
            caster78_ticks >= 15,
            "Wind (132) single-frame caster cat 2 sub 78 must stay visible with hold_last=true, got {caster78_ticks} ticks"
        );

        // BassGS (206 -> obj6[31] Gospel head cat 2 sub 88 + impact 134):
        // Must play all 3 ROM stages: scr 0 pal 0 (7t appear) -> scr 1 pal 1 (50t fire-breath loop) -> scr 2 pal 0 (5t dismiss),
        // plus SFX 160 from `0x0801A632`, staying visible for >= 55 ticks instead of disappearing after 7 ticks.
        let bg_l = [(0, 206), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&Catalog::read(&rom).unwrap(), s, id).unwrap());
        let bg_r = [(0, 231), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&Catalog::read(&rom).unwrap(), s, id).unwrap());
        let mut bgs = GpSession::new(Catalog::read(&rom).unwrap(), [bg_l, bg_r], 0x4242, 0, 0, true, Lang::ZhHans)
            .unwrap()
            .with_rom_vfx(assets.rom_vfx.clone());
        let mut bass_stage0 = 0u32;
        let mut bass_stage1_pal1 = 0u32;
        let mut bass_stage2 = 0u32;
        let mut saw_bass_sfx160 = false;
        for _ in 0..4500 {
            bgs.tick();
            for cue in bgs.take_cues() {
                if cue == AudioCue::Sfx(160) {
                    saw_bass_sfx160 = true;
                }
            }
            let sc = bgs.scene(&mut assets);
            for fx in &sc.rom_vfx {
                if let RomVfxEffect::Sprite {
                    cat: 2,
                    sub: 88,
                    pal,
                    script,
                    ..
                } = *fx
                {
                    match (script, pal) {
                        (0, 0) => bass_stage0 += 1,
                        (1, 1) => bass_stage1_pal1 += 1,
                        (2, 0) => bass_stage2 += 1,
                        _ => {}
                    }
                    render_scene(&mut assets, &mut font, &sc, &mut frame);
                }
            }
            if bass_stage2 >= 4 || bgs.finished().is_some() {
                break;
            }
        }
        assert!(bass_stage0 >= 5, "BassGS Gospel head stage 0 (scr 0 pal 0) must appear, got {bass_stage0}t");
        assert!(
            bass_stage1_pal1 >= 45,
            "BassGS Gospel head stage 1 (scr 1 pal 1) must sustain across 50t impact 134, got {bass_stage1_pal1}t"
        );
        assert!(bass_stage2 >= 4, "BassGS Gospel head stage 2 (scr 2 pal 0) must play dismiss, got {bass_stage2}t");
        assert!(saw_bass_sfx160, "BassGS obj6[31] must emit ROM SFX 160");

        // Multi-stage Navi audit regressions:
        // - NumberMan (213 -> obj6[20] sub 55): scr 0 -> scr 7 bounce -> scr 1..=6 face -> scr 8 flash -> impact 89
        // - KnightMan (220 -> obj6[21] sub 61): scr 0 swing -> scr 1 retract
        // - SnakeMan (223 -> obj6[23] sub 62): scr 0 sprout -> scr 1 lunge
        // - ShadowMan (219 -> obj6[30] sub 82): scr 0 drop -> scr 1 stick -> scr 2 blink
        // - WoodShield (237 -> obj10[2] sub 40): scr 0 appear -> scr 1 loop -> scr 2 dismiss
        // - PlantMan (230 -> obj10[11] sub 85): scr 0 appear -> scr 1 cast -> scr 2 dismiss
        // - Ring (205 -> RingDual): both impact 62 and impact 63
        // - BeastMan (229 -> BeastClaw sub 87): distinct scripts 0, 1, 2
        let cat_m = Catalog::read(&rom).unwrap();
        for (navi_id, sub, required_scripts, required_impacts) in [
            (213u8, 55u8, &[0u8, 7, 8][..], &[89u8][..]),
            (220, 61, &[0, 1][..], &[93][..]),
            (223, 62, &[0, 1][..], &[93][..]),
            (219, 82, &[0, 1, 2][..], &[92][..]),
            (237, 40, &[0, 1, 2][..], &[72][..]),
            (230, 85, &[0, 1, 2][..], &[128][..]),
            (205, 28, &[0][..], &[62, 63][..]),
            (229, 87, &[0, 1, 2][..], &[131][..]),
        ] {
            let d_l = [(0, navi_id), (1, 1), (3, 1), (6, 1)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&cat_m, s, id).unwrap());
            let d_r = [(0, 231), (1, 1), (3, 1), (6, 1)]
                .into_iter()
                .fold(Deck::default(), |d, (s, id)| d.replacing(&cat_m, s, id).unwrap());
            let mut s = GpSession::new(cat_m.clone(), [d_l, d_r], 0x2468, 0, 0, true, Lang::ZhHans)
                .unwrap()
                .with_rom_vfx(assets.rom_vfx.clone());
            let mut seen_scr = std::collections::BTreeSet::new();
            let mut seen_imp = std::collections::BTreeSet::new();
            let mut saw_number_face = navi_id != 213;
            for _ in 0..4500 {
                s.tick();
                let sc = s.scene(&mut assets);
                for fx in &sc.rom_vfx {
                    match *fx {
                        RomVfxEffect::Sprite {
                            cat: 2,
                            sub: sp,
                            script,
                            ..
                        } if sp == sub => {
                            seen_scr.insert(script);
                            if navi_id == 213 && (1..=6).contains(&script) {
                                saw_number_face = true;
                            }
                        }
                        RomVfxEffect::Impact { impact_id, .. } => {
                            seen_imp.insert(impact_id);
                        }
                        _ => {}
                    }
                }
                if !sc.rom_vfx.is_empty() {
                    render_scene(&mut assets, &mut font, &sc, &mut frame);
                }
                let all_scr = required_scripts.iter().all(|x| seen_scr.contains(x));
                let all_imp = required_impacts.iter().all(|x| seen_imp.contains(x));
                if all_scr && all_imp && saw_number_face {
                    break;
                }
                if s.finished().is_some() {
                    break;
                }
            }
            for &req in required_scripts {
                assert!(
                    seen_scr.contains(&req),
                    "Navi {navi_id} (cat 2 sub {sub}) missing stage script {req}, saw {seen_scr:?}"
                );
            }
            for &req in required_impacts {
                assert!(
                    seen_imp.contains(&req),
                    "Navi {navi_id} missing impact {req}, saw {seen_imp:?}"
                );
            }
            assert!(saw_number_face, "NumberMan (213) die must display a rolled face script 1..=6");
        }

        // Astra review regressions:
        // 1) PlantMan (230) caster (scr 0) appears BEFORE projectile (scr 3) launches.
        let pm_l = [(0, 230), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&cat_m, s, id).unwrap());
        let pm_r = [(0, 231), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&cat_m, s, id).unwrap());
        let mut pms = GpSession::new(cat_m.clone(), [pm_l, pm_r], 0x2468, 0, 0, true, Lang::ZhHans)
            .unwrap()
            .with_rom_vfx(assets.rom_vfx.clone());
        let mut first_caster0: Option<u32> = None;
        let mut first_proj3: Option<u32> = None;
        for t in 0..4500u32 {
            pms.tick();
            let sc = pms.scene(&mut assets);
            for fx in &sc.rom_vfx {
                if let RomVfxEffect::Sprite {
                    cat: 2,
                    sub: 85,
                    script,
                    ..
                } = *fx
                {
                    if script == 0 && first_caster0.is_none() {
                        first_caster0 = Some(t);
                    }
                    if script == 3 && first_proj3.is_none() {
                        first_proj3 = Some(t);
                    }
                }
            }
            if first_caster0.is_some() && first_proj3.is_some() {
                break;
            }
        }
        assert!(
            first_caster0.unwrap() < first_proj3.unwrap(),
            "PlantMan caster scr 0 ({first_caster0:?}) must appear before projectile scr 3 ({first_proj3:?})"
        );

        // 2) NumberMan (213) works even WITHOUT calling `with_rom_vfx`, and emits SFX 132 during the die bounce (not after impact 89 starts).
        let nm_l = [(0, 213), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&cat_m, s, id).unwrap());
        let nm_r = [(0, 231), (1, 1), (3, 1), (6, 1)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| d.replacing(&cat_m, s, id).unwrap());
        let mut nms = GpSession::new(cat_m, [nm_l, nm_r], 0x2468, 0, 0, true, Lang::ZhHans).unwrap();
        let mut saw_nm_sfx132_before_imp89 = false;
        let mut saw_nm_imp89 = false;
        let mut nm_scripts = std::collections::BTreeSet::new();
        for _ in 0..4500 {
            nms.tick();
            let sc = nms.scene(&mut assets);
            for fx in &sc.rom_vfx {
                match *fx {
                    RomVfxEffect::Sprite {
                        cat: 2,
                        sub: 55,
                        script,
                        ..
                    } => {
                        nm_scripts.insert(script);
                    }
                    RomVfxEffect::Impact { impact_id: 89, .. } => {
                        saw_nm_imp89 = true;
                    }
                    _ => {}
                }
            }
            for cue in nms.take_cues() {
                if cue == AudioCue::Sfx(132) && !saw_nm_imp89 {
                    saw_nm_sfx132_before_imp89 = true;
                }
            }
            if saw_nm_imp89 {
                break;
            }
        }
        assert!(
            nm_scripts.contains(&0) && nm_scripts.contains(&7) && nm_scripts.contains(&8),
            "NumberMan without with_rom_vfx must still run all die stages (0/7/face/8), got {nm_scripts:?}"
        );
        assert!(
            saw_nm_sfx132_before_imp89,
            "NumberMan die-drop SFX 132 must fire during the bounce before impact 89 begins"
        );
    }
}
