//! End-to-end integration tests for EXE4.5 Real Operation (Controller-3, RockMan).

use saito_battle::battle::{Battle, TickEvents, mode};
use saito_battle::input::{PlayerTick, keys};

const STARTER_FOLDER_TOML: &str = r#"
game = "exe45"
seed = 7

[[round]]

[left]
navi = "megaman"
folder = [
    { chip = "cannon", code = "A" },
    { chip = "cannon", code = "A" },
    { chip = "cannon", code = "A" },
    { chip = "airshot", code = "A" },
    { chip = "airshot", code = "A" },
    { chip = "airshot", code = "A" },
    { chip = "vulcan1", code = "A" },
    { chip = "vulcan1", code = "A" },
    { chip = "vulcan1", code = "A" },
    { chip = "minibomb", code = "A" },
    { chip = "minibomb", code = "A" },
    { chip = "minibomb", code = "A" },
    { chip = "energbom", code = "A" },
    { chip = "sword", code = "A" },
    { chip = "sword", code = "A" },
    { chip = "sword", code = "A" },
    { chip = "wideswrd", code = "A" },
    { chip = "wideswrd", code = "A" },
    { chip = "crakout", code = "A" },
    { chip = "crakout", code = "A" },
    { chip = "recov10", code = "A" },
    { chip = "recov10", code = "A" },
    { chip = "recov10", code = "A" },
    { chip = "recov50", code = "A" },
    { chip = "areagrab", code = "A" },
    { chip = "barrier", code = "A" },
    { chip = "atk-10", code = "A" },
    { chip = "roll", code = "A" },
    { chip = "gutsman", code = "A" },
    { chip = "numbrman", code = "A" },
]

[right]
navi = "megaman"
folder = [
    { chip = "cannon", code = "A" },
    { chip = "cannon", code = "A" },
    { chip = "cannon", code = "A" },
    { chip = "airshot", code = "A" },
    { chip = "airshot", code = "A" },
    { chip = "airshot", code = "A" },
    { chip = "vulcan1", code = "A" },
    { chip = "vulcan1", code = "A" },
    { chip = "vulcan1", code = "A" },
    { chip = "minibomb", code = "A" },
    { chip = "minibomb", code = "A" },
    { chip = "minibomb", code = "A" },
    { chip = "energbom", code = "A" },
    { chip = "sword", code = "A" },
    { chip = "sword", code = "A" },
    { chip = "sword", code = "A" },
    { chip = "wideswrd", code = "A" },
    { chip = "wideswrd", code = "A" },
    { chip = "crakout", code = "A" },
    { chip = "crakout", code = "A" },
    { chip = "recov10", code = "A" },
    { chip = "recov10", code = "A" },
    { chip = "recov10", code = "A" },
    { chip = "recov50", code = "A" },
    { chip = "areagrab", code = "A" },
    { chip = "barrier", code = "A" },
    { chip = "atk-10", code = "A" },
    { chip = "roll", code = "A" },
    { chip = "gutsman", code = "A" },
    { chip = "numbrman", code = "A" },
]
"#;

fn start_battle(match_toml: &str, seed: u32) -> Battle {
    let content = saito_match::testing::exe45_content();
    assert!(content.rules().flow.real_operation(), "exe45 must enable real_operation");
    let m = saito_match::file::parse(&content, match_toml).unwrap_or_else(|e| panic!("parse match: {e:?}"));
    let setup = m.round(&content, seed);
    Battle::new(setup, content)
}

fn step(b: &mut Battle, left: u16, right: u16) {
    let inputs = [PlayerTick::buttons(left), PlayerTick::buttons(right)];
    b.tick(&inputs, TickEvents::default());
}

fn advance_to_fight(b: &mut Battle) {
    for _ in 0..300 {
        assert_ne!(b.round.mode, mode::CUSTOM, "Real Operation must never enter mode::CUSTOM");
        if b.round.mode == mode::FIGHTING && b.real_op_hud[0].is_some() && b.gauge_for(0) > 0 {
            return;
        }
        step(b, 0, 0);
    }
    panic!("battle never entered active Real Operation fight (mode={})", b.round.mode);
}

#[test]
fn enters_real_operation_fighting_with_three_slots_and_gauge_rates() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);

    let hud0 = b.real_op_hud[0].expect("left RealOpHud");
    assert!(hud0.slots.iter().all(|s| s.is_some()), "all 3 bottom slots dealt");
    assert_eq!(hud0.cursor, 0);
    assert_eq!(hud0.deck_remaining, 30);
    assert!(!hud0.shuffling);
    assert!(!hud0.pa_mode);
    assert_eq!(hud0.stance, 0);

    // Wait until gauge passes 0x1500 (tier 1) and verify it keeps filling toward 0x4000.
    let mut reached_std = false;
    let mut reached_mega = false;
    for _ in 0..700 {
        step(&mut b, 0, 0);
        let g = b.gauge_for(0);
        if g >= 0x1500 {
            reached_std = true;
        }
        if g >= 0x2A00 {
            reached_mega = true;
            break;
        }
    }
    assert!(reached_std, "side 0 gauge must reach standard tier 0x1500");
    assert!(reached_mega, "side 0 gauge must reach mega tier 0x2A00");
}

#[test]
fn cursor_confirm_refill_shuffle_and_stances() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 11);
    advance_to_fight(&mut b);

    // Move cursor right -> 1, left -> 0, left -> wraps to 2.
    step(&mut b, keys::RIGHT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 1);
    step(&mut b, 0, 0);
    step(&mut b, keys::LEFT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 0);
    step(&mut b, 0, 0);
    step(&mut b, keys::LEFT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 2);
    step(&mut b, 0, 0);

    // Wait until side 0 gauge can afford up to a Mega chip (0x2A00: 215 + 448 = 663 ticks).
    for _ in 0..750 {
        if b.gauge_for(0) >= 0x2A00 {
            break;
        }
        step(&mut b, 0, 0);
    }
    let before_gauge = b.gauge_for(0);
    assert!(before_gauge >= 0x2A00);

    // Move cursor to a chip that deducts gauge cost (i.e. not a BR4J +0x16 bit-0 free chip)
    // if one is present, or verify deck refill & hand queueing unconditionally.
    let content = saito_match::testing::exe45_content();
    let hud_pre = b.real_op_hud[0].unwrap();
    let selected = hud_pre.slots[hud_pre.cursor as usize].unwrap();
    let is_free = matches!(
        content.defs.chip(selected).key.as_str(),
        "airshot" | "crakout" | "areagrab" | "barrier" | "atk-10"
    );

    // Confirm slot with A: decrements deck_remaining (30 -> 29), queues chip in hand,
    // and deducts gauge cost unless the chip is BR4J +0x16 bit-0 no-cost.
    step(&mut b, keys::A, 0);
    let after_confirm = b.real_op_hud[0].unwrap();
    assert_eq!(after_confirm.deck_remaining, 29, "confirming chip consumes one slot and refills");
    if is_free {
        assert!(b.gauge_for(0) >= before_gauge, "BR4J +0x16 bit-0 chip does not deduct gauge");
    } else {
        assert!(b.gauge_for(0) < before_gauge, "confirming paid chip deducts gauge cost");
    }
    step(&mut b, 0, 0);

    // Let AI execute the queued chip automatically within 120 ticks.
    for _ in 0..120 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.hands[0].remaining(), 0, "RockMan AI should automatically execute queued chip");

    // Wait for >= 0x1500 gauge and test 50-frame shuffle (B).
    for _ in 0..300 {
        if b.gauge_for(0) >= 0x1500 {
            break;
        }
        step(&mut b, 0, 0);
    }
    step(&mut b, keys::B, 0);
    assert!(b.real_op_hud[0].unwrap().shuffling, "B starts 50-frame shuffle");
    for _ in 0..55 {
        step(&mut b, 0, 0);
    }
    assert!(!b.real_op_hud[0].unwrap().shuffling, "shuffle completes after 50 frames");
    assert_eq!(b.real_op_hud[0].unwrap().deck_remaining, 29, "shuffle preserves deck count");

    // Test R attack stance toggle and L guard stance (shield + gauge cost).
    step(&mut b, keys::R, 0);
    assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
    step(&mut b, 0, 0);
    step(&mut b, keys::R, 0);
    assert_eq!(b.real_op_hud[0].unwrap().stance, 0);
    step(&mut b, 0, 0);

    // Ensure enough gauge for L guard (-0x0B00), then press L and verify stance clears after guard fires.
    for _ in 0..120 {
        if b.gauge_for(0) >= 0x1500 {
            break;
        }
        step(&mut b, 0, 0);
    }
    let pre_guard = b.gauge_for(0);
    step(&mut b, keys::L, 0);
    assert_eq!(b.real_op_hud[0].unwrap().stance, 2);
    let mut guard_drained = false;
    for _ in 0..60 {
        step(&mut b, 0, 0);
        if b.real_op_hud[0].unwrap().stance == 0 && b.gauge_for(0) < pre_guard {
            guard_drained = true;
            break;
        }
    }
    assert!(guard_drained, "L stance must execute guard and drain gauge");
}

#[test]
fn program_advance_list2_forms_lifeswrd_and_clears_gauge() {
    // 30-chip folder containing LifeSwrd ingredients (Sword + WideSwrd + LongSwrd), padded with
    // other standard chips; we inspect the live 3 visible slots and cycle to pick Sword -> WideSwrd -> LongSwrd!
    // Even simpler: use a legal folder with 3x each of 10 standard chips including Sword, WideSwrd, LongSwrd
    // and shuffle until all 3 appear in sequence, OR verify deterministic PA formation via SELECT + A.
    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);

    // Build a legal folder with 3x Sword, 3x WideSwrd, 3x LongSwrd, etc. so PA ingredients are abundant.
    let pa_toml = r#"
game = "exe45"
seed = 1

[[round]]

[left]
navi = "megaman"
folder = [
    { chip = "sword", code = "A" }, { chip = "sword", code = "A" }, { chip = "sword", code = "A" },
    { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" },
    { chip = "longswrd", code = "A" }, { chip = "longswrd", code = "A" }, { chip = "longswrd", code = "A" },
    { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" },
    { chip = "atk-10", code = "A" }, { chip = "atk-10", code = "A" }, { chip = "atk-10", code = "A" },
    { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" },
    { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" },
    { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" },
    { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" },
    { chip = "barrier", code = "A" }, { chip = "barrier", code = "A" }, { chip = "barrier", code = "A" },
]

[right]
navi = "megaman"
folder = [
    { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" },
    { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" },
    { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" },
    { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" },
    { chip = "sword", code = "A" }, { chip = "sword", code = "A" }, { chip = "sword", code = "A" },
    { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" },
    { chip = "longswrd", code = "A" }, { chip = "longswrd", code = "A" }, { chip = "longswrd", code = "A" },
    { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" },
    { chip = "barrier", code = "A" }, { chip = "barrier", code = "A" }, { chip = "barrier", code = "A" },
    { chip = "crakout", code = "A" }, { chip = "crakout", code = "A" }, { chip = "crakout", code = "A" },
]
"#;
    let content = saito_match::testing::exe45_content();
    let sword = content.defs.chip_by_key("sword").unwrap();
    let wideswrd = content.defs.chip_by_key("wideswrd").unwrap();
    let longswrd = content.defs.chip_by_key("longswrd").unwrap();
    let lifeswrd = content.defs.chip_by_key("lifesrd").unwrap();

    // Find a seed where Sword, WideSwrd, LongSwrd appear in the initial 3 slots (or within 1 draw).
    let mut formed = false;
    for seed in 1..200u32 {
        let mut battle = start_battle(pa_toml, seed);
        advance_to_fight(&mut battle);
        let slots = battle.real_op_hud[0].unwrap().slots;
        if slots.contains(&Some(sword)) && slots.contains(&Some(wideswrd)) && slots.contains(&Some(longswrd)) {
            for _ in 0..300 {
                if battle.gauge_for(0) >= 0x1500 {
                    break;
                }
                step(&mut battle, 0, 0);
            }
            // Enter PA mode via SELECT.
            step(&mut battle, keys::SELECT, 0);
            assert!(battle.real_op_hud[0].unwrap().pa_mode);
            step(&mut battle, 0, 0);

            // Pick Sword, WideSwrd, LongSwrd in order.
            for target in [sword, wideswrd, longswrd] {
                let hud = battle.real_op_hud[0].unwrap();
                let want_idx = hud.slots.iter().position(|&s| s == Some(target)).expect("ingredient present") as u8;
                let mut cur = hud.cursor;
                while cur != want_idx {
                    step(&mut battle, keys::RIGHT, 0);
                    step(&mut battle, 0, 0);
                    cur = battle.real_op_hud[0].unwrap().cursor;
                }
                step(&mut battle, keys::A, 0);
                step(&mut battle, 0, 0);
            }
            assert!(!battle.real_op_hud[0].unwrap().pa_mode, "PA completes and exits pa_mode");
            assert!(battle.gauge_for(0) < 0x0100, "completing PA zeroes gauge");
            let head = battle.hands[0].ids[battle.hands[0].cursor as usize];
            assert_eq!(head, Some(lifeswrd), "LifeSwrd queued into hand");
            formed = true;
            break;
        }
    }
    assert!(formed, "should form LifeSwrd PA cleanly");
    drop(b);
}

#[test]
fn rollback_snapshot_determinism() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 42);
    advance_to_fight(&mut b);
    for _ in 0..100 {
        step(&mut b, 0, 0);
    }

    let snapshot = b.clone();
    let script = |battle: &mut Battle| {
        for t in 0..180u32 {
            let l = match t {
                10 => keys::RIGHT,
                20 => keys::A,
                60 => keys::R,
                110 => keys::L,
                140 => keys::LEFT,
                _ => 0,
            };
            let r = if t == 40 { keys::A } else { 0 };
            step(battle, l, r);
        }
    };

    script(&mut b);
    let digest_a = b.digest();

    let mut replayed = snapshot;
    script(&mut replayed);
    let digest_b = replayed.digest();

    assert_eq!(digest_a, digest_b, "EXE4.5 Real Operation simulation must be rollback-deterministic");
}

#[test]
fn timebomb_metlger_bugfix_free_chips_and_formula_damage_work() {
    // Regression test for Astra review P1-1, P1-2, P1-4, P1-5:
    //   - TimeBomb (far_front_free), MetlGer1 (into_open_row), BugFix (navicust.fix_bugs)
    //     execute without Luau errors.
    //   - AirShot (BR4J +0x16 bit 0) requires threshold >= 0x1500 but deducts 0 gauge.
    //   - RollDS (formula damage) gets non-zero hand damage immediately when pushed.
    let folder_toml = r#"
game = "exe45"
seed = 5

[[round]]

[left]
navi = "megaman"
folder = [
    { chip = "timebomb", code = "A" }, { chip = "timebomb", code = "A" }, { chip = "timebomb", code = "A" },
    { chip = "metlger1", code = "A" }, { chip = "metlger1", code = "A" }, { chip = "metlger1", code = "A" },
    { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" },
    { chip = "bugfix", code = "A" },
    { chip = "roll-ds", code = "A" },
    { chip = "fullcust", code = "A" },
    { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" },
    { chip = "sword", code = "A" }, { chip = "sword", code = "A" }, { chip = "sword", code = "A" },
    { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" },
    { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" },
    { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" },
    { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" },
]

[right]
navi = "megaman"
folder = [
    { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" }, { chip = "cannon", code = "A" },
    { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" }, { chip = "airshot", code = "A" },
    { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" }, { chip = "vulcan1", code = "A" },
    { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" }, { chip = "minibomb", code = "A" },
    { chip = "sword", code = "A" }, { chip = "sword", code = "A" }, { chip = "sword", code = "A" },
    { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" }, { chip = "wideswrd", code = "A" },
    { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" }, { chip = "recov10", code = "A" },
    { chip = "barrier", code = "A" }, { chip = "barrier", code = "A" }, { chip = "barrier", code = "A" },
    { chip = "crakout", code = "A" }, { chip = "crakout", code = "A" }, { chip = "crakout", code = "A" },
    { chip = "panlgrab", code = "A" }, { chip = "panlgrab", code = "A" }, { chip = "panlgrab", code = "A" },
]
"#;
    let content = saito_match::testing::exe45_content();
    let airshot = content.defs.chip_by_key("airshot").unwrap();
    let rollds = content.defs.chip_by_key("roll-ds").unwrap();
    let timebomb = content.defs.chip_by_key("timebomb").unwrap();
    let metlger1 = content.defs.chip_by_key("metlger1").unwrap();
    let bugfix = content.defs.chip_by_key("bugfix").unwrap();

    // Find a seed whose opening hand contains AirShot so we deterministically verify 0-cost confirm,
    // and then play through TimeBomb, MetlGer1, BugFix, RollDS, and FullCust across 2000 ticks.
    let seed = (1..200u32)
        .find(|&s| {
            let mut probe = start_battle(folder_toml, s);
            advance_to_fight(&mut probe);
            let slots = probe.real_op_hud[0].unwrap().slots;
            slots.contains(&Some(airshot)) && (slots.contains(&Some(timebomb)) || slots.contains(&Some(metlger1)) || slots.contains(&Some(bugfix)))
        })
        .expect("seed with AirShot + regression chip in opening slots");

    let mut b = start_battle(folder_toml, seed);
    advance_to_fight(&mut b);

    let mut verified_free = false;
    let mut confirmed_count = 0u32;
    for t in 0..2000u32 {
        if b.is_battle_over() {
            break;
        }
        let hud = b.real_op_hud[0].unwrap();
        let g = b.gauge_for(0);
        if !hud.shuffling && g >= 0x1500 && t % 6 == 0 {
            if !verified_free
                && let Some(pos) = hud.slots.iter().position(|&s| s == Some(airshot))
                && hud.cursor as usize != pos
            {
                step(&mut b, keys::RIGHT, 0);
                continue;
            }
            let cur_chip = hud.slots[hud.cursor as usize];
            let need = match cur_chip {
                Some(c) if content.defs.chip(c).record.class == saito_battle::content::ChipClass::Mega => 0x2A00,
                Some(c) if content.defs.chip(c).record.class == saito_battle::content::ChipClass::Giga => 0x4000,
                _ => 0x1500,
            };
            if g >= need && b.hands[0].remaining() < 5 {
                let pre_g = g;
                step(&mut b, keys::A, 0);
                confirmed_count += 1;
                if cur_chip == Some(airshot) {
                    assert!(b.gauge_for(0) >= pre_g, "AirShot (+0x16 bit 0) must not deduct gauge");
                    verified_free = true;
                }
                if cur_chip == Some(rollds) && b.hands[0].remaining() > 0 {
                    let idx = b.hands[0].cursor as usize;
                    let dmg = b.hands[0].damage[idx];
                    assert!(dmg > 0, "RollDS formula damage must resolve > 0 immediately on push");
                }
                continue;
            }
            step(&mut b, keys::RIGHT, 0);
        } else {
            step(&mut b, 0, 0);
        }
    }
    assert!(verified_free, "should have confirmed AirShot with 0 gauge deduction");
    assert!(confirmed_count >= 5, "should have confirmed and executed multiple chips cleanly");
}

#[test]
fn chip_place_retry_fallback_never_leaks_moving_flag_or_freezes_ai() {
    // Regression test: when chip auto-battle positioning fails 5 times in a row (e.g. melee
    // Sword/WideSwrd while the opponent stands in the back column), the fallback wander move
    // must finish before force-firing the chip on the next idle tick (BR4J 0x080B8A26 -> 0x080B8A3A).
    // Firing on the same tick previously clobbered `EngineAction::Move` and permanently leaked
    // `f1::MOVING`, leaving both navis frozen unable to move or attack.
    use saito_battle::collision::f1;
    use saito_battle::kinds::player::{EngineAction, NaviAction};

    for seed in [1u32, 7, 13, 42] {
        let mut b = start_battle(STARTER_FOLDER_TOML, seed);
        advance_to_fight(&mut b);

        // Engage R attack stance on both sides and heavily spam chips, R, L, and B shuffles.
        step(&mut b, keys::R, keys::R);
        step(&mut b, 0, 0);

        let mut actions_seen = [0u32; 2];
        let mut prev_actions = [NaviAction::Idle; 2];

        for t in 0..5000u32 {
            if b.is_battle_over() {
                break;
            }
            let mut l = 0u16;
            let mut r = 0u16;
            if t % 80 == 10 {
                l |= keys::A;
            }
            if t % 110 == 25 {
                r |= keys::A;
            }
            if t % 290 == 40 {
                l |= keys::L;
            }
            if t % 370 == 50 {
                l |= keys::B;
            }
            if t % 430 == 60 {
                r |= keys::R;
            }
            step(&mut b, l, r);

            for side in 0..2u8 {
                let Some(p) = b.player(side) else { continue };
                let o = b.objects.get(p);
                let a = b.actors.get(o.actor.unwrap());
                let c = b.collision.get(o.collision.unwrap());
                if a.navi_action != NaviAction::Engine(EngineAction::Move) {
                    assert_eq!(
                        c.f1 & f1::MOVING,
                        0,
                        "seed={seed} tick={t} side={side}: f1::MOVING leaked while action={:?} panel={:?} fp={:?}",
                        a.navi_action,
                        o.panel,
                        o.future_panel,
                    );
                }
                if a.navi_action != prev_actions[side as usize] {
                    prev_actions[side as usize] = a.navi_action;
                    actions_seen[side as usize] += 1;
                }
            }
        }
        assert!(actions_seen[0] > 20 && actions_seen[1] > 20, "seed={seed}: both navis must stay active ({actions_seen:?})");
    }
}

#[test]
fn neutral_and_r_stance_step_one_orthogonal_panel_at_a_time_and_r_persists_across_chips() {
    // Verifies BR4J `Controller3DefaultAI` (0x08027F6C) and `Controller3AttackAI` (0x08028254):
    //   1. Neutral & R-attack movement steps strictly 1 orthogonal panel at a time (no boss-style
    //      diagonal/multi-panel teleports).
    //   2. R-attack stance fires Buster / Charged Shot (dealing damage) and persists across chip uses.
    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);

    // Move side 1 manually off row 2 by relocating its panel to (6, 3) and side 0 to (1, 1)
    // so side 0 must travel multiple panels to reach CannonAim (3, 3) in neutral stance.
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    {
        let o0 = b.objects.get_mut(p0);
        o0.panel = saito_battle::object::PanelPos { x: 1, y: 1 };
        o0.future_panel = o0.panel;
        let o1 = b.objects.get_mut(p1);
        o1.panel = saito_battle::object::PanelPos { x: 6, y: 3 };
        o1.future_panel = o1.panel;
    }

    let mut prev = [
        b.objects.get(p0).panel,
        b.objects.get(p1).panel,
    ];
    let mut steps_taken = [0u32; 2];

    // Run neutral stance for 240 ticks: both navis must walk 1 orthogonal panel at a time.
    for t in 0..240u32 {
        step(&mut b, 0, 0);
        for (idx, p) in [p0, p1].into_iter().enumerate() {
            let cur = b.objects.get(p).panel;
            if cur != prev[idx] {
                let manhattan = cur.x.abs_diff(prev[idx].x) + cur.y.abs_diff(prev[idx].y);
                assert_eq!(
                    manhattan, 1,
                    "tick={t} side={idx}: neutral AI jumped from {:?} to {:?} (manhattan={manhattan}, expected 1-panel step)",
                    prev[idx], cur
                );
                prev[idx] = cur;
                steps_taken[idx] += 1;
            }
        }
    }
    assert!(steps_taken[0] >= 2, "side 0 should walk multiple 1-panel steps toward CannonAim (took {})", steps_taken[0]);
    assert_eq!(
        b.objects.get(p0).panel.y,
        b.objects.get(p1).panel.y,
        "neutral AI should converge onto opponent's row"
    );

    // Toggle R Attack stance on side 0: must align 1 panel at a time and deal buster/charge damage.
    let hp1_before = b.objects.get(p1).hp;
    step(&mut b, keys::R, 0);
    assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
    for t in 0..300u32 {
        step(&mut b, 0, 0);
        for (idx, p) in [p0, p1].into_iter().enumerate() {
            let cur = b.objects.get(p).panel;
            if cur != prev[idx] {
                let manhattan = cur.x.abs_diff(prev[idx].x) + cur.y.abs_diff(prev[idx].y);
                assert_eq!(
                    manhattan, 1,
                    "R-stance tick={t} side={idx}: jumped from {:?} to {:?} (manhattan={manhattan})",
                    prev[idx], cur
                );
                prev[idx] = cur;
            }
        }
    }
    assert!(
        b.objects.get(p1).hp < hp1_before,
        "R-attack stance must deal buster/charged shot damage (before={hp1_before}, after={})",
        b.objects.get(p1).hp
    );

    // Wait for >= 0x2A00 gauge, confirm a chip with A, and verify R stance persists across chip use.
    for _ in 0..600 {
        if b.gauge_for(0) >= 0x2A00 {
            break;
        }
        step(&mut b, 0, 0);
    }
    step(&mut b, keys::A, 0);
    step(&mut b, 0, 0);
    for _ in 0..180 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.hands[0].remaining(), 0, "queued chip should finish executing");
    assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "R-attack stance should persist after chip use (BR4J 0x08028100)");
}
