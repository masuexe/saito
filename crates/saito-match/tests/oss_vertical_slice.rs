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
            for tick in 0..550 {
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

fn aim(b: &mut Battle, side: usize) {
    let me = b.player(side as u8).unwrap();
    let ai = b.objects.get(me).actor.unwrap();
    fight_tick_on_side(b, side, keys::X);
    let mut locked = played(b, "ss-lock");
    for _ in 0..4 {
        fight_tick_on_side(b, side, keys::X);
        locked |= played(b, "ss-lock");
        assert_eq!(b.actors.get(ai).charge_counter, 0);
    }
    assert!(locked, "failed to acquire the opponent");
    assert!(reticle(b, side).is_some());
    assert!(reticle(b, 1 - side).is_none());
    fight_tick_on_side(b, side, 0);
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
            if played(&b, "ss-search") {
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
fn oss_dimming_attacks_damage_obstacles_except_sharkman_magicman_and_bloodsuk() {
    // Waterworks-comp: P0 at (2,2), P1 at (5,2), 500 HP steel cubes at (3,2) and (4,2).
    for (chip, expected_rocks, expected_p1_hp) in [
        ("fireman", vec![(3, 2, 390), (4, 2, 390)], 890),
        ("woodman", vec![(3, 2, 500), (4, 2, 430)], 930),
        ("iceman", vec![(3, 2, 500), (4, 2, 420)], 920),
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
