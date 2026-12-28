//! Exercise OSS builds, turn flow and the crossover attacks from both sides of the field.
use saito_battle::battle::{Battle, TickEvents};
use saito_battle::content::{ChipCode, Content, ScreenKey};
use saito_battle::custom::FolderChip;
use saito_battle::custom::screen::{SlotKind, SlotState};
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_match::build::{Builds, Checked};
use saito_match::ruleset::Rulesets;
use saito_match::{Match, Side, ids};
use std::sync::{Arc, OnceLock};

#[allow(dead_code)]
#[path = "support/chip_battle.rs"]
mod chip_battle;

fn oss() -> Arc<Content> {
    static RANGE: OnceLock<Arc<Content>> = OnceLock::new();
    RANGE
        .get_or_init(|| {
            let c = chip_battle::load_content("oss");
            chip_battle::shooting_range(&c, ids::stage(&c, "oss", "comp").unwrap())
        })
        .clone()
}

fn deck(c: &Content) -> Side {
    Builds::of(c, "oss").unwrap().new_build(c, "").unwrap()
}

fn setup(c: &Arc<Content>, sides: [Side; 2]) -> Battle {
    let mut m = Match {
        sides,
        ..Match::empty(c, "oss").unwrap()
    };
    m.rounds[0].stage = Some(ids::stage(c, "oss", "comp").unwrap());
    let mut b = Battle::new(m.round(c, 9), c.clone());
    open_next_custom_turn(&mut b);
    b
}

fn confirm_picks(b: &mut Battle, side: usize, choices: &[ScreenChoice]) {
    let ok = PlayerTick {
        choice: Some(ScreenChoice::Ok),
        ..Default::default()
    };
    let idle = PlayerTick::default();
    let start_time = b.round.battle_time;
    let mut idx = 0usize;
    for _ in 0..500 {
        let mut ticks = [idle.clone(), idle.clone()];
        for (i, tick) in ticks.iter_mut().enumerate() {
            let Some(scr) = b.custom.sides[i].screen.as_ref().filter(|s| s.phase.chooses()) else {
                continue;
            };
            *tick = if i == side && scr.phase.is_picking() && idx < choices.len() {
                let c = choices[idx];
                idx += 1;
                PlayerTick {
                    choice: Some(c),
                    ..Default::default()
                }
            } else {
                ok.clone()
            };
        }
        b.tick(
            &ticks,
            TickEvents {
                link_closed: true,
                ..Default::default()
            },
        );
        if !b.paused && b.round.battle_time > start_time + 15 {
            b.tick(
                &[idle.clone(), idle],
                TickEvents {
                    link_closed: true,
                    ..Default::default()
                },
            );
            return;
        }
    }
    panic!("battle failed to enter active fight phase");
}

fn open_next_custom_turn(b: &mut Battle) {
    for t in 0..1_200 {
        if b.paused
            && b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking())
            && b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses())
        {
            return;
        }
        let held = if t % 2 == 0 { keys::L } else { 0 };
        let open = PlayerTick { held, ..Default::default() };
        b.tick(
            &[open.clone(), open],
            TickEvents {
                link_closed: true,
                ..Default::default()
            },
        );
    }
    panic!("failed to open next custom turn");
}

fn fight_tick_on_side(b: &mut Battle, side: usize, held: u16) {
    let mut inputs = [PlayerTick::default(), PlayerTick::default()];
    inputs[side].held = held;
    b.tick(
        &inputs,
        TickEvents {
            link_closed: true,
            ..Default::default()
        },
    );
    assert!(!b.is_stopped(), "battle stopped: {:?}", b.round_end());
}

#[test]
fn chinese_names_cover_the_crossover_chips() {
    let dir = std::path::Path::new(chip_battle::CONTENT_DIR);
    let zh = saito_content::locale::load_for(dir, &["oss".into()], "zh-Hans").unwrap().unwrap();
    let rogue = &zh.chips["rogue"];
    assert_eq!(rogue.name.as_deref(), Some("孤胆"));
    assert_eq!(rogue.long_name.as_deref(), Some("孤胆"));
    assert!(zh.chips["dblhero2"].description.as_deref().unwrap().contains("孤胆"));
}

#[test]
fn starter_is_legal_and_enforces_ds_codes_and_copy_limits() {
    let content = oss();
    let rules = Rulesets::of(&content, "oss").unwrap();
    let preset = rules.preset("unrestricted").unwrap();
    let mut player = deck(&content);
    let valid = |s: &Side| Checked::under(&content, "oss", s, &rules, preset).ready();
    assert!(valid(&player));
    let original = player.folder(&content);
    let card = |key: &str, code| Some(FolderChip::new(ids::chip(&content, "oss", key).unwrap(), code));
    for (key, code, ok) in [
        ("cannon", ChipCode(0), false), // sixth copy
        ("roll", ChipCode(b'R' - b'A'), false),
        ("cannon", ChipCode::ASTERISK, false),
        ("barrier", ChipCode::ASTERISK, true),
        ("rogue", ChipCode(1), true),
    ] {
        let mut folder = original.clone();
        folder.chips[6] = card(key, code);
        player.set_folder(&content, &folder).unwrap();
        assert_eq!(valid(&player), ok, "{key} {code:?}");
    }
}

#[test]
fn oss_custom_describes_with_r_or_y_without_changing_the_recorded_buttons() {
    use saito_battle::custom::layer::{Layer, Sub};
    let c = oss();
    let b = setup(&c, [deck(&c), deck(&c)]);
    for key in [keys::R, keys::Y, keys::Y | keys::A] {
        let mut layer = Layer::new(0, &b);
        let input = layer.input(PlayerTick::buttons(key), &b);
        assert_eq!(input.held, key);
        assert_eq!(input.choice, None);
        assert!(matches!(layer.sub, Sub::Description { chip: Some(_), .. }));
        for _ in 0..12 {
            layer.input(PlayerTick::buttons(key), &b);
        }
        layer.input(PlayerTick::buttons(key | keys::START | keys::SELECT | keys::L | keys::X), &b);
        for _ in 0..8 {
            layer.input(PlayerTick::buttons(key), &b);
        }
        assert!(matches!(layer.sub, Sub::Description { .. }));
        let other = if key == keys::R { keys::Y } else { keys::R };
        layer.input(PlayerTick::buttons(key | other), &b);
        for _ in 0..8 {
            layer.input(PlayerTick::default(), &b);
        }
        assert_eq!(layer.sub, Sub::None);
    }
}

#[test]
fn add_is_disabled_until_the_last_pick_is_returned() {
    let content = oss();
    let mut b = setup(&content, [deck(&content), deck(&content)]);
    for (choice, picks, state) in [
        (ScreenChoice::Pick(0), 1, SlotState::Unavailable),
        (ScreenChoice::Press(11), 1, SlotState::Unavailable),
        (ScreenChoice::TakeBack, 0, SlotState::Selectable),
    ] {
        b.tick(
            &[PlayerTick { choice: Some(choice), ..Default::default() }, PlayerTick::default()],
            TickEvents { link_closed: true, ..Default::default() },
        );
        let screen = b.custom.sides[0].screen.as_ref().unwrap();
        assert!(screen.phase.is_picking());
        assert_eq!(screen.selection().len(), picks);
        assert_eq!(screen.slots[11].state, state);
        assert_eq!(screen.target_from(10, ScreenKey::Down, &content.rules().custom_screen), (picks == 0).then_some(11));
    }
}

#[test]
fn only_two_rows_and_add_is_temporary() {
    let content = oss();
    let mut b = setup(&content, [deck(&content), deck(&content)]);
    let screen = b.custom.sides[0].screen.as_ref().unwrap();
    assert_eq!(screen.hand_size, 5);
    assert_eq!(screen.slots[11].state, SlotState::Selectable);
    confirm_picks(&mut b, 0, &[ScreenChoice::Press(11)]);
    open_next_custom_turn(&mut b);
    let screen = b.custom.sides[0].screen.as_ref().unwrap();
    assert_eq!(screen.hand_size, 10);
    assert_eq!(screen.slots[11].state, SlotState::Unavailable);
    assert_eq!(screen.target_from(10, ScreenKey::Down, &content.rules().custom_screen), Some(11));
    assert!(matches!(screen.slots[9].kind, SlotKind::Chip { .. }));
    confirm_picks(&mut b, 0, &[ScreenChoice::Pick(9)]);
    assert!(b.hands[0].ids[0].is_some());
    open_next_custom_turn(&mut b);
    assert_eq!(b.custom.sides[0].screen.as_ref().unwrap().hand_size, 5);
}

#[test]
fn crossover_actions_hit_once_with_their_full_power_from_both_sides() {
    let c = oss();
    let mut actual = Vec::new();
    for (key, expected) in [
        ("clockman", 120),
        ("clockman2", 140),
        ("clockman3", 160),
        ("ssrockman", 200),
        ("rogue", 180),
        ("dblrock", 500),
        ("dblhero2", 450),
    ] {
        for side in 0..=1 {
            let mut b = chip_battle::ready_battle(&c, "oss");
            chip_battle::inject_chip(&mut b, &c, side, ids::chip(&c, "oss", key).unwrap());
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            for tick in 0..600 {
                fight_tick_on_side(&mut b, side, if tick == 0 { keys::A } else { 0 });
            }
            let damage = hp - b.objects.get(target).hp;
            if damage != expected || b.is_dimmed() {
                actual.push((key, side, damage, expected, b.is_dimmed()));
            }
        }
    }
    assert!(actual.is_empty(), "chip, side, damage, expected, dimmed: {actual:?}");
}

fn visible_sprites(b: &Battle, name: &str) -> Vec<saito_battle::object::ObjectRef> {
    b.objects
        .in_order()
        .filter(|&r| {
            let id = b.objects.sprite(r).id;
            b.visible_to(r, 0) && id.is_some_and(|i| b.content.assets.sprites[i.0 as usize] == name)
        })
        .collect()
}

fn played(b: &Battle, sound: &str) -> bool {
    use saito_battle::sound::SoundCue;
    b.sound_cues()
        .iter()
        .any(|cue| matches!(cue, SoundCue::Effect(id) if b.content.assets.sounds[id.0 as usize] == sound))
}

fn star_battle(side: usize, charge: i64) -> Battle {
    let c = oss();
    star_on(&c, side, charge)
}

fn star_on(c: &Arc<Content>, side: usize, charge: i64) -> Battle {
    use saito_battle::rules::Fact;
    use saito_content_api::Value;
    let mut decks = [deck(c), deck(c)];
    let builds = Builds::of(c, "oss").unwrap();
    builds.take_preset(c, &mut decks[side], "character", "star").unwrap();
    decks[side].set_fact(c, "buster_charge", &[Fact::Value(Value::Int(charge))]).unwrap();
    let mut b = setup(c, decks);
    confirm_picks(&mut b, side, &[]);
    let p = b.player(side as u8).unwrap();
    assert!(visible_sprites(&b, "ssrockman").contains(&p));
    assert!(visible_sprites(&b, "megaman").contains(&b.player(1 - side as u8).unwrap()));
    b
}

#[test]
fn ss_charge_starts_on_release_and_fires_one_linear_shot_even_at_level_one() {
    for side in 0..=1 {
        for (level, ticks) in [(1, 111), (2, 91), (3, 71), (4, 51), (5, 31)] {
            let mut b = star_battle(side, level);
            let me = b.player(side as u8).unwrap();
            let actor = b.objects.get(me).actor.unwrap();
            let them = b.player(1 - side as u8).unwrap();
            let before = b.objects.get(them).hp;
            assert!(b.actors.get(actor).ticked);
            assert!(b.actors.get(actor).charge_shot.is_some());
            let start = b.actors.get(actor).charge_counter;
            assert!(start > 0 && start < ticks, "{level} start {start}");
            for t in start + 1..=ticks {
                fight_tick_on_side(&mut b, side, 0);
                let ai = b.actors.get(actor);
                assert_eq!(ai.charge_counter, t);
                assert_eq!(
                    ai.charge_level,
                    if t == ticks {
                        3
                    } else if t > 10 {
                        1
                    } else {
                        0
                    }
                );
                assert_eq!(played(&b, "ss-ready"), t == ticks);
                assert!(!played(&b, "buster-charge"));
            }
            let mut shots = 0;
            for n in 0..22 {
                fight_tick_on_side(&mut b, side, if n == 0 { keys::B } else { 0 });
                shots += played(&b, "ss-charge-shot") as u8;
            }
            assert_eq!(shots, 1);
            assert_eq!(before - b.objects.get(them).hp, 30);
            for x in 1..=6 {
                for y in 1..=3 {
                    assert_eq!(b.field.panel(x, y).unwrap().kind, b.game_rules().panels.roles.normal);
                }
            }
        }
    }
}

#[test]
fn ss_held_b_repeats_and_never_charges_during_the_volley() {
    let mut b = star_battle(0, 1);
    let user = b.player(0).unwrap();
    let ai = b.objects.get(user).actor.unwrap();
    let mut shots = Vec::new();
    for t in 0..90 {
        fight_tick_on_side(&mut b, 0, keys::B);
        if played(&b, "ss-buster") {
            shots.push(t)
        }
        assert_eq!(b.actors.get(ai).charge_counter, 0);
        assert!(!played(&b, "ss-ready"));
    }
    assert!(shots.len() >= 5, "{shots:?}");
    assert!(shots.windows(2).all(|pair| pair[1] - pair[0] >= 12), "{shots:?}");
}

#[test]
fn shield_is_held_for_sixty_ticks_blocks_hits_then_has_its_own_cooldown() {
    use saito_battle::collision::f1;
    for side in 0..=1 {
        let c = oss();
        let mut b = star_battle(side, 5);
        let me = b.player(side as u8).unwrap();
        let actor = b.objects.get(me).actor.unwrap();
        let coll = b.objects.get(me).collision.unwrap();
        let hp = b.objects.get(me).hp;
        let mut up = Vec::new();
        let mut block = Vec::new();
        let mut guarded = Vec::new();
        let mut cooldown = Vec::new();
        for t in 0..175 {
            let (who, key) = match t {
                0 | 48 | 120 | 160 | 168 => (side, keys::Y),
                20 => {
                    chip_battle::inject_chip(&mut b, &c, 1 - side, ids::chip(&c, "oss", "cannon").unwrap());
                    (1 - side, keys::A)
                }
                _ => (side, 0),
            };
            fight_tick_on_side(&mut b, who, key);
            if played(&b, "ss-shield") {
                up.push(t)
            }
            if played(&b, "ss-guard") {
                block.push(t)
            }
            if b.collision.get(coll).f1 & f1::GUARD != 0 {
                guarded.push(t);
            }
            if b.actors.get(actor).back_special_cooldown > 0 {
                cooldown.push(t);
            }
        }
        assert_eq!(up.len(), 2, "{up:?}");
        let first = up[0];
        assert_eq!(guarded, (first + 8..first + 68).collect::<Vec<_>>());
        assert_eq!(cooldown, (first + 83..first + 163).collect::<Vec<_>>());
        assert_eq!(hp, b.objects.get(me).hp);
        assert_eq!(block.len(), 1);
    }
}

fn give(b: &mut Battle, side: usize, key: &str) {
    let c = b.content.clone();
    chip_battle::inject_chip(b, &c, side, ids::chip(&c, "oss", key).unwrap());
}

fn reticle(b: &Battle, side: usize) -> Option<saito_battle::object::ObjectRef> {
    b.objects.in_order().find(|&r| {
        b.visible_to(r, side as u8)
            && b.objects
                .sprite(r)
                .id
                .is_some_and(|id| b.content.assets.sprites[id.0 as usize] == "ss-reticle")
    })
}

fn private_cue(b: &Battle, side: usize, name: &str) -> bool {
    use saito_battle::sound::SoundCue;
    let heard = |who| b.sound_cues_for(who).iter().any(|cue| {
        matches!(cue, SoundCue::Effect(id) if b.content.assets.sounds[id.0 as usize] == name)
    });
    assert!(!heard(side as u8 ^ 1), "{name} leaked to the opponent");
    heard(side as u8)
}

fn aim(b: &mut Battle, side: usize) {
    let me = b.player(side as u8).unwrap();
    let ai = b.objects.get(me).actor.unwrap();
    fight_tick_on_side(b, side, keys::X);
    let mut locked = private_cue(b, side, "ss-lock");
    for _ in 0..4 {
        fight_tick_on_side(b, side, keys::X);
        locked |= private_cue(b, side, "ss-lock");
        assert_eq!(b.actors.get(ai).charge_counter, 0);
    }
    assert!(locked, "failed to acquire the opponent");
    assert!(reticle(b, side).is_some());
    assert!(reticle(b, 1 - side).is_none());
    fight_tick_on_side(b, side, 0);
}

#[test]
fn ss_lock_on_reticle_flips_with_user_alliance_for_spectator_and_player_views() {
    for side in 0..=1 {
        let mut b = star_battle(side, 5);
        // Move the opponent onto a different row so the reticle stays in anim 0 (scanning arrows).
        let enemy = b.player(1 - side as u8).unwrap();
        let row = b.objects.get(enemy).panel.y;
        let other_row = if row == 2 { 1 } else { 2 };
        b.objects.get_mut(enemy).panel.y = other_row;
        give(&mut b, side, "sword");
        fight_tick_on_side(&mut b, side, keys::X);
        fight_tick_on_side(&mut b, side, 0);
        let r = reticle(&b, side).expect("lock-on reticle spawned");
        assert_eq!(b.objects.sprite(r).anim, 0, "scanning arrows anim");
        // Side 0 faces right (hflip = false); side 1 faces left in world/spectator view (hflip = true)
        // and faces right in side 1's mirrored view (hflip ^ mirror = true ^ true = false).
        let expected_hflip = side == 1;
        assert_eq!(b.look_for(r, 0).hflip, expected_hflip, "spectator/P1 view for side {side}");
        assert_eq!(b.look_for(r, 1).hflip, expected_hflip, "P2 world look before view.mirror for side {side}");
    }
}

#[test]
fn x_locks_only_eligible_chips_and_the_second_press_resumes_charging() {
    for side in 0..=1 {
        let mut b = star_battle(side, 5);
        give(&mut b, side, "recov10");
        fight_tick_on_side(&mut b, side, keys::X);
        fight_tick_on_side(&mut b, side, 0);
        assert!(reticle(&b, side).is_none());
        give(&mut b, side, "sword");
        aim(&mut b, side);
        fight_tick_on_side(&mut b, side, keys::X);
        fight_tick_on_side(&mut b, side, 0);
        assert!(reticle(&b, side).is_none());
        let ai = b.objects.get(b.player(side as u8).unwrap()).actor.unwrap();
        assert!(b.actors.get(ai).charge_counter > 0);
    }
}

#[test]
fn locked_chips_use_their_own_distance_and_return_to_an_unreserved_panel() {
    for side in 0..=1 {
        for (key, distance, damage) in [("cannon", 3, 40), ("sword", 1, 80), ("typhoon", 2, 0), ("minibomb", 3, 50)] {
            let mut b = star_battle(side, 5);
            let me = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            let home = b.objects.get(me).panel;
            let tx = b.objects.get(target).panel.x;
            give(&mut b, side, key);
            aim(&mut b, side);
            let mut closest = tx.abs_diff(home.x);
            for t in 0..170 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                let x = b.objects.get(me).panel.x;
                closest = closest.min(tx.abs_diff(x));
                if x != home.x {
                    assert_eq!(b.field.panel(home.x, home.y).unwrap().reserver, Some(me));
                }
            }
            assert_eq!(closest, distance, "{side} {key}");
            assert_eq!(home, b.objects.get(me).panel, "{side} {key}");
            assert_eq!(b.objects.get(me).future_panel, home);
            for x in 1..=6 {
                assert_eq!(b.field.panel(x, home.y).unwrap().reserver, None);
            }
            assert!(reticle(&b, side).is_none());
            if damage > 0 {
                assert_eq!(hp - b.objects.get(target).hp, damage, "{side} {key}");
            }
        }
    }
}

#[test]
fn warp_avoids_holes_and_an_off_row_target_only_shows_the_search_ring() {
    for side in 0..=1 {
        let mut b = star_battle(side, 5);
        let me = b.player(side as u8).unwrap();
        let home = b.objects.get(me).panel;
        let target = b.player(1 - side as u8).unwrap();
        let tx = b.objects.get(target).panel.x;
        let front = if side == 0 { tx - 1 } else { tx + 1 };
        assert!(b.break_empty_panel(front, home.y));
        give(&mut b, side, "longswrd");
        aim(&mut b, side);
        let mut moved = false;
        for t in 0..90 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            let p = b.objects.get(me).panel;
            assert_ne!(p.x, front);
            if p != home {
                assert_eq!(tx.abs_diff(p.x), 2);
                moved = true;
            }
        }
        assert!(moved);
        assert_eq!(b.objects.get(me).panel, home);
        fight_tick_on_side(&mut b, 1 - side, keys::UP);
        for _ in 0..15 {
            fight_tick_on_side(&mut b, 1 - side, 0);
        }
        assert_ne!(b.objects.get(target).panel.y, home.y);
        give(&mut b, side, "sword");
        let mut searches = Vec::new();
        for t in 0..44 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::X } else { 0 });
            if private_cue(&b, side, "ss-search") {
                searches.push(t)
            }
        }
        assert_eq!(searches.len(), 3, "{searches:?}");
        assert_eq!(searches[2] - searches[0], 38);
        for t in 0..65 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            assert_eq!(b.objects.get(me).panel, home);
        }
    }
}

#[test]
fn all_lock_categories_match_the_ds_table_from_both_ends() {
    let file = std::path::Path::new(chip_battle::CONTENT_DIR).join("oss/compat/chips.toml");
    let table: toml::Table = toml::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let mut c = oss();
    let stage = ids::stage(&c, "oss", "comp").unwrap();
    for actor in &mut Arc::make_mut(&mut c).defs.stages[stage.0 as usize].record.actors {
        actor.x = 1 + actor.side * 5;
    }
    for side in 0..=1 {
        let mut b = star_on(&c, side, 5);
        let base = b.save_state();
        let me = b.player(side as u8).unwrap();
        let home = b.objects.get(me).panel;
        let tx = b.objects.get(b.player(1 - side as u8).unwrap()).panel.x;
        assert_eq!(home.x.abs_diff(tx), 5);
        let mut counts = [0; 5];
        for (key, card) in &table {
            let cat = card["lock_on"].as_integer().unwrap() as usize;
            if cat == 0 || card["library"].as_integer().unwrap() == 0 {
                continue;
            }
            counts[cat] += 1;
            b.load_state(&base);
            give(&mut b, side, key);
            aim(&mut b, side);
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..7 {
                fight_tick_on_side(&mut b, side, 0);
            }
            let expected = if cat == 1 { 5 } else { cat as u8 - 1 };
            assert_eq!(b.objects.get(me).panel.x.abs_diff(tx), expected, "{key} side {side}");
            let during = b.save_state();
            for _ in 0..160 {
                fight_tick_on_side(&mut b, side, 0);
            }
            let digest = b.digest();
            assert_eq!(b.objects.get(me).panel, home, "{key} side {side}");
            assert!(b.field.panel(home.x, 2).unwrap().reserver.is_none(), "{key} side {side}");
            b.load_state(&during);
            for _ in 0..10 {
                fight_tick_on_side(&mut b, 1 - side, keys::UP | keys::B);
            }
            b.load_state(&during);
            for _ in 0..160 {
                fight_tick_on_side(&mut b, side, 0);
            }
            assert_eq!(b.digest(), digest, "{key} side {side}");
        }
        assert_eq!(counts, [0, 12, 19, 3, 8]);
    }
}

#[test]
fn landing_hits_use_final_damage_and_only_heavy_hits_cancel_the_warp_attack() {
    use saito_battle::collision::timer;
    for side in 0..2 {
        for (damage, modifier) in [(1, 0), (59, 2), (60, 0), (80, 2)] {
            let mut b = star_battle(side, 5);
            let me = b.player(side as u8).unwrap();
            let other = b.player(1 - side as u8).unwrap();
            let home = b.objects.get(me).panel;
            let hp = b.objects.get(me).hp;
            let before = b.objects.get(other).hp;
            let id = b.objects.get(me).collision.unwrap();
            give(&mut b, side, "sword");
            aim(&mut b, side);
            for t in 0..8 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            }
            let dest = b.objects.get(me).panel;
            assert_ne!(dest, home);
            let c = b.collision.get_mut(id);
            c.acc.element_damage[0] = damage;
            c.hit_mod_final = modifier;
            fight_tick_on_side(&mut b, side, 0);
            assert_eq!(hp - b.objects.get(me).hp, damage);
            assert_eq!(b.collision.get(id).status_timers[timer::FLASH], if damage < 60 { 77 } else { 0 });
            for i in 1..=120 {
                if damage >= 60 && i == 10 {
                    // A follow-up hit flashes but does not restart the stun.
                    b.collision.get_mut(id).acc.element_damage[1] = 10;
                }
                fight_tick_on_side(&mut b, side, 0);
                if damage >= 60 && i < 120 {
                    assert_eq!(b.objects.get(me).panel, dest, "side {side}, {damage}, tick {i}");
                    assert_eq!(b.objects.get(me).anim, 20);
                    assert_eq!(b.field.panel(home.x, home.y).unwrap().reserver, Some(me));
                    if i == 10 {
                        assert_eq!(b.collision.get(id).status_timers[timer::FLASH], 77);
                    }
                }
            }
            assert_eq!(b.objects.get(me).panel, home);
            assert_eq!(before - b.objects.get(other).hp, if damage < 60 { 80 } else { 0 });
            for x in 1..=6 {
                assert!(b.field.panel(x, home.y).unwrap().reserver.is_none());
            }
        }
    }
}

#[test]
fn iron_body_prevents_an_armed_warp() {
    use saito_battle::collision::f1;
    let mut b = star_battle(0, 5);
    let me = b.player(0).unwrap();
    let home = b.objects.get(me).panel;
    let c = b.objects.get(me).collision.unwrap();
    b.collision.get_mut(c).f1 |= f1::IRON_BODY;
    give(&mut b, 0, "sword");
    aim(&mut b, 0);
    for i in 0..80 {
        fight_tick_on_side(&mut b, 0, if i == 0 { keys::A } else { 0 });
        assert_eq!(b.objects.get(me).panel, home);
    }
}

#[test]
fn simultaneous_lock_and_interrupted_warp_leave_no_reserved_panels() {
    let c = oss();
    let builds = Builds::of(&c, "oss").unwrap();
    let mut star = deck(&c);
    builds.take_preset(&c, &mut star, "character", "star").unwrap();
    for delay in [0, 2, 6, 10, 15] {
        let mut b = setup(&c, [star.clone(), star.clone()]);
        confirm_picks(&mut b, 0, &[]);
        let players = [b.player(0).unwrap(), b.player(1).unwrap()];
        let homes = players.map(|r| b.objects.get(r).panel);
        for side in 0..2 {
            give(&mut b, side, "sword");
        }
        for t in 0..195 {
            let inputs = [0, 1].map(|side| {
                PlayerTick::buttons(if t == 0 {
                    keys::X
                } else if t == 3 + side * delay {
                    keys::A
                } else {
                    0
                })
            });
            b.tick(
                &inputs,
                TickEvents {
                    link_closed: true,
                    ..Default::default()
                },
            );
        }
        assert_eq!(players.map(|r| b.objects.get(r).panel), homes, "{delay}");
        for x in 1..=6 {
            assert!(b.field.panel(x, 2).unwrap().reserver.is_none(), "{delay} {x}");
        }
    }
}

fn oss_arena_content() -> Arc<Content> {
    static FULL: OnceLock<Arc<Content>> = OnceLock::new();
    FULL.get_or_init(|| chip_battle::load_content("oss")).clone()
}

fn oss_retail_fight(stage: &str) -> Battle {
    let c = oss_arena_content();
    let mut m = Match {
        sides: [deck(&c), deck(&c)],
        ..Match::empty(&c, "oss").unwrap()
    };
    m.rounds[0].stage = Some(ids::stage(&c, "oss", stage).unwrap());
    let mut b = Battle::new(m.round(&c, 9), c.clone());
    open_next_custom_turn(&mut b);
    confirm_picks(&mut b, 0, &[]);
    b
}

fn oss_rocks(b: &Battle) -> Vec<(u8, u8, u16)> {
    visible_sprites(b, "rock")
        .into_iter()
        .filter(|&r| b.objects.get(r).collision.is_some())
        .map(|r| {
            let o = b.objects.get(r);
            (o.panel.x, o.panel.y, o.hp)
        })
        .collect()
}

fn cast_oss_chip(b: &mut Battle, side: usize, key: &str, frames: usize) {
    give(b, side, key);
    for t in 0..frames {
        fight_tick_on_side(b, side, if t == 0 { keys::A } else { 0 });
    }
    assert!(!b.is_dimmed(), "{key} stuck in dim");
}

#[test]
fn oss_interrupt_skips_only_the_next_unspent_chip() {
    let c = oss();
    for side in 0..2 {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, 0, &[]);
        let other = 1 - side;
        let victim = b.player(other as u8).unwrap();
        let user = b.player(side as u8).unwrap();
        let cannon = ids::chip(&c, "oss", "cannon").unwrap();
        let hand = &mut b.hands[other];
        for (i, key) in ["recov10", "recov30", "cannon", "recov50"].iter().enumerate() {
            let chip = ids::chip(&c, "oss", key).unwrap();
            hand.ids[i] = Some(chip);
            hand.damage[i] = c.chip(chip).damage;
        }
        hand.cursor = 1;
        cast_oss_chip(&mut b, side, "interupt", 200);
        assert_eq!(b.hands[other].cursor, 2);
        assert_eq!(b.hands[other].next_chip(), Some(cannon));
        assert_eq!(b.objects.get(victim).chips_held, 2);
        fight_tick_on_side(&mut b, other, keys::A);
        for _ in 0..60 {
            fight_tick_on_side(&mut b, other, 0);
        }
        assert_eq!(b.objects.get(user).hp, 960);
        assert_eq!(b.hands[other].remaining(), 1);
        cast_oss_chip(&mut b, side, "interupt", 200);
        assert_eq!(b.hands[other].remaining(), 0);
        assert_eq!(b.objects.get(victim).chips_held, 0);
        cast_oss_chip(&mut b, side, "interupt", 200);
        assert_eq!(b.hands[other].remaining(), 0);
    }
}

#[test]
fn oss_steal_mends_holes_across_a_partly_captured_column() {
    let c = oss();
    for (side, x) in [(0, 4), (1, 3)] {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, side, &[]);
        let player = b.player(side as u8).unwrap();
        for _ in 0..20 {
            fight_tick_on_side(&mut b, side, keys::RIGHT);
        }
        assert_eq!(b.objects.get(player).panel.x, 7 - x);
        let normal = b.field.panel(x, 1).unwrap().kind;
        b.set_panel_alliance(x, 1, side as u8);
        cast_oss_chip(&mut b, side, "geddon2", 400);
        for y in 1..=3 {
            assert_ne!(b.field.panel(x, y).unwrap().kind, normal);
        }
        cast_oss_chip(&mut b, side, "steal", 200);
        for y in 1..=3 {
            let p = b.field.panel(x, y).unwrap();
            assert_eq!(p.alliance, side as u8);
            assert_eq!(p.kind, normal, "side {side}, panel ({x},{y})");
            assert_eq!(p.display_kind, normal);
        }
        // The holes outside the target column have not timed out.
        assert_ne!(b.field.panel(7 - x, 1).unwrap().kind, normal);
        for key in [keys::RIGHT, keys::UP] {
            for _ in 0..20 {
                fight_tick_on_side(&mut b, side, key);
            }
        }
        let pos = b.objects.get(player).panel;
        assert_eq!((pos.x, pos.y), (x, 1));
    }
}

#[test]
fn oss_steal_hits_the_defender_but_preserves_the_back_column() {
    let c = oss();
    for (attacker, back) in [(0, 6), (1, 1)] {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, 0, &[]);
        let defender = 1 - attacker;
        let target = b.player(defender as u8).unwrap();
        // Both players' inputs are relative to their facing.
        for _ in 0..20 {
            fight_tick_on_side(&mut b, defender, keys::LEFT);
        }
        assert_eq!(b.objects.get(target).panel.x, back);

        for _ in 0..2 {
            cast_oss_chip(&mut b, attacker, "steal", 200);
        }
        let hp = b.objects.get(target).hp;
        cast_oss_chip(&mut b, attacker, "steal", 200);
        assert_eq!(hp - b.objects.get(target).hp, 10);
        for x in 1..=6 {
            let owner = if x == back { defender } else { attacker };
            for y in 1..=3 {
                assert_eq!(b.field.panel(x, y).unwrap().alliance, owner as u8, "side {attacker}, panel ({x}, {y})");
            }
        }
    }
}

#[test]
fn oss_steal_expires_on_the_third_turn_change_for_either_side() {
    let c = oss();
    for (side, x) in [(0, 4), (1, 3)] {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, 0, &[]);
        cast_oss_chip(&mut b, side, "steal", 200);
        for _ in 0..3600 {
            fight_tick_on_side(&mut b, side, 0);
        }
        for turn in 1..=4 {
            assert_eq!(b.round.turn, turn);
            let owner = if turn < 4 { side } else { 1 - side };
            for y in 1..=3 {
                assert_eq!(b.field.panel(x, y).unwrap().alliance, owner as u8, "side {side}, turn {turn}");
            }
            if turn < 4 {
                open_next_custom_turn(&mut b);
                confirm_picks(&mut b, side, &[]);
            }
        }
    }
}

#[test]
fn oss_steal_keeps_a_step_destination_reserved_across_custom() {
    use saito_battle::field::pflags;

    let c = oss();
    let mut b = setup(&c, [deck(&c), deck(&c)]);
    confirm_picks(&mut b, 0, &[]);
    cast_oss_chip(&mut b, 0, "steal", 200);
    for _ in 0..2 {
        open_next_custom_turn(&mut b);
        confirm_picks(&mut b, 0, &[]);
    }
    let player = b.player(0).unwrap();
    for _ in 0..40 {
        fight_tick_on_side(&mut b, 0, keys::RIGHT);
        if b.field.panel(4, 2).unwrap().flags & pflags::RESERVED != 0 {
            break;
        }
    }
    assert_eq!(b.objects.get(player).panel.x, 3);
    assert_eq!(b.field.panel(4, 2).unwrap().reserver, Some(player));
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= saito_battle::battle::battle_flags::GAUGE_FULL;
    open_next_custom_turn(&mut b);
    confirm_picks(&mut b, 0, &[]);
    assert_eq!(b.objects.get(player).panel.x, 4);
    assert_eq!(b.field.panel(4, 2).unwrap().alliance, 0);
}

#[test]
fn oss_steal_refreshes_both_columns_and_retries_blocked_returns() {
    let c = oss();
    let mut b = setup(&c, [deck(&c), deck(&c)]);
    confirm_picks(&mut b, 0, &[]);
    let next_turn = |b: &mut Battle| {
        open_next_custom_turn(b);
        confirm_picks(b, 0, &[]);
    };
    let step = |b: &mut Battle, side, key| {
        fight_tick_on_side(b, side, key);
        for _ in 0..16 {
            fight_tick_on_side(b, side, 0);
        }
    };
    step(&mut b, 1, keys::LEFT);
    cast_oss_chip(&mut b, 0, "steal", 200);
    next_turn(&mut b);
    next_turn(&mut b);
    cast_oss_chip(&mut b, 0, "steal", 200);
    next_turn(&mut b);
    next_turn(&mut b);
    for x in 4..=5 {
        assert_eq!(b.field.panel(x, 2).unwrap().alliance, 0);
    }
    for _ in 0..3 {
        step(&mut b, 0, keys::RIGHT);
    }
    assert_eq!(b.objects.get(b.player(0).unwrap()).panel.x, 5);
    next_turn(&mut b);
    for x in 4..=5 {
        for y in 1..=3 {
            assert_eq!(b.field.panel(x, y).unwrap().alliance, 0, "blocked column also protects the path home");
        }
    }
    step(&mut b, 0, keys::LEFT);
    assert_eq!(b.field.panel(5, 2).unwrap().alliance, 0);
    next_turn(&mut b);
    for y in 1..=3 {
        assert_eq!(b.field.panel(5, y).unwrap().alliance, 1);
        assert_eq!(b.field.panel(4, y).unwrap().alliance, 0);
    }
    step(&mut b, 0, keys::LEFT);
    next_turn(&mut b);
    for y in 1..=3 {
        assert_eq!(b.field.panel(4, y).unwrap().alliance, 1);
    }
}

#[test]
fn oss_dimming_attacks_damage_obstacles_except_sharkman_magicman_and_bloodsuk() {
    // Waterworks-comp: P0 at (2,2), P1 at (5,2), 500 HP steel cubes at (3,2) and (4,2).
    for (chip, expected_rocks, expected_p1_hp) in [
        ("fireman", vec![(3, 2, 390), (4, 2, 390)], 890),
        ("woodman", vec![(3, 2, 500), (4, 2, 430)], 930),
        ("iceman", vec![(3, 2, 420), (4, 2, 420)], 920),
        ("gutsman", vec![(3, 2, 500), (4, 2, 460)], 960),
        ("pharoman", vec![(3, 2, 380), (4, 2, 380)], 880),
        ("bombman", vec![(3, 2, 500), (4, 2, 380)], 880),
        ("bass", vec![(3, 2, 300), (4, 2, 300)], 800),
        ("bgstrait", vec![(3, 2, 150), (4, 2, 150)], 650),
        ("gtsshoot", vec![(3, 2, 100), (4, 2, 500)], 1000),
        ("storm", vec![(3, 2, 300), (4, 2, 300)], 800),
        ("2xhero", vec![(3, 2, 100), (4, 2, 100)], 600),
        // Exceptions preserved in OSS: SharkMan stops on obstacles; MagicMan & BloodSuk are actor-only.
        ("sharkman", vec![(3, 2, 500), (4, 2, 500)], 1000),
        ("magicman", vec![(3, 2, 500), (4, 2, 500)], 900),
        ("bloodsuk", vec![(3, 2, 500), (4, 2, 500)], 800),
    ] {
        let mut b = oss_retail_fight("waterworks-comp");
        let p1 = b.player(1).unwrap();
        cast_oss_chip(&mut b, 0, chip, 800);
        assert_eq!(oss_rocks(&b), expected_rocks, "OSS {chip} steel cube HP");
        assert_eq!(b.objects.get(p1).hp, expected_p1_hp, "OSS {chip} P1 HP");
    }

    // NumbrMan: hits the (4,2) steel cube on enemy side with the rolled die damage.
    let mut num = oss_retail_fight("waterworks-comp");
    cast_oss_chip(&mut num, 0, "numbrman", 700);
    let r = oss_rocks(&num);
    assert_eq!(r[0], (3, 2, 500));
    assert!(r[1].2 < 500, "OSS numbrman must damage (4,2) steel cube, got {r:?}");

    // ColorMan: hits (4,1) steel cube on top row and (3,3) on bottom row in comp arena.
    let mut color = oss_retail_fight("comp");
    cast_oss_chip(&mut color, 0, "colorman", 600);
    assert_eq!(
        oss_rocks(&color),
        [(3, 2, 1), (4, 2, 1), (4, 1, 380), (3, 3, 380)],
        "OSS colorman must damage steel cubes on fire/aqua lanes"
    );
}

#[test]
fn oss_colorman_towers_cross_holes_on_both_lanes() {
    let c = oss();
    for (chip, damage) in [("colorman", 120), ("colorman2", 140), ("colorman3", 160)] {
        for (dir, row) in [(keys::UP, 1u8), (keys::DOWN, 3u8)] {
            let mut b = setup(&c, [deck(&c), deck(&c)]);
            confirm_picks(&mut b, 0, &[]);
            let victim = b.player(0).unwrap();
            let broken = b.content.rules().panels.roles.broken;
            for _ in 0..20 {
                fight_tick_on_side(&mut b, 0, dir);
            }
            for y in 1..=3 {
                b.set_panel_type(6, y, broken);
            }
            for x in 3..=5 {
                b.set_panel_type(x, row, broken);
            }
            give(&mut b, 1, chip);
            for t in 0..600 {
                fight_tick_on_side(&mut b, 1, if t == 0 { keys::A } else { 0 });
            }
            assert_eq!(
                b.objects.get(victim).hp,
                1000 - damage,
                "OSS {chip} tower on row {row} must cross holes"
            );
        }
    }
}

#[test]
fn oss_earth_steel_and_rockcube_shatter_with_distinct_debris_palettes() {
    let capture_debris_palette = |b: &mut Battle, max_ticks: usize| -> Option<u8> {
        for _ in 0..max_ticks {
            fight_tick_on_side(b, 0, 0);
            for r in visible_sprites(b, "rock") {
                let anim = b.objects.sprite(r).anim;
                if anim == 2 || anim == 3 {
                    return Some(b.objects.sprite(r).look.palette);
                }
            }
        }
        None
    };

    // 1. Earth block (1 HP) -> palette 3 (OSS Eff17 entry 4).
    let mut earth = oss_retail_fight("comp");
    fight_tick_on_side(&mut earth, 0, keys::B);
    assert_eq!(capture_debris_palette(&mut earth, 30), Some(3));

    // 2. Steel block (500 HP) -> palette 4 (OSS Eff17 entry 5).
    let mut steel = oss_retail_fight("waterworks-comp");
    let cube = visible_sprites(&steel, "rock")[0];
    steel.objects.get_mut(cube).timer = 2;
    assert_eq!(capture_debris_palette(&mut steel, 10), Some(4));

    // 3. RockCube -> palette 0 (OSS Eff17 entry 1).
    let mut rc = chip_battle::ready_battle(&oss(), "oss");
    cast_oss_chip(&mut rc, 0, "rockcube", 200);
    let cube = visible_sprites(&rc, "rock")[0];
    rc.objects.get_mut(cube).timer = 2;
    assert_eq!(capture_debris_palette(&mut rc, 10), Some(0));
}

/// Drive an OSS battle from start into Turn 15 active fighting.
fn advance_oss_to_turn_15_fight(c: &Arc<Content>, sides: [Side; 2]) -> Battle {
    let mut m = Match { sides, ..Match::empty(c, "oss").unwrap() };
    m.rounds.truncate(1);
    m.rounds[0].stage = Some(ids::stage(c, "oss", "comp").unwrap());
    let mut b = Battle::new(m.round(c, 16), c.clone());
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    for t in 0..40_000 {
        if b.round.turn == 15 && !b.paused {
            for _ in 0..5 {
                b.tick(
                    &[PlayerTick::default(), PlayerTick::default()],
                    TickEvents { link_closed: true, ..Default::default() },
                );
            }
            return b;
        }
        let l_press = if t % 2 == 0 { keys::L } else { 0 };
        let p0 = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        let p1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        b.tick(&[p0, p1], TickEvents { link_closed: true, ..Default::default() });
        assert!(b.round_end().is_none(), "battle must not end before Turn 15");
    }
    panic!("failed to reach Turn 15 active fight");
}

#[test]
fn oss_final_match_bypasses_turn_16_custom_resets_state_freezes_gauge_and_plays_banners_and_sfx() {
    use saito_battle::collision::{f1, timer};
    use saito_battle::content::BannerRole;
    use saito_battle::rules::Fact;
    use saito_content_api::Value;

    let c = oss();
    let builds = Builds::of(&c, "oss").unwrap();
    let mut p0_build = deck(&c);
    let mut p1_build = deck(&c);
    builds.take_preset(&c, &mut p1_build, "character", "star").unwrap();
    for s in [&mut p0_build, &mut p1_build] {
        s.set_fact(&c, "buster_attack", &[Fact::Value(Value::Int(1))]).unwrap();
        s.set_fact(&c, "buster_rapid", &[Fact::Value(Value::Int(1))]).unwrap();
        s.set_fact(&c, "buster_charge", &[Fact::Value(Value::Int(1))]).unwrap();
    }
    let mut b = advance_oss_to_turn_15_fight(&c, [p0_build, p1_build]);

    // Populate Turn 15 battle state that B6XJ OV0 0x0206CFA4 must reset on Turn 16:
    // asymmetric HP, active Barrier/Aura, Invis, IronBody, Paralysis, Candle summon, RockCube, and chips in hand.
    cast_oss_chip(&mut b, 0, "lifeaura", 200);
    cast_oss_chip(&mut b, 0, "candle1", 200);
    cast_oss_chip(&mut b, 0, "rockcube", 200);
    cast_oss_chip(&mut b, 1, "ironbody", 200);
    give(&mut b, 0, "cannon");
    give(&mut b, 1, "sword");
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    b.objects.get_mut(p0).hp = 850;
    b.objects.get_mut(p1).hp = 120;
    let p1_cid = b.objects.get(p1).collision.unwrap();
    b.collision.get_mut(p1_cid).f1 |= f1::PARALYZED;
    b.collision.get_mut(p1_cid).status_timers[timer::PARALYZE] = 90;
    // Steal a panel to confirm FINAL MATCH does NOT reset the field panels.
    b.field.panel_mut(4, 2).unwrap().alliance = 0;

    assert!(!visible_sprites(&b, "candle").is_empty(), "candle must be on field before Turn 16");
    assert!(!visible_sprites(&b, "rock").is_empty(), "rockcube must be on field before Turn 16");
    assert_ne!(b.collision.get(b.objects.get(p0).collision.unwrap()).barrier, 0, "aura must be up before Turn 16");

    // Fill gauge on Turn 15 and press L to enter Turn 16.
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= saito_battle::battle::battle_flags::GAUGE_FULL;

    let max_banner = c.defs.roles().banner(BannerRole::MaxMode);
    let start_banner = c.defs.roles().banner(BannerRole::TurnStart);
    let mut saw_custom_screen_on_16 = false;
    let mut saw_custom_open_sfx_on_16 = false;
    let mut saw_heal_fx_while_paused = false;
    let mut max_frames = 0;
    let mut start_frames = 0;
    let mut effect_tick = None;
    let mut logo_tick = None;
    let mut resumed_turn_16 = false;

    for t in 0..800 {
        let held = if t == 0 { keys::L } else { 0 };
        b.tick(
            &[PlayerTick { held, ..Default::default() }, PlayerTick::default()],
            TickEvents { link_closed: true, ..Default::default() },
        );
        assert!(b.round_end().is_none(), "OSS Turn 16 must not end in a draw");
        if b.round.turn == 16 {
            if b.custom.sides.iter().any(|s| s.screen.is_some()) {
                saw_custom_screen_on_16 = true;
            }
            if played(&b, "custom-open") {
                saw_custom_open_sfx_on_16 = true;
            }
            if played(&b, "max-mode-effect") {
                assert!(effect_tick.replace(t).is_none(), "duplicate effect sound");
            }
            if played(&b, "max-mode-logo") {
                assert!(logo_tick.replace(t).is_none(), "duplicate logo sound");
                assert_eq!(effect_tick, Some(t - 30));
            }
            if b.paused && visible_sprites(&b, "heal").len() >= 2 {
                saw_heal_fx_while_paused = true;
            }
            if b.banner_for(0) == Some(max_banner) {
                assert_eq!(b.banner.ds_frame(), Some(max_frames));
                assert_eq!(logo_tick, Some(t - 2 - i32::from(max_frames)));
                assert_eq!(b.banner_for(1), Some(max_banner));
                max_frames += 1;
            }
            if b.banner_for(0) == Some(start_banner) {
                assert_eq!(max_frames, 68);
                assert_eq!(b.banner.ds_frame(), Some(start_frames));
                start_frames += 1;
            }
            if !b.paused && b.round.max_mode {
                resumed_turn_16 = true;
                break;
            }
        }
    }

    assert!(!saw_custom_screen_on_16, "OSS Turn 16 must bypass Custom Screen selection completely (OV0 0x0206723C)");
    assert!(!saw_custom_open_sfx_on_16, "OSS Turn 16 bypass must not play custom-open SFX");
    assert!(effect_tick.is_some(), "OSS FINAL MATCH must play SFX 279 (max-mode-effect, OV0 0x0206CF40)");
    assert!(saw_heal_fx_while_paused, "OSS FINAL MATCH must animate heal (00-f7) FX on both Navis while paused (OV0 0x0206CF50)");
    assert_eq!(max_frames, 68, "OSS FINAL MATCH must display Banner 0x0C (FINAL MATCH)");
    assert!(logo_tick.is_some(), "OSS FINAL MATCH must play SFX 280 (max-mode-logo, OV0 0x0206D02C)");
    assert_eq!(start_frames, 68, "OSS FINAL MATCH must display BATTLE START! after undimming (OV0 0x0206D082 -> 0x0206CB34)");
    assert!(resumed_turn_16, "OSS FINAL MATCH must resume active fighting on Turn 16");

    // Verify full 0x0206CFA4 state reset on both Navis.
    for side in 0..2u8 {
        let r = b.player(side).unwrap();
        let o = b.objects.get(r);
        assert_eq!((o.hp, o.max_hp), (400, 400), "side {side} HP/MaxHP must be reset to 400/400");
        assert_eq!((b.stats[side as usize].hp, b.stats[side as usize].max_hp), (400, 400));
        assert_eq!((b.stats[side as usize].attack, b.stats[side as usize].rapid, b.stats[side as usize].charge), (5, 5, 5));
        assert!(b.hands[side as usize].ids[0].is_none(), "side {side} chip hand must be cleared");
        assert!(!b.chip_hud[side as usize].icons && !b.chip_hud[side as usize].window, "side {side} chip HUD must be hidden");
        let cid = o.collision.unwrap();
        let col = b.collision.get(cid);
        assert_eq!(col.barrier, 0, "side {side} barrier/aura must be cleared");
        assert_eq!(col.f1 & (f1::IRON_BODY | f1::INVISIBLE | f1::FLASHING | f1::PARALYZED), 0, "side {side} buffs/statuses must be cleared");
    }
    assert!(visible_sprites(&b, "candle").is_empty(), "field summon (candle) must be despawned (OV0 0x0206EEC6)");
    assert!(visible_sprites(&b, "rock").is_empty(), "4-slot obstacle (rockcube) must be despawned (OV0 0x02068EAC)");
    assert_eq!(b.field.panel(4, 2).unwrap().alliance, 0, "field panels must NOT be reset on FINAL MATCH");

    // Start can open the local menu but cannot pause the link battle.
    for side in 0..2 {
        fight_tick_on_side(&mut b, side, keys::START);
        assert!(b.pause_requests()[side]);
        assert!(!b.paused);
    }

    // Verify Custom Gauge is hidden and permanently frozen (never fills, Turn 17 never opens).
    assert!(!b.gauge.enabled && b.gauge.value == 0 && b.hud_hidden.gauge, "Custom Gauge must be hidden and disabled in FINAL MATCH");
    for t in 0..1_200 {
        let held = if t % 2 == 0 { keys::L } else { 0 };
        b.tick(
            &[PlayerTick { held, ..Default::default() }, PlayerTick { held, ..Default::default() }],
            TickEvents { link_closed: true, ..Default::default() },
        );
        assert_eq!(b.round.turn, 16, "Turn 17 must never open in OSS FINAL MATCH");
        assert_eq!(b.gauge.value, 0, "Custom Gauge must remain frozen at 0 in FINAL MATCH");
        assert!(!b.gauge.enabled && b.hud_hidden.gauge, "Custom Gauge must stay hidden in FINAL MATCH");
    }
}

#[test]
fn oss_escape_during_final_match_replaces_the_banner_for_both_players() {
    use saito_battle::content::BannerRole;

    let c = oss();
    let mut b = advance_oss_to_turn_15_fight(&c, [deck(&c), deck(&c)]);
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= saito_battle::battle::battle_flags::GAUGE_FULL;
    let final_match = b.roles().banner(BannerRole::MaxMode);
    let draw = b.roles().banner(BannerRole::Draw);
    let mut escaped = false;
    let mut saw_draw = false;
    for tick in 0..600 {
        let mut input = [PlayerTick::default(), PlayerTick::default()];
        if tick == 0 {
            input[0].held = keys::L;
        } else if !escaped && b.banner_for(0) == Some(final_match) {
            input[1] = PlayerTick::escape_forfeit();
            escaped = true;
        }
        b.tick(&input, TickEvents { link_closed: true, ..Default::default() });
        if escaped {
            for side in 0..2 {
                assert_ne!(b.banner_for(side), Some(final_match));
            }
            if b.banner_for(0) == Some(draw) {
                assert_eq!(b.banner_for(1), Some(draw));
                saw_draw = true;
            }
        }
        if b.round_end().is_some() {
            break;
        }
    }
    assert!(saw_draw && b.round_end().is_some());
    assert_eq!(b.escaped_side(), Some(1));
    assert_eq!(b.round.winner, 0);
}

#[test]
fn oss_final_match_buster_damage_rapid_and_mercy_threshold_for_exe_and_star() {
    use saito_battle::collision::timer;
    use saito_battle::rules::Fact;
    use saito_content_api::Value;

    let c = oss();
    let builds = Builds::of(&c, "oss").unwrap();
    let mut p0_build = deck(&c);
    let mut p1_build = deck(&c);
    builds.take_preset(&c, &mut p1_build, "character", "star").unwrap();
    for s in [&mut p0_build, &mut p1_build] {
        s.set_fact(&c, "buster_attack", &[Fact::Value(Value::Int(1))]).unwrap();
        s.set_fact(&c, "buster_rapid", &[Fact::Value(Value::Int(1))]).unwrap();
        s.set_fact(&c, "buster_charge", &[Fact::Value(Value::Int(1))]).unwrap();
    }
    let mut b = advance_oss_to_turn_15_fight(&c, [p0_build, p1_build]);
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= saito_battle::battle::battle_flags::GAUGE_FULL;
    for t in 0..600 {
        let held = if t == 0 { keys::L } else { 0 };
        b.tick(&[PlayerTick { held, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        if b.round.turn == 16 && !b.paused && b.round.max_mode {
            break;
        }
    }
    assert!(b.round.max_mode && !b.paused);

    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    // 1. EXE1 uncharged buster (6 dmg < 10): deals 6 dmg, NO flinch, NO mercy flash (OV0 0x0206EB72).
    let hp_before = b.objects.get(p1).hp;
    fight_tick_on_side(&mut b, 0, keys::B);
    let mut p1_flinched = false;
    let mut p1_flash = 0u16;
    for _ in 0..16 {
        fight_tick_on_side(&mut b, 0, 0);
        if b.objects.get(p1).anim == 5 {
            p1_flinched = true;
        }
        if let Some(cid) = b.objects.get(p1).collision {
            p1_flash = p1_flash.max(b.collision.get(cid).status_timers[timer::FLASH]);
        }
    }
    assert_eq!(hp_before - b.objects.get(p1).hp, 6, "FINAL MATCH uncharged buster must deal 6 damage");
    assert!(!p1_flinched, "uncharged buster must not flinch");
    assert_eq!(p1_flash, 0, "OSS < 10 dmg hit must NOT grant mercy flash (OV0 0x0206EB72)");

    // 2. Second uncharged buster right away must also connect (no mercy invincibility blocking rapid fire).
    let hp_before2 = b.objects.get(p1).hp;
    fight_tick_on_side(&mut b, 0, keys::B);
    for _ in 0..16 {
        fight_tick_on_side(&mut b, 0, 0);
    }
    assert_eq!(hp_before2 - b.objects.get(p1).hp, 6, "rapid-fire buster must keep hitting without 78f mercy lockout");

    // 3. Shooting Star MegaMan auto-charged shot (charge=5 -> 26f, 6x = 36 dmg >= 10):
    //    deals 36 dmg, suppresses flinch (charge==5), and grants 78f mercy flash (OV0 0x0206EB78).
    for _ in 0..35 {
        fight_tick_on_side(&mut b, 1, 0);
    }
    let p0_hp_before = b.objects.get(p0).hp;
    fight_tick_on_side(&mut b, 1, keys::B);
    let mut p0_flinched = false;
    let mut p0_flash = 0u16;
    for _ in 0..20 {
        fight_tick_on_side(&mut b, 1, 0);
        if b.objects.get(p0).anim == 5 {
            p0_flinched = true;
        }
        if let Some(cid) = b.objects.get(p0).collision {
            p0_flash = p0_flash.max(b.collision.get(cid).status_timers[timer::FLASH]);
        }
    }
    assert_eq!(p0_hp_before - b.objects.get(p0).hp, 36, "FINAL MATCH SS MegaMan charge shot must deal 36 (6x6) damage");
    assert!(!p0_flinched, "FINAL MATCH must suppress flinch on >= 10 damage hits");
    assert_eq!(p0_flash, 77, "FINAL MATCH >= 10 damage hit must grant 78f mercy flash (77 after first tick)");
}

/// Helper: trigger Turn 16 FINAL MATCH from Turn 15 active fighting and advance until active fight resumes.
fn enter_oss_final_match(b: &mut Battle) {
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= saito_battle::battle::battle_flags::GAUGE_FULL;
    for t in 0..800 {
        let held = if t == 0 { keys::L } else { 0 };
        b.tick(
            &[PlayerTick { held, ..Default::default() }, PlayerTick::default()],
            TickEvents { link_closed: true, ..Default::default() },
        );
        if b.round.turn == 16 && !b.paused && b.round.max_mode {
            return;
        }
    }
    panic!("failed to enter Turn 16 FINAL MATCH active fight");
}

#[test]
fn oss_final_match_mid_ss_lock_warp_restores_home_and_clears_phantom_collision() {
    use saito_battle::field::pflags;
    use saito_battle::kinds::player::{NaviAction, navi_action};

    let c = oss();
    let builds = Builds::of(&c, "oss").unwrap();
    let mut p0_build = deck(&c);
    builds.take_preset(&c, &mut p0_build, "character", "star").unwrap();
    let p1_build = deck(&c);
    let mut b = advance_oss_to_turn_15_fight(&c, [p0_build, p1_build]);

    let p0 = b.player(0).unwrap();
    let home = b.objects.get(p0).panel;
    give(&mut b, 0, "sword");

    // Activate SS lock-on (X) and launch Sword (A) so Star MegaMan warps onto enemy column 4.
    fight_tick_on_side(&mut b, 0, keys::X);
    fight_tick_on_side(&mut b, 0, 0);
    fight_tick_on_side(&mut b, 0, keys::A);
    let mut warped_panel = None;
    for _ in 0..12 {
        fight_tick_on_side(&mut b, 0, 0);
        let cur = b.objects.get(p0).panel;
        if cur != home {
            warped_panel = Some(cur);
            break;
        }
    }
    let dest = warped_panel.expect("Star MegaMan should warp onto an enemy panel during lock-on Sword");
    assert_eq!(dest.x, 4, "expected lock-on Sword warp to column 4 in front of P2");

    // Enter Turn 16 FINAL MATCH while Star MegaMan is mid-warp on the enemy column.
    enter_oss_final_match(&mut b);

    // Must snap cleanly back to home column (never column 0), cancel wrapper, and unreserve dest.
    assert_eq!(b.objects.get(p0).panel, home, "Star MegaMan must return to home panel after FINAL MATCH reset");
    assert_eq!(navi_action(&b, p0), NaviAction::Idle, "lock-on wrapper must be cancelled on FINAL MATCH");
    assert_eq!(
        b.field.panel(dest.x, dest.y).unwrap().flags & pflags::RESERVED,
        0,
        "vacated lock-on warp destination panel must not remain reserved"
    );

    // Step P0 up to row 1 so P0 is off row 2, then have P1 fire down row 2 through `dest`.
    // If `dest` retained a phantom collision mask bit for P0, P1's shot would hit P0 remotely.
    for _ in 0..12 {
        fight_tick_on_side(&mut b, 0, keys::UP);
        if b.objects.get(p0).panel.y == 1 {
            break;
        }
    }
    assert_eq!(b.objects.get(p0).panel, saito_battle::object::PanelPos { x: home.x, y: 1 });
    let hp_before = b.objects.get(p0).hp;
    fight_tick_on_side(&mut b, 1, keys::B);
    for _ in 0..20 {
        fight_tick_on_side(&mut b, 1, 0);
    }
    assert_eq!(
        b.objects.get(p0).hp,
        hp_before,
        "vacated warp destination panel must not retain a phantom collision mask for P0"
    );
}

#[test]
fn oss_final_match_exits_active_flinch_reaction_with_controllable_star_megaman() {
    use saito_battle::actor::status;
    use saito_battle::collision::f1;
    use saito_battle::kinds::player::{NaviAction, navi_action};

    let c = oss();
    let builds = Builds::of(&c, "oss").unwrap();
    let p0_build = deck(&c);
    let mut p1_build = deck(&c);
    builds.take_preset(&c, &mut p1_build, "character", "star").unwrap();
    let mut b = advance_oss_to_turn_15_fight(&c, [p0_build, p1_build]);

    let p1 = b.player(1).unwrap();
    give(&mut b, 0, "cannon");
    fight_tick_on_side(&mut b, 0, keys::A);
    let mut entered_flinch = false;
    for _ in 0..40 {
        fight_tick_on_side(&mut b, 0, 0);
        if navi_action(&b, p1) == NaviAction::Flinch && b.objects.get(p1).phase_init == 4 {
            entered_flinch = true;
            break;
        }
    }
    assert!(entered_flinch, "P2 Star MegaMan should enter an active Flinch reaction from Cannon");
    let p1_cid = b.objects.get(p1).collision.unwrap();
    assert_ne!(b.collision.get(p1_cid).f1 & f1::FLINCHING, 0);

    // Enter Turn 16 FINAL MATCH right in the middle of P2's Flinch reaction.
    enter_oss_final_match(&mut b);

    assert_eq!(navi_action(&b, p1), NaviAction::Idle, "Flinch reaction must be exited on FINAL MATCH");
    assert_eq!(b.collision.get(p1_cid).f1 & f1::FLINCHING, 0, "FLINCHING flag must be cleared on FINAL MATCH");
    let p1_aid = b.objects.get(p1).actor.unwrap();
    assert_ne!(
        b.actors.get(p1_aid).status & status::CONTROLLABLE,
        0,
        "CONTROLLABLE must be restored after exiting Flinch on FINAL MATCH"
    );

    // Immediately press Y (Star MegaMan Guard Shield) on the first tick of FINAL MATCH.
    fight_tick_on_side(&mut b, 1, keys::Y);
    let mut raised_guard = false;
    for _ in 0..10 {
        if b.collision.get(p1_cid).f1 & f1::GUARD != 0 {
            raised_guard = true;
            break;
        }
        fight_tick_on_side(&mut b, 1, 0);
    }
    assert!(raised_guard, "Star MegaMan must be able to use Y Shield immediately after FINAL MATCH exits Flinch");
}

#[test]
fn oss_final_match_cancels_pending_turn_15_dimming_chip_launch() {
    use saito_battle::kinds::player::{EngineAction, NaviAction, navi_action};

    let c = oss();
    let mut b = advance_oss_to_turn_15_fight(&c, [deck(&c), deck(&c)]);

    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    give(&mut b, 0, "bstrswrd");

    // Fill gauge, press A on tick 0 so EngineAction::DimmingChip is scheduled on P0
    // before dimming_chip::update runs on tick 1, then press L on tick 1 to enter FINAL MATCH.
    b.gauge.value = saito_battle::hud::CustomGauge::FULL;
    b.round.flags |= saito_battle::battle::battle_flags::GAUGE_FULL;
    fight_tick_on_side(&mut b, 0, keys::A);
    assert_eq!(
        navi_action(&b, p0),
        NaviAction::Engine(EngineAction::DimmingChip),
        "bstrswrd should queue EngineAction::DimmingChip on the A press tick"
    );

    enter_oss_final_match(&mut b);

    assert_eq!(navi_action(&b, p0), NaviAction::Idle, "pending DimmingChip must be cancelled on FINAL MATCH");
    for _ in 0..20 {
        fight_tick_on_side(&mut b, 0, 0);
        assert!(!b.is_dimmed(), "cancelled Turn 15 bstrswrd must never dim or execute in FINAL MATCH");
    }

    // Confirm P0 still has normal MegaBuster (hits P1 across the field for 6 dmg), not BstrSwrd.
    let hp_before = b.objects.get(p1).hp;
    fight_tick_on_side(&mut b, 0, keys::B);
    for _ in 0..16 {
        fight_tick_on_side(&mut b, 0, 0);
    }
    assert_eq!(hp_before - b.objects.get(p1).hp, 6, "P0 must fire normal 6-dmg MegaBuster instead of BstrSwrd");
}

#[test]
fn oss_final_match_mid_dash_clears_untouchable_and_restores_position() {
    use saito_battle::collision::f1;
    use saito_battle::kinds::player::{NaviAction, navi_action};

    let c = oss();
    let mut b = advance_oss_to_turn_15_fight(&c, [deck(&c), deck(&c)]);

    let p0 = b.player(0).unwrap();
    let p0_cid = b.objects.get(p0).collision.unwrap();
    let home_pos = b.objects.get(p0).pos;
    give(&mut b, 0, "dash");
    fight_tick_on_side(&mut b, 0, keys::A);

    let mut reached_dash_rush = false;
    for _ in 0..45 {
        fight_tick_on_side(&mut b, 0, 0);
        if b.collision.get(p0_cid).f1 & f1::UNTOUCHABLE != 0 && b.objects.get(p0).pos.x != home_pos.x {
            reached_dash_rush = true;
            break;
        }
    }
    assert!(reached_dash_rush, "P0 should become UNTOUCHABLE and visually displaced during Dash rush");

    enter_oss_final_match(&mut b);

    assert_eq!(navi_action(&b, p0), NaviAction::Idle, "Dash must be cancelled on FINAL MATCH");
    assert_eq!(b.collision.get(p0_cid).f1 & f1::UNTOUCHABLE, 0, "UNTOUCHABLE must be cleared when Dash is cancelled");
    assert_eq!(b.objects.get(p0).pos, home_pos, "displaced Dash sprite must snap back to panel center");

    // Verify P0 can be hit normally by P1's MegaBuster in FINAL MATCH.
    let hp_before = b.objects.get(p0).hp;
    fight_tick_on_side(&mut b, 1, keys::B);
    for _ in 0..16 {
        fight_tick_on_side(&mut b, 1, 0);
    }
    assert_eq!(hp_before - b.objects.get(p0).hp, 6, "P0 must take normal 6-dmg hit after cancelled Dash");
}

#[test]
fn oss_final_match_mid_knockback_slide_releases_panel_reservation() {
    use saito_battle::collision::f1;
    use saito_battle::field::pflags;

    let c = oss();
    let mut b = advance_oss_to_turn_15_fight(&c, [deck(&c), deck(&c)]);

    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let p1_cid = b.objects.get(p1).collision.unwrap();

    // Steal column 4 and step P0 to (4, 2) so GutsPnch knocks P1 from (5, 2) toward (6, 2).
    cast_oss_chip(&mut b, 0, "steal", 200);
    for _ in 0..60 {
        if b.objects.get(p0).panel.x == 4 {
            break;
        }
        fight_tick_on_side(&mut b, 0, keys::RIGHT);
    }
    assert_eq!(b.objects.get(p0).panel, saito_battle::object::PanelPos { x: 4, y: 2 });
    give(&mut b, 0, "gutspnch");
    fight_tick_on_side(&mut b, 0, keys::A);

    // Advance to the intermediate slide tick where P1's logical panel has already entered
    // `future_panel` (6, 2) while `f1::SLIDING` is still active and the reservation is still held.
    let mut caught_late_slide = false;
    for _ in 0..40 {
        fight_tick_on_side(&mut b, 0, 0);
        let o = b.objects.get(p1);
        if b.collision.get(p1_cid).f1 & f1::SLIDING != 0 && o.panel == o.future_panel && o.panel.x == 6 {
            caught_late_slide = true;
            break;
        }
    }
    assert!(caught_late_slide, "P1 should reach the intermediate knockback slide tick with panel == future_panel (6, 2)");
    assert_ne!(b.field.panel(6, 2).unwrap().flags & pflags::RESERVED, 0, "(6, 2) should be reserved during slide");

    enter_oss_final_match(&mut b);

    assert_eq!(b.collision.get(p1_cid).f1 & f1::SLIDING, 0, "SLIDING must be cleared on FINAL MATCH");
    assert_eq!(
        b.field.panel(6, 2).unwrap().flags & pflags::RESERVED,
        0,
        "interrupted knockback slide must release reservation on (6, 2)"
    );

    // Verify P1 can step off (6, 2) to (6, 1) and step back onto (6, 2).
    for _ in 0..16 {
        if b.objects.get(p1).panel.y == 1 {
            break;
        }
        fight_tick_on_side(&mut b, 1, keys::UP);
    }
    assert_eq!(b.objects.get(p1).panel, saito_battle::object::PanelPos { x: 6, y: 1 });
    for _ in 0..16 {
        if b.objects.get(p1).panel.y == 2 {
            break;
        }
        fight_tick_on_side(&mut b, 1, keys::DOWN);
    }
    assert_eq!(b.objects.get(p1).panel, saito_battle::object::PanelPos { x: 6, y: 2 }, "P1 must be able to re-enter (6, 2) after FINAL MATCH reset");
}

#[test]
fn gen1_quake_center_flashes_on_despawn_but_only_sparks_on_contact() {
    // Atk23 spawns Fx00[15] on the next update. Only the neighbors get Eff04.
    for game in ["exe1", "oss"] {
        let c = chip_battle::load_content(game);
        let base = chip_battle::ready_battle(&c, game);
        for (tier, damage) in [90, 120, 150].into_iter().enumerate() {
            let chip = format!("quake{}", tier + 1);
            for dodge in [false, true] {
                let mut b = base.clone();
                let target = b.player(1).unwrap();
                let center = b.objects.get(target).pos;
                let hp = b.objects.get(target).hp;
                chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, game, &chip).unwrap());
                fight_tick_on_side(&mut b, 0, keys::A);
                let mut impact = None;
                let mut flashes = Vec::new();
                let mut spark_steps = Vec::new();
                let mut splash = 0;
                for tick in 1..140 {
                    // Move diagonally clear of even Quake3's cross.
                    let input = match (dodge, tick) {
                        (true, 10) => keys::UP,
                        (true, 30) => keys::LEFT,
                        _ => 0,
                    };
                    fight_tick_on_side(&mut b, 1, input);
                    if played(&b, "gutsman-smash") {
                        impact = Some(tick);
                    }
                    for r in visible_sprites(&b, "warp-beam") {
                        assert_eq!(b.objects.sprite(r).anim, 0);
                        assert_eq!(b.objects.get(r).pos, center);
                        flashes.push(tick);
                    }
                    for r in visible_sprites(&b, "hit-spark") {
                        spark_steps.push(b.objects.sprite(r).steps);
                    }
                    let blasts = visible_sprites(&b, "bomb-blast");
                    assert!(blasts.iter().all(|&r| b.objects.get(r).pos != center));
                    splash = splash.max(blasts.len());
                }
                let land = impact.expect("missing Quake impact");
                assert_eq!(flashes, [land + 1, land + 2, land + 3, land + 4], "{game} {chip}");
                let expected: &[u32] = if dodge { &[] } else { &[1, 2, 3, 4, 5, 6] };
                assert_eq!(spark_steps, expected, "{game} {chip}");
                assert_eq!(splash, tier * 2, "{game} {chip}");
                assert_eq!(hp - b.objects.get(target).hp, if dodge { 0 } else { damage }, "{game} {chip}");
            }
        }
    }
}

/// The same two-player input stream exercises both Gen-1 packs. OSS uses
/// its B6XJ cut-in service, and EXE1 opts into that service for netplay.
fn chain_battle(game: &str) -> Battle {
    let c = chip_battle::load_content(game);
    let mut m = saito_match::pick::live(&c, game, 1, None).unwrap();
    m.cut_in_enabled = game == "exe1";
    let mut b = chip_battle::ready_match(&c, m, None);
    for side in 0..2 {
        let r = b.player(side).unwrap();
        b.objects.get_mut(r).hp = 400;
    }
    b
}

fn chain_hand(b: &mut Battle, game: &str, side: usize, first: &str, next: &str) {
    let c = b.content.clone();
    chip_battle::inject_chip(b, &c, side, ids::chip(&c, game, first).unwrap());
    let second = ids::chip(&c, game, next).unwrap();
    b.hands[side].ids[1] = Some(second);
    b.hands[side].damage[1] = c.chip(second).damage;
}

#[test]
fn exe1_default_blocks_an_otherwise_valid_cut_in() {
    let c = chip_battle::load_content("exe1");
    let mut b = chip_battle::ready_battle(&c, "exe1");
    chain_hand(&mut b, "exe1", 0, "recov10", "recov50");
    chain_hand(&mut b, "exe1", 1, "recov30", "recov80");
    fight_tick_on_side(&mut b, 0, keys::A);
    for tick in 1..=58 {
        fight_tick_on_side(&mut b, 1, if tick == 27 { keys::A } else { 0 });
        assert!(visible_sprites(&b, "cut-in-flash").is_empty());
    }
    assert_eq!(b.hands[1].cursor, 0);
}

#[test]
fn gen1_cut_in_uses_both_cards_eligibility_and_waits_eight_ticks() {
    for game in ["exe1", "oss"] {
        let base = chain_battle(game);
        for side in 0..2 {
            for (first, reply, press, accepted) in [
                ("recov10", "recov30", 26, false),
                ("recov10", "recov30", 27, true),
                ("recov10", "roll", 74, true),
                ("recov10", "recov30", 83, true),
                ("recov10", "recov30", 84, false),
                ("recov10", "cannon", 31, false),
                ("recov10", "escape", 31, false),
                ("escape", "recov30", 31, false),
                ("recov10", "z-canon1", 31, false),
                ("2xhero", "recov30", 31, false),
            ] {
                let mut b = base.clone();
                chain_hand(&mut b, game, side, first, "recov50");
                chain_hand(&mut b, game, 1 - side, reply, "recov80");
                fight_tick_on_side(&mut b, side, keys::A);
                for tick in 1..=press + 31 {
                    // Hold through the opening boundary. Only a fresh press can interrupt.
                    fight_tick_on_side(&mut b, 1 - side, if tick >= press { keys::A } else { 0 });
                    if !accepted {
                        assert!(visible_sprites(&b, "cut-in-flash").is_empty());
                    }
                    assert_eq!(
                        b.hands[1 - side].cursor,
                        u8::from(accepted && tick == press + 31),
                        "{game} P{side} {first} vs {reply} press={press} tick={tick}"
                    );
                }
            }
        }
    }
}

#[test]
fn gen1_cut_in_flashes_above_the_interrupted_navi_then_replaces_the_older_chip() {
    for game in ["exe1", "oss"] {
        let base = chain_battle(game);
        for side in 0..2 {
            let mut b = base.clone();
            chain_hand(&mut b, game, side, "recov10", "recov50");
            chain_hand(&mut b, game, 1 - side, "recov30", "recov80");
            let players = [side, 1 - side].map(|s| b.player(s as u8).unwrap());
            let hp = |battle: &Battle| players.map(|p| battle.objects.get(p).hp);
            let mut heals = Vec::new();
            let mut checkpoint = None;
            for tick in 0..400 {
                let before = hp(&b);
                let who = if tick == 31 { 1 - side } else { side };
                fight_tick_on_side(&mut b, who, if matches!(tick, 0 | 31 | 80) { keys::A } else { 0 });
                let flash = visible_sprites(&b, "cut-in-flash");
                let shown = (32..62).contains(&tick) || (81..111).contains(&tick);
                assert_eq!(flash.len(), usize::from(shown), "{game} P{side} tick={tick}");
                assert!(!played(&b, "chip-pick"));
                assert_eq!(played(&b, if game == "oss" { "cut-in" } else { "dim-chime" }), matches!(tick, 32 | 81));
                if let Some(&r) = flash.first() {
                    let user = players[usize::from(tick >= 81)];
                    let mut pos = b.objects.get(user).pos;
                    pos.x += if b.objects.get(user).alliance == 0 { 16 << 16 } else { -16 << 16 };
                    pos.z += 48 << 16;
                    assert_eq!(b.objects.get(r).pos, pos);
                    assert!(b.visible_to(r, 1));
                }
                if game == "oss" && matches!(tick, 28 | 72) {
                    let owner = if tick == 28 { side } else { 1 - side };
                    assert!(b.chip_hud_for(owner as u8).icons);
                    assert!(!b.chip_hud_for(1 - owner as u8).icons);
                }
                if matches!(tick, 31 | 80) {
                    assert!(!b.banner.shows_telop() && !b.remote_telop.shows_telop());
                }
                if tick == 45 {
                    checkpoint = Some(b.save_state());
                }
                if hp(&b) != before {
                    if game == "oss" {
                        // After the last cut-in finishes, the waiting Recov30 resumes.
                        let caster = if heals.is_empty() { side } else { 1 - side };
                        assert!(b.is_dimmed());
                        assert!(b.chip_hud_for(caster as u8).icons, "P{caster} healing on tick {tick}");
                        assert!(!b.chip_hud_for(1 - caster as u8).icons);
                    }
                    heals.push(hp(&b));
                }
            }
            assert_eq!(heals, [[450, 400], [450, 430]], "{game} P{side}");
            assert!(!b.is_dimmed());
            let digest = b.digest();
            b.load_state(&checkpoint.unwrap());
            for tick in 46..400 {
                fight_tick_on_side(&mut b, side, if tick == 80 { keys::A } else { 0 });
            }
            assert_eq!(b.digest(), digest);
        }
    }
}

// The object list runs P0 before P1. A hit from P1 is already in P0's
// collision on the trigger tick, and P0 processes it on its next update.
fn assert_oss_dim_hit(b: &Battle, side: usize, chip: &str, tick: usize, trigger: Option<usize>, damage: u16) {
    let o = b.objects.get(b.player(1 - side as u8).unwrap());
    let pending = b.collision.get(o.collision.unwrap()).acc.element_damage[0];
    let due = trigger.is_some_and(|t| tick >= t + side);
    let queued = side == 1 && trigger == Some(tick);
    if trigger.is_some_and(|t| tick == t || tick == t + 1) {
        assert!(b.is_dimmed(), "{chip} hit outside dimming");
    }
    assert_eq!(
        (o.hp, pending),
        (if due { 1000 - damage } else { 1000 }, if queued { damage } else { 0 }),
        "{chip}, side {side}, tick {tick}"
    );
}

#[test]
fn bass_shakes_on_each_contact_and_settles_on_the_last_launch() {
    let c = oss();
    for side in 0..2 {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, side, &[]);
        let owner = b.player(side as u8).unwrap();
        let target = b.player(1 - side as u8).unwrap();
        let pos = b.objects.get(target).pos;
        let hp = b.objects.get(target).hp;
        give(&mut b, side, "bass");
        let mut contacts = 0;
        let mut moved = false;
        let mut entered = None;
        for t in 0..600 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            let o = b.objects.get(target);
            let (x, y) = b.objects.sprite(target).look.shake_offset;
            assert_eq!(b.objects.get(owner).shake_timer, 0);
            if b.is_dimmed() {
                assert_eq!(o.pos, pos, "shake must not move the hitbox or the HP label");
            }
            if !visible_sprites(&b, "bass").is_empty() {
                entered.get_or_insert(t);
            }
            // OV9 0x021CC4FE submits all recorded panels on launch 15.
            // Earlier contacts can still be shaking during the 60-tick hold.
            assert_oss_dim_hit(&b, side, "bass", t, entered.map(|start| start + 280), 200);
            if entered.is_some_and(|start| t == start + 280) {
                assert!(b.is_dimmed() && played(&b, "machine-gun"));
                assert_ne!(o.shake_timer, 39 + side as u8, "settlement must not restart shake");
            }
            contacts += usize::from(o.shake_timer == 39);
            moved |= (x, y) != (0, 0);
        }
        // Every row pattern sends four or five shots through the middle row.
        assert!((4..=5).contains(&contacts), "side {side}, contacts {contacts}");
        assert!(moved);
        assert_eq!(b.objects.get(target).hp, hp - 200);
    }
}

#[test]
fn oss_pa_damage_starts_on_landing_spin_or_first_shot() {
    let c = oss();
    for (chip, sprite, delay, damage) in [
        ("hvystamp", "stamp-arm", 31, 400), // landing
        ("storm", "wind-arm", 24, 200),     // start of spin
        ("2xhero", "protoman", 156, 400),   // first shot
        ("dblhero2", "rogue", 156, 450),
    ] {
        for side in 0..2 {
            let mut b = setup(&c, [deck(&c), deck(&c)]);
            confirm_picks(&mut b, side, &[]);
            let target = b.player(1 - side as u8).unwrap();
            give(&mut b, side, chip);
            let mut entered = None;
            for t in 0..600 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if !visible_sprites(&b, sprite).is_empty() {
                    entered.get_or_insert(t);
                }
                assert_oss_dim_hit(&b, side, chip, t, entered.map(|start| start + delay), damage);
                let o = b.objects.get(target);
                if entered.is_some_and(|start| t == start + delay) {
                    assert!(b.is_dimmed());
                    assert_eq!(o.shake_timer, 39 + side as u8);
                    if chip == "hvystamp" {
                        assert!(played(&b, "gutsman-smash"));
                    }
                }
            }
            assert!(entered.is_some() && !b.is_dimmed(), "{chip}");
        }
    }
}

#[test]
fn oss_steal_hits_on_landing_while_dimmed() {
    let c = oss();
    for side in 0..2 {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, side, &[]);
        let target = b.player(1 - side as u8).unwrap();
        for _ in 0..20 {
            fight_tick_on_side(&mut b, 1 - side, keys::RIGHT);
        }
        give(&mut b, side, "steal");
        let mut landed = None;
        for t in 0..200 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            if played(&b, "steal-land") {
                assert!(b.is_dimmed());
                assert_eq!(b.objects.get(target).shake_timer, 39 + side as u8);
                landed = Some(t);
            }
            assert_oss_dim_hit(&b, side, "steal", t, landed, 10);
        }
        assert!(landed.is_some() && !b.is_dimmed());
    }
}

#[test]
fn oss_stoneman_waits_for_the_last_boulders_before_combining_damage() {
    let c = oss();
    for side in 0..2 {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, side, &[]);
        let target = b.player(1 - side as u8).unwrap();
        give(&mut b, side, "stoneman3");
        let mut entered = None;
        let mut contacts = 0;
        let mut breaks = Vec::new();
        for t in 0..800 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            if !visible_sprites(&b, "stoneman").is_empty() {
                entered.get_or_insert(t);
            }
            let Some(start) = entered else { continue };
            let actor = b.objects.get(target);
            if played(&b, "rock-break") {
                breaks.push(t - start);
            }
            if actor.shake_timer == 39 {
                contacts += 1;
            }
            if t - start == 514 {
                assert!(b.is_dimmed());
                assert!(contacts > 0);
            }
            assert_oss_dim_hit(&b, side, "stoneman3", t, Some(start + 514), 100 * contacts);
        }
        assert_eq!(breaks, [190, 351, 512]);
        assert!(!b.is_dimmed());
    }
}

#[test]
fn oss_shake_follows_contacts_even_when_damage_is_delayed_or_has_no_shake() {
    // Roll's twelve slaps precede one damage submission. ClockMan uses
    // the damage-only entry. FireMan submits the hit and shake together.
    for (chip, damage, contacts, delay) in [
        ("roll", 60, 12, 4),
        ("clockman", 120, 0, 0),
        ("fireman", 110, 1, 0),
        ("woodman", 70, 1, 30),
        ("magicman", 100, 1, 36),
    ] {
        let mut b = oss_retail_fight("waterworks-comp");
        let target = b.player(1).unwrap();
        give(&mut b, 0, chip);
        let mut refreshes = 0;
        let mut last_contact = None;
        for t in 0..750 {
            let previous = b.objects.get(target).shake_timer;
            let hp = b.objects.get(target).hp;
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
            let actor = b.objects.get(target);
            if actor.shake_timer > previous {
                assert!(b.is_dimmed());
                refreshes += 1;
                last_contact = Some(t);
            }
            if actor.hp != hp {
                assert!(b.is_dimmed(), "{chip}");
                if let Some(contact) = last_contact {
                    assert_eq!(t - contact, delay, "{chip}");
                }
            }
        }
        assert_eq!(refreshes, contacts, "{chip}");
        assert_eq!(b.objects.get(target).hp, 1000 - damage, "{chip}");
    }
}

#[test]
fn oss_direct_dimming_attacks_hit_once_on_the_final_contact() {
    let c = oss();
    for chip in [
        "gutsman", "sharkman", "bombman", "iceman", "elecman", "protoman", "skullman", "colorman", "pharoman",
        "numbrman", "shadoman", "ssrockman", "rogue", "pwr-canon", "dblrock", "bloodsuk", "gtsshoot", "bgstrait",
    ] {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, 0, &[]);
        let target = b.player(1).unwrap();
        if chip == "colorman" {
            for _ in 0..20 {
                fight_tick_on_side(&mut b, 1, keys::UP);
            }
        }
        give(&mut b, 0, chip);
        let mut contact = None;
        let mut hits = Vec::new();
        for t in 0..800 {
            let hp = b.objects.get(target).hp;
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
            let actor = b.objects.get(target);
            if actor.shake_timer == 39 {
                contact = Some(t);
            }
            if actor.hp < hp {
                assert!(b.is_dimmed(), "{chip} hit after undimming");
                hits.push(t);
            }
        }
        assert_eq!(hits, [contact.unwrap_or_else(|| panic!("{chip} missed"))], "{chip}");
    }
}

#[test]
fn oss_sprite_shake_runs_for_forty_ticks_even_outside_dimming() {
    let c = oss();
    let mut b = setup(&c, [deck(&c), deck(&c)]);
    confirm_picks(&mut b, 0, &[]);
    let target = b.player(1).unwrap();
    b.objects.get_mut(target).shake_timer = 40;
    // B6XJ OV0 0x0205F914 with the same seed draws X, then Y.
    b.rng.state = 0xA338_244F;
    for remaining in (0..40).rev() {
        fight_tick_on_side(&mut b, 0, 0);
        let offset = b.objects.sprite(target).look.shake_offset;
        assert_eq!(b.objects.get(target).shake_timer, remaining);
        assert!((-4..=3).contains(&offset.0) && (-4..=3).contains(&offset.1));
        match remaining {
            39 => assert_eq!(offset, (1, -3)),
            38 => assert_eq!(offset, (2, -1)),
            0 => assert_eq!(offset, (3, 1)),
            _ => {}
        }
    }
    assert_eq!(b.rng.state, 0xC584_4EE5);
    fight_tick_on_side(&mut b, 0, 0);
    assert_eq!(b.objects.sprite(target).look.shake_offset, (0, 0));
    assert_eq!(b.rng.state, 0xC584_4EE5);
}

#[test]
fn oss_dimming_damage_settles_live_before_undim() {
    let mut b = oss_retail_fight("waterworks-comp");
    let p1 = b.player(1).unwrap();
    give(&mut b, 0, "fireman");
    let mut hit_while_dimmed = false;
    let mut cube_damaged_while_dimmed = false;
    let mut saw_flinch_after_undim = false;
    let mut saw_mercy_after_undim = false;
    for t in 0..600 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if b.is_dimmed() {
            if b.objects.get(p1).hp < 1000 {
                hit_while_dimmed = true;
            }
            if oss_rocks(&b).iter().any(|&(_, _, hp)| hp < 500) {
                cube_damaged_while_dimmed = true;
            }
        } else if hit_while_dimmed {
            if saito_battle::kinds::player::navi_action(&b, p1) == saito_battle::kinds::player::NaviAction::Flinch {
                saw_flinch_after_undim = true;
            }
            if let Some(cid) = b.objects.get(p1).collision
                && b.collision.get(cid).f1 & saito_battle::collision::f1::FLASHING != 0
            {
                saw_mercy_after_undim = true;
            }
        }
    }
    assert!(hit_while_dimmed, "OSS FireMan must deduct HP live during dimming");
    assert!(cube_damaged_while_dimmed, "OSS FireMan must damage cubes live during dimming");
    assert!(saw_flinch_after_undim, "OSS FireMan must preserve pending flinch until undim");
    assert!(saw_mercy_after_undim, "OSS FireMan must preserve pending mercy flash until undim");
    assert!(!b.is_dimmed());
}

#[test]
fn allied_summons_ignore_owner_attacks_while_timebomb_stays_neutral() {
    let c = oss();
    // Allied Anubis & Candle ignore owner's Cannon; neutral TimeBom takes owner's Cannon.
    for (summon, owner_hits) in [("anubis", false), ("candle3", false), ("timebom3", true)] {
        let mut b = chip_battle::ready_battle(&c, "oss");
        chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", summon).unwrap());
        for t in 0..140 {
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        }
        let sprite_name = if summon.starts_with("candle") {
            "candle"
        } else if summon.starts_with("timebom") {
            "time-bomb"
        } else {
            "anubis"
        };
        let obj = visible_sprites(&b, sprite_name)
            .into_iter()
            .find(|&r| b.objects.get(r).collision.is_some())
            .expect(summon);
        let obj_y = b.objects.get(obj).panel.y;
        let p0 = b.player(0).unwrap();
        while b.objects.get(p0).panel.y != obj_y {
            let key = if b.objects.get(p0).panel.y < obj_y { keys::DOWN } else { keys::UP };
            for _ in 0..8 {
                fight_tick_on_side(&mut b, 0, key);
            }
            for _ in 0..8 {
                fight_tick_on_side(&mut b, 0, 0);
            }
        }
        let hp_before = b.objects.get(obj).hp;
        chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "cannon").unwrap());
        for t in 0..45 {
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        }
        let hp_after = if b.objects.get(obj).flags & saito_battle::object::flags::ACTIVE != 0 {
            b.objects.get(obj).hp
        } else {
            0
        };
        if owner_hits {
            assert!(hp_after < hp_before, "{summon} should be hit by owner's cannon");
        } else {
            assert_eq!(hp_after, hp_before, "{summon} must ignore owner's cannon");
        }
    }
}

#[test]
fn frozen_player_hit_again_thaws_cleanly_without_ice_shatter() {
    let c = oss();
    let mut b = chip_battle::ready_battle(&c, "oss");
    let p1 = b.player(1).unwrap();
    // Freeze P1 with IceMan, verify P1 actually enters FROZEN, then hit with Cannon before natural thaw.
    let hp_start = b.objects.get(p1).hp;
    chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "iceman").unwrap());
    for t in 0..550 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
    }
    assert!(b.objects.get(p1).hp < hp_start, "IceMan should damage P1 (was {hp_start}, now {})", b.objects.get(p1).hp);
    let cid = b.objects.get(p1).collision.unwrap();
    assert_ne!(
        b.collision.get(cid).f1 & saito_battle::collision::f1::FROZEN,
        0,
        "OSS IceMan must actually freeze P1 after undim"
    );
    // Hit P1 with Cannon while frozen (after mercy ends):
    for _ in 0..85 {
        fight_tick_on_side(&mut b, 0, 0);
    }
    assert_ne!(
        b.collision.get(cid).f1 & saito_battle::collision::f1::FROZEN,
        0,
        "P1 should still be frozen when Cannon fires"
    );
    chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "cannon").unwrap());
    let mut saw_shatter = false;
    for t in 0..50 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if played(&b, "rock-break") {
            saw_shatter = true;
        }
    }
    assert_eq!(
        b.collision.get(cid).f1 & saito_battle::collision::f1::FROZEN,
        0,
        "Cannon hit must thaw frozen P1"
    );
    assert!(!saw_shatter, "breaking freeze with a damaging hit must not play ice shatter");
    assert!(visible_sprites(&b, "ice-spike").is_empty());
}

#[test]
fn oss_invis_and_lifesavr_durations_and_custom_clears_pa() {
    let c = oss();
    // OSS Invis1 = 180f, LifeSavr = 480f + SFX.
    let mut b = chip_battle::ready_battle(&c, "oss");
    let p0 = b.player(0).unwrap();
    chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "invis1").unwrap());
    let mut invis_ticks = 0usize;
    for t in 0..450 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if !b.is_dimmed() && b.objects.get(p0).collision.is_some() {
            let cid = b.objects.get(p0).collision.unwrap();
            if b.collision.get(cid).f1 & saito_battle::collision::f1::INVISIBLE != 0 {
                invis_ticks += 1;
            }
        }
    }
    assert!((175..=185).contains(&invis_ticks), "OSS Invis1 expected ~180f, got {invis_ticks}");

    let mut b2 = chip_battle::ready_battle(&c, "oss");
    let p0_2 = b2.player(0).unwrap();
    b2.objects.get_mut(p0_2).hp = 100;
    chip_battle::inject_chip(&mut b2, &c, 0, ids::chip(&c, "oss", "lifesavr").unwrap());
    let mut ls_invis = 0usize;
    let mut invis_cue_count = 0usize;
    let mut heal_frames = 0;
    for t in 0..900 {
        fight_tick_on_side(&mut b2, 0, if t == 0 { keys::A } else { 0 });
        let effects = visible_sprites(&b2, "heal");
        assert!(effects.len() <= 1);
        heal_frames += effects.len();
        invis_cue_count += b2
            .sound_cues()
            .iter()
            .filter(|cue| matches!(cue, saito_battle::sound::SoundCue::Effect(id) if b2.content.assets.sounds[id.0 as usize] == "invisible"))
            .count();
        if !b2.is_dimmed() && b2.objects.get(p0_2).collision.is_some() {
            let cid = b2.objects.get(p0_2).collision.unwrap();
            if b2.collision.get(cid).f1 & saito_battle::collision::f1::INVISIBLE != 0 {
                ls_invis += 1;
            }
        }
    }
    assert_eq!(b2.objects.get(p0_2).hp, 600);
    assert_eq!(heal_frames, 16);
    assert_eq!(invis_cue_count, 1, "OSS LifeSavr must play invisible SFX exactly once");
    assert!((475..=485).contains(&ls_invis), "OSS LifeSavr expected ~480f invis, got {ls_invis}");

    // Custom confirm clears active timed PA.
    let mut b3 = setup(&c, [deck(&c), deck(&c)]);
    confirm_picks(&mut b3, 0, &[]);
    chip_battle::inject_chip(&mut b3, &c, 0, ids::chip(&c, "oss", "z-canon1").unwrap());
    let mut flashes = 0;
    for t in 0..200 {
        fight_tick_on_side(&mut b3, 0, if t == 0 { keys::A } else { 0 });
        let flash = !visible_sprites(&b3, "max-mode").is_empty();
        assert_eq!(played(&b3, "invisible"), flash && flashes == 0);
        flashes += usize::from(flash);
    }
    assert_eq!(flashes, 12);
    let pa_ticks = |battle: &Battle| match battle.stat(0, saito_battle::content::StatRole::PaTicks) {
        Some(saito_content_api::FieldValue::U16(v)) => v,
        _ => 0,
    };
    assert!(pa_ticks(&b3) > 0, "Z-Canon1 should be active");
    open_next_custom_turn(&mut b3);
    confirm_picks(&mut b3, 0, &[]);
    assert_eq!(pa_ticks(&b3), 0, "confirming Custom must clear active PA countdown");
}

#[test]
fn oss_invis_retains_hurtbox_for_attackers_without_taking_damage() {
    let c = oss();
    let mut b = chip_battle::ready_battle(&c, "oss");
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    // Move side 0 from (2, 2) to (3, 2) so side 1 at (5, 2) is 2 panels ahead (exact Typhoon range).
    for _ in 0..10 {
        let input = if b.objects.get(p0).panel.x < 3 { keys::RIGHT } else { 0 };
        fight_tick_on_side(&mut b, 0, input);
    }
    assert_eq!((b.objects.get(p0).panel.x, b.objects.get(p1).panel.x), (3, 5));
    let hp_before = b.objects.get(p1).hp;

    // Side 1 activates Invis1; wait for dimming to finish so side 1 is actively INVISIBLE.
    chip_battle::inject_chip(&mut b, &c, 1, ids::chip(&c, "oss", "invis1").unwrap());
    let cid1 = b.objects.get(p1).collision.unwrap();
    for t in 0..160 {
        fight_tick_on_side(&mut b, 1, if t == 0 { keys::A } else { 0 });
        if !b.is_dimmed() && b.collision.get(cid1).f1 & saito_battle::collision::f1::INVISIBLE != 0 {
            break;
        }
    }
    assert_ne!(b.collision.get(cid1).f1 & saito_battle::collision::f1::INVISIBLE, 0, "side 1 must be INVISIBLE");
    assert!(b.content.rules().hit_test.attacker_hits_invis_flash, "OSS must enable attacker_hits_invis_flash");
    for _ in 0..5 {
        fight_tick_on_side(&mut b, 0, 0);
    }

    // 1. Side 0 uses Typhoon: vortex hits side 1's hurtbox (spawning hit-spark), while side 1 takes 0 damage.
    chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "typhoon").unwrap());
    let mut vortex_sparked = false;
    let mut vortex_seen = false;
    for t in 0..110 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if !visible_sprites(&b, "vortex").is_empty() {
            vortex_seen = true;
        }
        if !visible_sprites(&b, "hit-spark").is_empty() {
            vortex_sparked = true;
        }
    }
    assert!(vortex_seen, "Typhoon vortex must have spawned");
    assert!(vortex_sparked, "OSS Typhoon must connect and spawn hit-spark against INVISIBLE target (S-397)");
    assert_eq!(b.objects.get(p1).hp, hp_before, "INVISIBLE target must take 0 damage from Typhoon");
    assert_ne!(b.collision.get(cid1).f1 & saito_battle::collision::f1::INVISIBLE, 0, "side 1 must still be INVISIBLE");

    // 2. Side 0 fires Cannon: shot connects on side 1's hurtbox (spawning cannon-spark), while side 1 takes 0 damage.
    chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "cannon").unwrap());
    let mut cannon_sparked = false;
    for t in 0..45 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if !visible_sprites(&b, "cannon-spark").is_empty() {
            cannon_sparked = true;
        }
    }
    assert!(cannon_sparked, "OSS Cannon must connect and spawn cannon-spark against INVISIBLE target (S-397)");
    assert_eq!(b.objects.get(p1).hp, hp_before, "INVISIBLE target must take 0 damage from Cannon");
}

#[test]
fn numbrman_shows_die_bomb_banner_and_sf_megaman_never_floats_after_undim() {
    let c = oss();
    // 1. NumberMan DieBomb banner appears during 90f pause and clears before detonation.
    let mut b = chip_battle::ready_battle(&c, "oss");
    chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "numbrman").unwrap());
    let mut saw_banner = None;
    for t in 0..600 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if let Some(db) = b.die_bomb[0] {
            saw_banner = Some(db);
        }
    }
    let db = saw_banner.expect("NumberMan must populate die_bomb banner");
    assert_eq!(db.mult, 10);
    assert!((1..=6).contains(&db.roll));
    assert_eq!(db.total, db.mult * db.roll as u16);
    assert!(b.die_bomb[0].is_none(), "die_bomb banner must clear after detonation");

    // 2. SF MegaMan taking multiple dimmed hits restores pos.z == 0 upon undim (no floating).
    let mut b2 = star_battle(1, 0);
    let sf = b2.player(1).unwrap();
    for _ in 0..3 {
        chip_battle::inject_chip(&mut b2, &c, 0, ids::chip(&c, "oss", "fireman").unwrap());
        for t in 0..500 {
            fight_tick_on_side(&mut b2, 0, if t == 0 { keys::A } else { 0 });
        }
        assert_eq!(b2.objects.get(sf).pos.z, 0, "SF MegaMan pos.z must return to 0 after undim");
    }
}

#[test]
fn infinite_hp_mode_absorbs_lethal_damage_and_resets_combo_after_idle() {
    let c = oss();
    let mut b = chip_battle::ready_battle(&c, "oss");
    b.infinite_hp[1].enabled = true;
    let p1 = b.player(1).unwrap();
    let max_hp = b.objects.get(p1).hp;

    // 3× Double Rockman (1500 total damage > 1000 HP) must never delete P1.
    // Wait 80 live ticks after each undim (> 78f mercy flash, < 90f combo reset) so the combo chains.
    for expected in [500u32, 1000, 1500] {
        chip_battle::inject_chip(&mut b, &c, 0, ids::chip(&c, "oss", "dblrock").unwrap());
        let mut saw_dim = false;
        for t in 0..600 {
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(!b.is_battle_over(), "infinite HP player must not die");
        assert_eq!(b.objects.get(p1).hp, max_hp);
        assert_eq!(b.infinite_hp[1].damage, expected);
        for _ in 0..80 {
            fight_tick_on_side(&mut b, 0, 0);
        }
    }

    // 89 damage-free fighting ticks must NOT arm reset yet; tick 90 arms reset.
    let mut b_edge = chip_battle::ready_battle(&c, "oss");
    b_edge.infinite_hp[1].enabled = true;
    chip_battle::inject_chip(&mut b_edge, &c, 0, ids::chip(&c, "oss", "cannon").unwrap());
    for t in 0..40 {
        fight_tick_on_side(&mut b_edge, 0, if t == 0 { keys::A } else { 0 });
        if b_edge.infinite_hp[1].damage == 40 {
            break;
        }
    }
    assert_eq!(b_edge.infinite_hp[1].damage, 40);
    assert_eq!(b_edge.infinite_hp[1].idle_ticks, 0, "damaging tick itself must not count as idle");
    for _ in 0..89 {
        fight_tick_on_side(&mut b_edge, 0, 0);
    }
    assert!(!b_edge.infinite_hp[1].pending_reset, "89 idle ticks must not arm reset yet");
    fight_tick_on_side(&mut b_edge, 0, 0);
    assert!(b_edge.infinite_hp[1].pending_reset, "90th idle tick must arm reset");
}

#[test]
fn oss_drain_shocks_every_third_completed_step_and_restarts_on_reapplication() {
    use saito_battle::collision::f1;
    use saito_battle::kinds::player::{NaviAction, navi_action};

    let c = oss();
    let mut b = chip_battle::ready_battle(&c, "oss");
    let victim = b.player(1).unwrap();
    let thunder = ids::chip(&c, "oss", "thunder3").unwrap();

    // Return to the casting row after two steps. A second hit must discard both steps.
    for steps in [2, 6] {
        let hp = b.objects.get(victim).hp;
        chip_battle::inject_chip(&mut b, &c, 0, thunder);
        for t in 0..220 {
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        }
        assert_eq!(b.objects.get(victim).hp, hp - 150);
        assert_eq!(visible_sprites(&b, "drain").len(), 1);

        for step in 1..=steps {
            let key = if step % 2 == 1 { keys::DOWN } else { keys::UP };
            let shock = step % 3 == 0;
            let mut flinched = false;
            let mut flashed = false;
            // Let the 78-frame mercy flash expire before checking the next step.
            for t in 0..if shock { 100 } else { 30 } {
                fight_tick_on_side(&mut b, 1, if t == 0 { key } else { 0 });
                flinched |= navi_action(&b, victim) == NaviAction::Flinch;
                let cid = b.objects.get(victim).collision.unwrap();
                flashed |= b.collision.get(cid).f1 & f1::FLASHING != 0;
            }
            assert_eq!(b.objects.get(victim).panel.y, if key == keys::DOWN { 3 } else { 2 });
            assert_eq!(b.objects.get(victim).hp, hp - 150 - 10 * (step / 3), "step {step}");
            assert_eq!(flinched, shock, "flinch on step {step}");
            assert_eq!(flashed, shock, "mercy flash on step {step}");
        }
    }
}

#[test]
fn oss_deletion_uses_0x73_sfx_distinct_obstacle_explosion_and_spiral_orbs() {
    use saito_battle::content::SoundRole;

    let c = oss();

    // 1. Replacing an obstacle (Candle1) must spawn `deletion` (00-df), never `player-deletion` (00-f3).
    let mut b_obs = chip_battle::ready_battle(&c, "oss");
    let roles = b_obs.roles();
    assert_eq!(c.assets.sounds[roles.sound(SoundRole::OwnHit).0 as usize], "damage", "OSS own_hit must map to damage (0x71 / 113)");
    assert_eq!(c.assets.sounds[roles.sound(SoundRole::Deleted).0 as usize], "navi-deleted", "OSS player deleted role must map to navi-deleted (0x73 / 115)");
    cast_oss_chip(&mut b_obs, 0, "candle1", 220);
    give(&mut b_obs, 0, "candle1");
    let mut saw_obj_explosion = false;
    let mut saw_player_flash = false;
    for t in 0..180 {
        fight_tick_on_side(&mut b_obs, 0, if t == 0 { keys::A } else { 0 });
        if !visible_sprites(&b_obs, "deletion").is_empty() {
            saw_obj_explosion = true;
        }
        if !visible_sprites(&b_obs, "player-deletion").is_empty() {
            saw_player_flash = true;
        }
    }
    assert!(saw_obj_explosion, "replacing Candle1 must spawn object deletion sprite (00-df)");
    assert!(!saw_player_flash, "obstacle removal must never spawn player-deletion flash (00-f3)");

    // 2. Player KO plays navi-deleted (0x73), spawns player-deletion (00-f3), keeps anim 0,
    //    and bursts 8 spiraling checkerboard deletion-orb (00-ec) objects.
    let mut b = chip_battle::ready_battle(&c, "oss");
    let p1 = b.player(1).unwrap();
    b.objects.get_mut(p1).hp = 1;
    let mut played_navi_deleted = false;
    let mut played_virus_deleted = false;
    let mut saw_ko_flash = false;
    let mut saw_ko_obj_explosion = false;
    let mut saw_all_8_directions = false;
    let mut saw_even_4 = false;
    let mut saw_odd_4 = false;
    let mut saw_spiral_x_drift = false;
    let mut ended = false;
    for t in 0..260 {
        let mut input = [PlayerTick::default(), PlayerTick::default()];
        if t == 0 {
            input[0].held = keys::B;
        }
        b.tick(&input, TickEvents { link_closed: true, ..Default::default() });
        played_navi_deleted |= played(&b, "navi-deleted");
        played_virus_deleted |= played(&b, "deleted");
        saw_ko_flash |= !visible_sprites(&b, "player-deletion").is_empty();
        saw_ko_obj_explosion |= !visible_sprites(&b, "deletion").is_empty();
        let orbs: Vec<_> = b
            .objects
            .in_order()
            .filter(|&r| b.objects.sprite(r).id.is_some_and(|i| c.assets.sprites[i.0 as usize] == "deletion-orb"))
            .collect();
        if orbs.len() == 8 {
            let mut dirs: Vec<u8> = orbs.iter().map(|&r| b.objects.get(r).action).collect();
            dirs.sort_unstable();
            assert_eq!(dirs, vec![0, 1, 2, 3, 4, 5, 6, 7], "all 8 orb directions 0..7 must be preserved after init");
            saw_all_8_directions = true;
            let timer = b.objects.get(orbs[0]).timer;
            if timer <= 20 {
                let even_vis = orbs.iter().filter(|&&r| b.objects.get(r).action % 2 == 0 && b.visible_to(r, 0)).count();
                let odd_vis = orbs.iter().filter(|&&r| b.objects.get(r).action % 2 == 1 && b.visible_to(r, 0)).count();
                assert!(
                    (even_vis == 4 && odd_vis == 0) || (even_vis == 0 && odd_vis == 4),
                    "expected 4-vs-0 checkerboard visibility on tick {timer}, got even={even_vis}, odd={odd_vis}"
                );
                if even_vis == 4 {
                    saw_even_4 = true;
                } else {
                    saw_odd_4 = true;
                }
            }
            // Orb with action=0 starts at angle 0 (straight down: sin(0)=0); spiraling (+1/tick) moves X off origin.
            if let Some(&o0) = orbs.iter().find(|&&r| b.objects.get(r).action == 0) {
                let obj = b.objects.get(o0);
                if obj.timer >= 5 && obj.pos.x != obj.vel.x {
                    saw_spiral_x_drift = true;
                }
            }
        }
        if b.round_end().is_some() {
            ended = true;
            break;
        }
    }
    assert!(played_navi_deleted, "OSS player KO must play navi-deleted (0x73 / 115)");
    assert!(!played_virus_deleted, "OSS player KO must not play virus/obstacle deleted (0x70 / 112)");
    assert!(saw_ko_flash, "OSS player KO must spawn player-deletion flash (00-f3)");
    assert!(!saw_ko_obj_explosion, "OSS player KO must not spawn obstacle deletion explosion (00-df)");
    assert!(saw_all_8_directions, "OSS player KO must spawn 8 orbs with distinct directions 0..7");
    assert!(saw_even_4 && saw_odd_4, "OSS deletion orbs must alternate 4 even / 4 odd checkerboard visibility");
    assert!(saw_spiral_x_drift, "OSS deletion orbs must spiral off their initial cardinal axis");
    assert!(ended, "OSS player KO must complete cleanly into RoundEnd");
}

#[test]
fn rogue_and_ss_seek_the_player_past_earth_and_steel() {
    use saito_battle::object::{Pool, sprite::Shadow};
    for (stage, ss_damage) in [("comp", 100), ("waterworks-comp", 200)] {
        for side in 0..2 {
            let mut b = oss_retail_fight(stage);
            let victim = b.player(1 - side as u8).unwrap();
            let target = b.objects.get(victim).panel;
            cast_oss_chip(&mut b, side, "rogue", 500);
            assert_eq!(b.objects.get(victim).hp, 820, "{stage} side {side}");
            give(&mut b, side, "ssrockman");
            let mut swing = 0;
            let mut companion = 0;
            for t in 0..550 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                for r in visible_sprites(&b, "war-rock") {
                    assert_eq!(r.pool, Pool::Attack);
                    assert_eq!(b.objects.sprite(r).look.shadow, Shadow::Ground);
                    companion += 1;
                }
                for r in visible_sprites(&b, "ssrockman") {
                    if b.objects.sprite(r).anim == 6 {
                        let p = b.objects.get(r).panel;
                        assert_eq!((p.x.abs_diff(target.x), p.y), (1, target.y));
                        assert_eq!(visible_sprites(&b, "sword").len(), usize::from(swing < 22));
                        assert_eq!(visible_sprites(&b, "wide-slash").len(), usize::from((6..21).contains(&swing)));
                        swing += 1;
                    }
                }
            }
            assert_eq!((companion, swing), (100, 52));
            assert_eq!(b.objects.get(victim).hp, 820 - ss_damage);
            assert!(oss_rocks(&b).iter().any(|&(_, _, hp)| hp == 400), "opening cut must still hit blocks");
        }
    }
}

#[path = "support/gen1_field.rs"]
mod gen1_field;

const DRAIN_TICKS: [u16; 4] = [7, 15, 23, 31];

fn field_battle(chip: &str, side: usize) -> Battle {
    let c = oss();
    let mut b = chip_battle::ready_battle(&c, "oss");
    chip_battle::inject_chip(&mut b, &c, side, ids::chip(&c, "oss", chip).unwrap());
    b
}

#[test]
fn ss_skips_the_warp_when_already_in_sword_range() {
    let mut b = field_battle("ssrockman", 0);
    for t in 0..20 {
        fight_tick_on_side(&mut b, 1, if t == 0 { keys::RIGHT } else { 0 });
    }
    let victim = b.player(1).unwrap();
    assert_eq!(b.objects.get(victim).panel.x, 4);
    let mut exits = 0;
    for t in 0..550 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        assert!(!played(&b, "ss-step"));
        for r in visible_sprites(&b, "ssrockman") {
            if b.objects.sprite(r).anim == 3 {
                exits += 1;
            }
        }
    }
    assert_eq!(exits, 4);
}

#[test]
fn oss_y_shield_blocks_mosquito_damage_but_not_the_attackers_recovery() {
    for (tier, power) in [(1, 50), (2, 70), (3, 90)] {
        for guarded in [false, true] {
            let mut b = star_battle(1, 5);
            let attacker = b.player(0).unwrap();
            let victim = b.player(1).unwrap();
            b.objects.get_mut(attacker).hp = 500;
            for t in 0..15 {
                fight_tick_on_side(&mut b, 1, if guarded && t == 0 { keys::Y } else { 0 });
            }
            cast_oss_chip(&mut b, 0, &format!("drain{tier}"), 450);
            assert_eq!(b.objects.get(attacker).hp, 500 + power);
            assert_eq!(b.objects.get(victim).hp, if guarded { 1000 } else { 1000 - power }, "tier {tier}, guard {guarded}");
        }
    }
}

#[test]
fn oss_remobit_cannot_apply_movement_damage_through_y_shield() {
    for (tier, power) in [(1, 80), (2, 100), (3, 120)] {
        for guarded in [false, true] {
            let mut b = star_battle(1, 5);
            let victim = b.player(1).unwrap();
            // All three routes first strike the far corner.
            for key in [keys::LEFT, keys::UP] {
                for t in 0..20 {
                    fight_tick_on_side(&mut b, 1, if t == 0 { key } else { 0 });
                }
            }
            let p = b.objects.get(victim).panel;
            assert_eq!((p.x, p.y), (6, 1));
            give(&mut b, 0, &format!("remobit{tier}"));
            fight_tick_on_side(&mut b, 0, keys::A);
            let mut live = 0;
            let mut zap = false;
            for _ in 0..360 {
                if !b.is_dimmed() {
                    live += 1;
                }
                fight_tick_on_side(&mut b, 1, if guarded && live == 50 { keys::Y } else { 0 });
                if played(&b, "remobit") {
                    zap = true;
                    break;
                }
            }
            assert!(zap);
            for _ in 0..100 {
                fight_tick_on_side(&mut b, 1, 0);
            }
            assert_eq!(b.objects.get(victim).hp, if guarded { 1000 } else { 1000 - power }, "tier {tier}, guard {guarded}");
            assert_eq!(visible_sprites(&b, "drain").len(), usize::from(!guarded));
        }
    }
}

#[test]
fn oss_geddon2_skips_reserved_panels_without_hanging() {
    use saito_battle::field::pflags;

    // Mid-step reservation: side `mover` steps UP (reserving destination during Depart)
    // while `caster` activates Geddon2. Before S-388, Geddon2's candidate scan ignored
    // `pflags::RESERVED` while `field.break_empty` refused to break it, causing an infinite dim loop.
    let c = oss();
    for caster in 0..2 {
        let mover = 1 - caster;
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, 0, &[]);
        give(&mut b, caster, "geddon2");
        let mover_ref = b.player(mover as u8).unwrap();
        let start = b.objects.get(mover_ref).panel;
        let reserved = (start.x, start.y - 1);

        let mut inputs = [PlayerTick::default(), PlayerTick::default()];
        inputs[mover].held = keys::UP;
        inputs[caster].held = keys::A;
        b.tick(&inputs, TickEvents { link_closed: true, ..Default::default() });
        assert_ne!(
            b.field.panel(reserved.0, reserved.1).unwrap().flags & pflags::RESERVED,
            0,
            "mover side {mover} must reserve {reserved:?} during Depart"
        );

        let mut saw_dim = b.is_dimmed();
        let mut finished = false;
        for _ in 0..400 {
            fight_tick_on_side(&mut b, caster, 0);
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                finished = true;
                break;
            }
        }
        assert!(saw_dim && finished, "Geddon2 (caster {caster}) must finish dimming cleanly");
        let roles = &b.content.rules().panels.roles;
        let p0 = b.objects.get(b.player(0).unwrap()).panel;
        let p1 = b.objects.get(b.player(1).unwrap()).panel;
        for y in 1..=3 {
            for x in 1..=6 {
                let keep = (x, y) == reserved || (x, y) == (p0.x, p0.y) || (x, y) == (p1.x, p1.y);
                let expected = if keep { roles.normal } else { roles.broken };
                assert_eq!(
                    b.field.panel(x, y).unwrap().kind,
                    expected,
                    "caster {caster} panel ({x}, {y})"
                );
            }
        }
    }

    // Star Force MegaMan SS Lock-On warp reserves the home panel while attacking from
    // `warp_dest`; an opposing Geddon2 must still finish cleanly without hanging on `warp_home`.
    let mut b = star_battle(0, 5);
    give(&mut b, 0, "sword");
    give(&mut b, 1, "geddon2");
    let p0_ref = b.player(0).unwrap();
    let home = b.objects.get(p0_ref).panel;
    fight_tick_on_side(&mut b, 0, keys::X);
    fight_tick_on_side(&mut b, 0, keys::A);
    let mut cast = false;
    for _ in 0..16 {
        let home_reserved = b.field.panel(home.x, home.y).unwrap().flags & pflags::RESERVED != 0;
        if home_reserved && b.objects.get(p0_ref).panel != home {
            fight_tick_on_side(&mut b, 1, keys::A);
            cast = true;
            break;
        }
        fight_tick_on_side(&mut b, 0, 0);
    }
    assert!(cast, "expected SS Lock-On warp to reserve home panel while displaced");
    let mut saw_dim = b.is_dimmed();
    let mut finished = false;
    for _ in 0..400 {
        fight_tick_on_side(&mut b, 1, 0);
        if b.is_dimmed() {
            saw_dim = true;
        } else if saw_dim {
            finished = true;
            break;
        }
    }
    assert!(saw_dim && finished, "Geddon2 must finish dimming cleanly during SS Lock-On warp");
    assert_eq!(
        b.field.panel(home.x, home.y).unwrap().kind,
        b.content.rules().panels.roles.normal,
        "reserved SS Lock-On home panel must remain intact"
    );
}

#[test]
fn navi_charge_effects_sort_in_front_even_when_reusing_a_lower_effect_slot() {
    use saito_battle::object::{Pool, sprite::Shadow};

    let c = oss();
    for (chip, actor_sprite, fx_sprite) in [
        ("bass", "bass", "bass-aura"),
        ("magicman", "magicman", "magic-orb"),
        ("iceman", "iceman", "ice-cube"),
        ("numbrman", "numberman", "dice-charge"),
    ] {
        for side in 0..2 {
            let other = 1 - side;
            let mut b = setup(&c, [deck(&c), deck(&c)]);
            confirm_picks(&mut b, side, &[]);
            give(&mut b, other, "recov10");
            give(&mut b, side, chip);

            // Opponent activates a dimming chip first (occupying Pool::Effect slot 0),
            // and `side` cuts in on tick 31 (taking a higher slot after the opponent's
            // controller / cut-in-flash). Once a lower slot is freed before the summoned
            // Navi spawns its charge/cast effect, the effect reuses slot < actor.slot.
            let mut saw_overlay = false;
            let mut reused_lower_slot = false;
            for t in 0..420 {
                let mut inputs = [PlayerTick::default(), PlayerTick::default()];
                if t == 0 {
                    inputs[other].held = keys::A;
                } else if t == 31 {
                    inputs[side].held = keys::A;
                }
                b.tick(&inputs, TickEvents { link_closed: true, ..Default::default() });
                assert!(!b.is_stopped(), "battle stopped: {:?}", b.round_end());

                let actor = visible_sprites(&b, actor_sprite).into_iter().next();
                let fx = visible_sprites(&b, fx_sprite).into_iter().next();
                if let (Some(actor_ref), Some(fx_ref)) = (actor, fx) {
                    saw_overlay = true;
                    assert_eq!(actor_ref.pool, Pool::Effect);
                    assert_eq!(fx_ref.pool, Pool::Effect);
                    if fx_ref.slot < actor_ref.slot {
                        reused_lower_slot = true;
                    }
                    let ap = b.objects.get(actor_ref).pos;
                    let fp = b.objects.get(fx_ref).pos;
                    assert_eq!(fp.x, ap.x, "{chip} side {side}: effect X must match actor");
                    assert!(
                        fp.y > ap.y,
                        "{chip} side {side}: effect ground Y ({:#x}) must sort strictly in front of actor ({:#x}) (slots fx={} actor={})",
                        fp.y,
                        ap.y,
                        fx_ref.slot,
                        actor_ref.slot,
                    );
                    assert_eq!(
                        fp.y - fp.z,
                        ap.y - ap.z,
                        "{chip} side {side}: effect screen Y must match actor exactly",
                    );
                    assert_eq!(b.objects.sprite(fx_ref).look.shadow, Shadow::WithSprite);
                    assert_eq!(
                        b.objects.sprite(fx_ref).look.priority,
                        b.objects.sprite(actor_ref).look.priority,
                    );
                }
            }
            assert!(saw_overlay, "{chip} side {side}: summoned Navi must show its overlay effect");
            assert!(
                reused_lower_slot,
                "{chip} side {side}: test must exercise overlay reusing a lower Pool::Effect slot than actor",
            );
        }
    }
}

#[test]
fn ss_navi_chip_lock_reticle_uses_target_pos_with_12px_height_offset() {
    use saito_battle::object::sprite::Shadow;
    let c = oss();
    for side in 0..=1 {
        let mut b = setup(&c, [deck(&c), deck(&c)]);
        confirm_picks(&mut b, side, &[]);
        give(&mut b, side, "ssrockman");
        let victim = b.player(1 - side as u8).unwrap();
        // Verify both ground and elevated target positions propagate into Eff54 mode 1
        // (OV9 0x021A7E94 + 0x021A7ED0: target.pos + (0, 0, 12 << 16)).
        b.objects.get_mut(victim).pos.z = if side == 1 { 0x5_0000 } else { 0 };
        let expected_target_pos = b.objects.get(victim).pos;

        let mut saw_search = false;
        let mut saw_lock = false;
        for t in 0..350 {
            fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            for r in visible_sprites(&b, "ss-reticle") {
                let anim = b.objects.sprite(r).anim;
                let pos = b.objects.get(r).pos;
                assert_eq!(b.objects.sprite(r).look.shadow, Shadow::WithSprite);
                if anim == 0 {
                    saw_search = true;
                    assert_eq!(pos.z, 0, "side {side}: search reticle stays at ground z");
                } else if anim == 1 {
                    saw_lock = true;
                    assert_eq!(
                        pos,
                        saito_battle::object::Vec3 {
                            x: expected_target_pos.x,
                            y: expected_target_pos.y,
                            z: expected_target_pos.z + 0xC_0000,
                        },
                        "side {side}: lock-on reticle must track target pos with +12px Z offset",
                    );
                }
            }
        }
        assert!(saw_search, "side {side}: expected SS Rockman search reticle (anim 0)");
        assert!(saw_lock, "side {side}: expected SS Rockman lock-on reticle (anim 1)");
    }
}
