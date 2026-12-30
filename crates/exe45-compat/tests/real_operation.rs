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
        if b.round.mode == mode::FIGHTING && b.real_op_hud[0].is_some() && b.round.battle_time > 0 {
            return;
        }
        step(b, b.tactics_auto_dismiss_keys(0).unwrap_or(0), b.tactics_auto_dismiss_keys(1).unwrap_or(0));
    }
    panic!("battle never entered active Real Operation fight (mode={})", b.round.mode);
}

#[test]
fn opening_waits_for_both_tactics_before_battle_start() {
    use saito_battle::tactics::TacticsPhase;
    use saito_content_api::{AssetKind, keys::local};

    fn banner(b: &Battle) -> Option<&str> {
        let id = b.banner_for(0)?;
        Some(local(b.content.assets.name(AssetKind::Banner, id.0).unwrap()))
    }

    let content = saito_match::testing::exe45_content();
    let mut m = saito_match::file::parse(&content, STARTER_FOLDER_TOML).unwrap();
    for round in 0u8..=3 {
        // Round zero is a single battle. The other cases start each round of a BO3.
        if round == 1 {
            m.rounds.resize(3, m.rounds[0].clone());
        }
        let mut setup = m.round(&content, 7);
        setup.score.round = round.saturating_sub(1);
        let mut b = Battle::new(setup, content.clone());
        let mut numbered = false;
        for _ in 0..300 {
            step(&mut b, 0, 0);
            if let Some(name) = banner(&b) {
                assert_eq!(name, "battle-number-start");
                assert_ne!(b.round.intro_bits & 2, 0, "both Navis must have appeared");
                assert_eq!(b.round.round, round);
                numbered = true;
            }
            if b.tactics.is_some() {
                break;
            }
        }
        assert_eq!(numbered, round != 0);
        let t = b.tactics.as_ref().expect("tactics open without directional input");
        for (side, st) in t.sides.iter().enumerate() {
            assert_eq!(st.mask, 3);
            assert_eq!(st.phase, TacticsPhase::Opening { to_target: true });
            assert_eq!(st.targets.first().copied(), b.player(side as u8 ^ 1));
        }

        // Leave the other player on Target until the first player's window has closed.
        let mut waiting_ticks = 0;
        let mut saw_distance = [false; 2];
        for _ in 0..180 {
            let Some(t) = &b.tactics else { break };
            assert!(b.paused);
            assert_eq!(banner(&b), None);
            assert_eq!(b.round.battle_time, 0);
            assert_eq!(b.real_op_tactics[0].target, None, "no partial commit");
            for (side, st) in t.sides.iter().enumerate() {
                saw_distance[side] |= st.phase == TacticsPhase::Distance;
            }
            if t.sides[0].phase == TacticsPhase::Waiting && waiting_ticks < 20 {
                assert_eq!(t.sides[1].phase, TacticsPhase::Target);
                waiting_ticks += 1;
            }
            let left = b.tactics_auto_dismiss_keys(0).unwrap_or(0);
            let right = if waiting_ticks == 20 { b.tactics_auto_dismiss_keys(1).unwrap_or(0) } else { 0 };
            step(&mut b, left, right);
        }
        assert_eq!(saw_distance, [true; 2]);
        assert_eq!(waiting_ticks, 20);
        assert!(b.tactics.is_none() && b.paused);
        assert_eq!(b.real_op_tactics[0].target, b.player(1));
        assert_eq!(b.real_op_tactics[1].target, b.player(0));
        step(&mut b, 0, 0);
        assert_eq!(banner(&b), Some("battle-start"));
        for _ in 0..100 {
            if !b.paused {
                break;
            }
            assert_eq!(b.round.battle_time, 0);
            assert_eq!(b.gauge_for(0), 0x1500);
            step(&mut b, 0, 0);
        }
        assert!(b.round.battle_time > 0);
        assert_eq!(banner(&b), None);
    }
}

#[test]
fn enters_real_operation_fighting_with_three_slots_and_gauge_rates() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);

    let hud0 = b.real_op_hud[0].expect("left RealOpHud");
    assert!(hud0.slots.iter().all(|s| s.is_some()), "all 3 bottom slots dealt");
    assert_eq!(hud0.cursor, 1);
    assert_eq!(hud0.deck_remaining, 30);
    assert!(!hud0.shuffling);
    assert!(!hud0.pa_mode);
    assert_eq!(hud0.stance, 0);

    assert!((0x1500..0x2A00).contains(&b.gauge_for(0)));
    b.sides[0].gauge = 0x1500 - 25;
    b.sides[1].gauge = 0x2A00 - 12;
    step(&mut b, 0, 0);
    assert_eq!([b.gauge_for(0), b.gauge_for(1)], [0x1500, 0x2A00]);
}

#[test]
fn operation_gauge_chimes_once_per_upward_change_on_the_owning_console() {
    use saito_battle::SoundCue;
    use saito_battle::content::SoundRole::{GaugeFull, GaugeMega, GaugeStandard};

    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    let cues = [GaugeStandard, GaugeMega, GaugeFull].map(|role| SoundCue::Effect(b.roles().sound(role)));
    let heard = |b: &Battle, side| b.sound_cues_for(side).iter().copied().filter(|c| cues.contains(c)).collect::<Vec<_>>();
    advance_to_fight(&mut b);
    assert!(heard(&b, 0).is_empty());
    // A FullCust already in the queue can resolve after spending the gauge.
    let mut jump = b.clone();
    let fullcust = jump.content.defs.chip_by_key("fullcust").unwrap();
    assert!(jump.hands[0].push_real_op(fullcust, 0, 0, 0));
    jump.sides[0].gauge = 0;
    for _ in 0..100 {
        step(&mut jump, 0, 0);
        if jump.gauge_for(0) == 0x4000 {
            break;
        }
        assert!(heard(&jump, 0).is_empty());
    }
    assert_eq!(jump.gauge_for(0), 0x4000);
    assert_eq!(heard(&jump, 0), [cues[2]]);
    for (i, mark) in [0x1500, 0x2A00, 0x4000].into_iter().enumerate() {
        b.sides[0].gauge = mark - 1;
        b.sides[1].gauge = 0x1500;
        let snapshot = b.clone();
        step(&mut b, 0, 0);
        assert_eq!(heard(&b, 0), [cues[i]]);
        assert!(heard(&b, 1).is_empty());
        let mut replay = snapshot;
        step(&mut replay, 0, 0);
        assert_eq!(heard(&replay, 0), [cues[i]]);
        step(&mut b, 0, 0);
        assert!(heard(&b, 0).is_empty());
    }
    // Charging past Mega and spending a bar in the same tick stays Standard.
    b.sides[0].gauge = 0x29FF;
    b.sides[1].gauge = 0x3FFF;
    step(&mut b, keys::B, 0);
    assert!(b.real_op_hud[0].unwrap().shuffling);
    assert!(heard(&b, 0).is_empty());
    assert_eq!(heard(&b, 1), [cues[2]]);
}

#[test]
fn cursor_confirm_refill_shuffle_and_stances() {
    let guarded = STARTER_FOLDER_TOML.replace("[left]", "[left]\naction_l = \"shield\"");
    let mut b = start_battle(&guarded, 11);
    advance_to_fight(&mut b);

    // Starts at center slot (1): move right -> 2, left -> 1, left -> 0, left -> wraps to 2.
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 1);
    step(&mut b, keys::RIGHT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 2);
    step(&mut b, 0, 0);
    step(&mut b, keys::LEFT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 1);
    step(&mut b, 0, 0);
    step(&mut b, keys::LEFT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 0);
    step(&mut b, 0, 0);
    step(&mut b, keys::LEFT, 0);
    assert_eq!(b.real_op_hud[0].unwrap().cursor, 2);
    step(&mut b, 0, 0);

    // Wait until side 0 can afford a Mega chip.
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

    // Ensure enough gauge for L guard (-0x0B00), then press L and verify guard executes,
    // drains gauge, and clears stance (BR4J 0x080284A8 -> 0x080284B6 runs on Idle).
    for _ in 0..120 {
        if b.gauge_for(0) >= 0x1500 {
            break;
        }
        step(&mut b, 0, 0);
    }
    let pre_guard = b.gauge_for(0);
    let mut guard_drained = false;
    for t in 0..60 {
        step(&mut b, if t == 0 { keys::L } else { 0 }, 0);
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
    //   2. Native slot 0 fires the buster continuously and persists across chips.
    let loadout = STARTER_FOLDER_TOML.replace("[left]", "[left]\naction_r = \"buster\"\naction_l = \"charge\"");
    let mut b = start_battle(&loadout, 7);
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

#[test]
fn emotion_window_and_full_synchro_are_disabled_while_counter_paralysis_works() {
    // Keep the counter test's firing lane clear even after a change of row.
    let mut b = open_field();
    assert!(!b.game_rules().emotion.enabled, "EXE4.5 disables Emotion Window / Full Synchro (BR4J 0x08045280, 0x08016EAA)");
    assert!(b.game_rules().counter_hits, "EXE4.5 retains Counter Hit 150-frame paralysis (BR4J 0x08013658)");

    let cannon = b.content.defs.chip_by_key("cannon").expect("cannon");
    let p1 = b.player(1).expect("side 1");
    let c1 = b.objects.get(p1).collision.expect("side 1 collision");

    // Open side 1's counter window and fire Cannon from side 0 so it lands as a Counter Hit.
    let initial_mood0 = b.stats[0].mood;
    b.sides[0].gauge = 0;
    b.hands[0].push_real_op(cannon, 40, 0, 0);
    let mut first_paralyze_timer = None;
    let mut before_hit = 0;
    for _ in 0..80 {
        if first_paralyze_timer.is_none() {
            b.collision.get_mut(c1).counter_timer = 10;
        }
        before_hit = b.gauge_for(0);
        step(&mut b, 0, 0);
        let t = b.collision.get(c1).status_timers[saito_battle::collision::timer::PARALYZE];
        if t > 0 {
            first_paralyze_timer = Some(t);
            break;
        }
    }
    assert!(
        matches!(first_paralyze_timer, Some(149..=150)),
        "Counter Hit must still apply full 150-frame paralysis (got {first_paralyze_timer:?})"
    );
    assert_eq!(b.gauge_for(0), before_hit + 0x19 + 0x2A00, "normal tick plus two Standard bars for the counter");
    assert_eq!(b.stats[0].mood, initial_mood0, "Counter Hit must not raise mood to Full Synchro in EXE4.5");
    assert!(b.game_rules().emotion.holdable().is_empty(), "EXE4.5 should have no holdable emotions");

    // Wait until side 1's paralysis & invulnerability clear so the next Cannon connects cleanly.
    let hp_before = b.objects.get(p1).hp;
    for _ in 0..240 {
        step(&mut b, 0, 0);
        let col = b.collision.get(c1);
        if col.status_timers[saito_battle::collision::timer::INVULNERABLE] == 0
            && col.status_timers[saito_battle::collision::timer::PARALYZE] == 0
        {
            break;
        }
    }
    b.hands[0].push_real_op(cannon, 40, 0, 0);
    for _ in 0..120 {
        step(&mut b, 0, 0);
        if b.objects.get(p1).hp < hp_before {
            break;
        }
    }
    assert_eq!(
        hp_before - b.objects.get(p1).hp,
        40,
        "post-counter Cannon must deal unboosted 40 damage (no Full Synchro 2x)"
    );
}

#[test]
fn searchman_scope_locks_on_a_and_powers_up_on_b_in_real_operation() {
    let run_serchman = |press_b: bool| -> (bool, u16, u8) {
        let mut b = start_battle(STARTER_FOLDER_TOML, 7);
        advance_to_fight(&mut b);
        let serchman = b.content.defs.chip_by_key("serchman").expect("serchman");
        let cannon = b.content.defs.chip_by_key("cannon").expect("cannon");
        let p1 = b.player(1).expect("side 1");
        let hp_before = b.objects.get(p1).hp;
        // Queue SearchMan on side 0; give side 1 a queued chip (while dimmed, side 1 won't use it)
        // so A+B's powered 5th shot (`chip_destruction`) destroys side 1's hand while A-only spares it.
        b.hands[0].push_real_op(serchman, 20, 0, 0);

        let scope_kind = b.content.defs.kind_by_key("serchman/scope").expect("serchman/scope kind");
        let mut locked_on_input_tick = false;
        let mut pulsed = false;
        let mut seeded_hand1 = false;
        for _ in 0..420 {
            if !seeded_hand1 && b.is_dimmed() {
                b.hands[1].push_real_op(cannon, 40, 0, 0);
                seeded_hand1 = true;
            }
            let p1_panel = b.objects.get(p1).panel;
            let scope_on_target = b.objects.in_order().find(|&r| {
                let o = b.objects.get(r);
                o.kind == scope_kind && o.action == 4 && o.panel == p1_panel
            });
            let sending_lock = !pulsed && scope_on_target.is_some();
            let left_keys = if sending_lock {
                pulsed = true;
                if press_b { keys::A | keys::B } else { keys::A }
            } else {
                0
            };
            step(&mut b, left_keys, 0);
            if sending_lock {
                locked_on_input_tick = b.objects.in_order().any(|r| {
                    let o = b.objects.get(r);
                    o.kind == scope_kind && o.action == 8
                });
            }
            if locked_on_input_tick && !b.is_dimmed() && b.objects.get(p1).hp < hp_before {
                break;
            }
        }
        (locked_on_input_tick, hp_before - b.objects.get(p1).hp, b.hands[1].remaining())
    };

    let (locked_a, dmg_a, hand_after_a) = run_serchman(false);
    let (locked_ab, dmg_ab, hand_after_ab) = run_serchman(true);
    assert!(locked_a, "pressing A during SearchMan dimming must lock the scope on the input tick");
    assert!(locked_ab, "pressing A+B during SearchMan dimming must lock the scope on the input tick");
    assert_eq!(dmg_a, 100, "A-locked SearchMan must deal 5 x 20 = 100 damage");
    assert_eq!(dmg_ab, 100, "A+B-locked SearchMan must deal 5 x 20 = 100 damage");
    assert_eq!(hand_after_a, 1, "A-only SearchMan must leave opponent's hand intact");
    assert_eq!(hand_after_ab, 0, "A+B SearchMan must trigger chip destruction on the 5th shot");

    // Holding LEFT during R-stance buster recovery must only shift the chip cursor, never walk MegaMan manually.
    let mut b_no_dir = start_battle(STARTER_FOLDER_TOML, 7);
    let mut b_hold_left = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b_no_dir);
    advance_to_fight(&mut b_hold_left);
    step(&mut b_no_dir, keys::R, 0);
    step(&mut b_hold_left, keys::R, 0);
    let p0_a = b_no_dir.player(0).expect("side 0");
    let p0_b = b_hold_left.player(0).expect("side 0");
    for _ in 0..40 {
        step(&mut b_no_dir, 0, 0);
        step(&mut b_hold_left, keys::LEFT, 0);
        assert_eq!(
            b_hold_left.objects.get(p0_b).panel,
            b_no_dir.objects.get(p0_a).panel,
            "holding LEFT during Real Operation buster recovery must not trigger manual movement"
        );
    }
}

#[test]
fn action_choices_swap_and_round_trip_all_six_bindings() {
    use saito_match::binary::{read_side, side_bytes};
    use saito_match::build::{Builds, Checked};
    use saito_match::file::{resolve_side, side_file};

    let content = saito_match::testing::exe45_content();
    let builds = Builds::of(&content, "exe45").unwrap();
    let mut side = builds.new_build(&content, "").unwrap();
    let bindings = |side: &saito_match::Side| {
        builds.choices_of(&content, side).into_iter()
            .map(|c| builds.preset_of(&content, side, &c.id).unwrap().id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(builds.choices_of(&content, &side).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["action_r", "action_l"]);
    assert_eq!(bindings(&side), ["charge", "buster"]);
    for (key, pick, expected) in [
        ("action_r", "buster", ["buster", "charge"]),
        ("action_l", "shield", ["buster", "shield"]),
        ("action_l", "buster", ["shield", "buster"]),
        ("action_l", "charge", ["shield", "charge"]),
        ("action_r", "charge", ["charge", "shield"]),
        ("action_l", "buster", ["charge", "buster"]),
    ] {
        builds.take_preset(&content, &mut side, key, pick).unwrap();
        assert_eq!(bindings(&side), expected);
        let mut errors = Vec::new();
        let restored = resolve_side(&content, "exe45", &side_file(&content, &side), "left", &mut errors).unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(bindings(&restored), expected);
        assert_eq!(read_side(&content, &side_bytes(&content, &restored)).unwrap(), side);
        assert!(Checked::of(&content, "exe45", &restored).ready());
    }
    let duplicate = STARTER_FOLDER_TOML.replace("[left]", "[left]\naction_l = \"charge\"");
    assert!(saito_match::file::parse(&content, &duplicate).is_err());
}

#[test]
fn shots_follow_each_sides_button_binding() {
    use saito_battle::collision::{f1, timer};
    let swapped = STARTER_FOLDER_TOML.replace("[right]", "[right]\naction_r = \"buster\"\naction_l = \"charge\"");
    for (key, expected) in [(keys::R, [30, 3]), (keys::L, [3, 30])] {
        let mut b = start_battle(&swapped, 7);
        advance_to_fight(&mut b);
        let targets = [b.player(1).unwrap(), b.player(0).unwrap()];
        for p in targets {
            let c = b.objects.get(p).collision.unwrap();
            b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
            b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 400;
        }
        let hp = targets.map(|p| b.objects.get(p).hp);
        let mut damage = [0; 2];
        step(&mut b, key, key);
        for _ in 0..300 {
            step(&mut b, 0, 0);
            for i in 0..2 {
                if damage[i] == 0 {
                    damage[i] = hp[i] - b.objects.get(targets[i]).hp;
                }
            }
        }
        assert_eq!(damage, expected);
    }
}

#[test]
fn link_builds_enforce_each_navis_buster_up_limit_before_battle() {
    use saito_battle::rules::Fact;
    use saito_content_api::Value;
    use saito_match::binary::{read_side, side_bytes};
    use saito_match::build::{Builds, Checked};
    use saito_match::ruleset::Rulesets;

    let content = saito_match::testing::exe45_content();
    let builds = Builds::of(&content, "exe45").unwrap();
    let rules = Rulesets::of(&content, "exe45").unwrap();
    for (name, maximum) in [("roll", 1), ("megaman", 2), ("gutsman", 4)] {
        let mut side = builds.new_build(&content, "").unwrap();
        builds.set_navi(&content, &mut side, content.defs.navi_by_key(name).unwrap()).unwrap();
        for (field, limit) in [("buster_attack", maximum), ("buster_rapid", 0), ("buster_charge", 0)] {
            for (value, legal) in [(0, true), (limit, true), (limit + 1, false), (254, false), (255, field == "buster_attack")] {
                let mut sent = side.clone();
                sent.set_fact(&content, field, &[Fact::Value(Value::Int(value))]).unwrap();
                let peer = read_side(&content, &side_bytes(&content, &sent)).unwrap();
                assert_eq!(peer, sent);
                let checked = Checked::under(&content, "exe45", &peer, &rules, rules.first());
                assert_eq!(checked.ready(), legal, "{name} {field}={value}");
            }
        }
    }
}

#[test]
fn rockman_growth_changes_hit_damage_but_not_the_controller_charge_gate() {
    for (hp, upgrades) in [(100, 0), (800, 1), (1000, 2)] {
        let setup = STARTER_FOLDER_TOML.replace("[left]", &format!("[left]\nhp = {hp}\nbuster_attack = {upgrades}"));
        for (key, scale) in [(keys::L, 1), (keys::R, 10)] {
            let mut b = start_battle(&setup, 7);
            advance_to_fight(&mut b);
            assert_eq!(b.objects.get(b.player(0).unwrap()).hp, hp);
            let target = b.player(1).unwrap();
            let before = b.objects.get(target).hp;
            assert_eq!(before, 1000);
            step(&mut b, key, 0);
            let hit = (1..=180).find(|_| {
                step(&mut b, 0, 0);
                b.objects.get(target).hp < before
            }).expect("shot must connect");
            assert_eq!(before - b.objects.get(target).hp, (upgrades + 1) * scale);
            assert_eq!(hit >= 60, key == keys::R);
        }
    }
}

#[test]
fn stance_pulse_tracks_battle_time_for_both_viewers() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);
    let left = b.player(0).unwrap();
    let right = b.player(1).unwrap();
    let blue = [4, 8, 12, 16, 20, 24, 28, 31, 31, 28, 24, 20, 16, 12, 8, 4];
    // BR4J 0x0801469C (`ApplyController3StancePulse`) runs BEFORE 0x080146CA (`Controller3Idle` ->
    // `UpdateController3Requests`), so stance pulses begin on the frame after the press and stop
    // on the frame after the cancel is consumed on Idle.
    let mut r_active = false;
    let mut l_active = false;
    for frame in 0..60 {
        let r = if frame == 0 || frame == 22 { keys::R } else { 0 };
        let l = if frame == 5 || frame == 32 { keys::L } else { 0 };
        let expect_r = r_active;
        let expect_l = l_active;
        step(&mut b, r, l);
        let pulse = blue[b.round.battle_time as usize & 15] << 10;
        for viewer in 0..=1 {
            assert_eq!(b.look_for(left, viewer).color_shader, if expect_r { pulse } else { 0 }, "R frame {frame}");
            assert_eq!(b.look_for(right, viewer).color_shader, if expect_l { pulse } else { 0 }, "L frame {frame}");
        }
        r_active = b.real_op_hud[0].unwrap().stance == 1;
        l_active = b.real_op_hud[1].unwrap().stance == 2;
    }
    assert!(!r_active, "R stance must have cancelled");
    assert!(!l_active, "L stance must have cancelled");
}

#[test]
fn stance_pulse_yields_to_status_and_stops_on_pa_entry() {
    use saito_battle::collision::{f1, timer};

    let mut b = start_battle(STARTER_FOLDER_TOML, 11);
    advance_to_fight(&mut b);
    let p = b.player(0).unwrap();
    let c = b.objects.get(p).collision.unwrap();
    step(&mut b, keys::R, 0);
    for (flag, index) in [(f1::CONFUSED, timer::CONFUSE), (f1::BLIND, timer::BLIND)] {
        b.collision.get_mut(c).f1 |= flag;
        b.collision.get_mut(c).status_timers[index] = 3;
        step(&mut b, 0, 0);
        assert_eq!(b.look_for(p, 0).color_shader, 0);
        for _ in 0..4 {
            step(&mut b, 0, 0);
        }
        assert_ne!(b.look_for(p, 0).color_shader, 0);
    }
    let mut paralyzed = b.clone();
    paralyzed.collision.get_mut(c).f1 |= f1::PARALYZED;
    paralyzed.collision.get_mut(c).status_timers[timer::PARALYZE] = 10;
    for _ in 0..4 {
        step(&mut paralyzed, 0, 0);
        let yellow = if paralyzed.round.battle_time & 2 != 0 { 0x03FF } else { 0 };
        assert_eq!(paralyzed.look_for(p, 0).color_shader, yellow);
    }
    for _ in 0..120 {
        if b.gauge_for(0) >= 0x1500 {
            break;
        }
        step(&mut b, 0, 0);
    }
    let gold = [
        0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30,
        30, 28, 26, 24, 22, 20, 18, 16, 14, 12, 10, 8, 6, 4, 2, 0,
    ];
    step(&mut b, keys::SELECT, 0);
    assert!(b.real_op_hud[0].unwrap().pa_mode);
    // BR4J 0x0801113A runs at 0x080146AC (before 0x080146CA `Controller3Idle` consumes `REQ_PA`),
    // so PA gold pulsing begins on the next frame and overrides stance pulse and paralysis blink.
    step(&mut b, 0, 0);
    for tick in 0..32u32 {
        if tick == 10 {
            b.collision.get_mut(c).f1 |= f1::PARALYZED;
            b.collision.get_mut(c).status_timers[timer::PARALYZE] = 6;
        }
        let v = gold[b.round.battle_time as usize & 31] as u16;
        let expected = v | (v << 5);
        for viewer in 0..=1 {
            assert_eq!(b.look_for(p, viewer).color_shader, expected, "PA gold tick {tick} viewer {viewer}");
        }
        step(&mut b, 0, 0);
    }
    // Wait out the 180-tick PA timeout and confirm the gold shader clears.
    for _ in 0..180 {
        if !b.real_op_hud[0].unwrap().pa_mode {
            break;
        }
        step(&mut b, 0, 0);
    }
    assert!(!b.real_op_hud[0].unwrap().pa_mode);
    assert_eq!(b.look_for(p, 0).color_shader, 0);
}

#[test]
fn tactics_up_down_pauses_battle_costs_zero_gauge_and_respects_gates() {
    use saito_battle::battle::fight;
    use saito_battle::tactics::TacticsPhase;

    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);

    // 1. LEFT | RIGHT cancels UP/DOWN tactics opening (BR4J 0x0800834C).
    step(&mut b, keys::UP | keys::LEFT, 0);
    assert_eq!(b.fight.state, fight::FIGHTING, "UP+LEFT must not open Tactics");
    assert!(b.tactics.is_none());
    step(&mut b, 0, 0);
    step(&mut b, keys::DOWN | keys::RIGHT, 0);
    assert_eq!(b.fight.state, fight::FIGHTING, "DOWN+RIGHT must not open Tactics");
    assert!(b.tactics.is_none());
    step(&mut b, 0, 0);

    // 2. PA mode blocks Tactics opening (BR4J 0x08008304 op-state +0x50 != 0).
    for _ in 0..250 {
        if b.gauge_for(0) >= 0x1500 {
            break;
        }
        step(&mut b, 0, 0);
    }
    step(&mut b, keys::SELECT, 0);
    assert!(b.real_op_hud[0].unwrap().pa_mode);
    step(&mut b, 0, 0);
    step(&mut b, keys::UP, 0);
    assert_eq!(b.fight.state, fight::FIGHTING, "PA mode must block Tactics open");
    assert!(b.tactics.is_none());

    // Wait for PA mode to time out (180 ticks).
    for _ in 0..190 {
        step(&mut b, 0, 0);
    }
    assert!(!b.real_op_hud[0].unwrap().pa_mode);

    // 3. Dimmed state blocks Tactics opening (BR4J 0x08007E7C != 0).
    let roll = b.content.defs.chip_by_key("roll").unwrap();
    b.hands[0].push_real_op(roll, 20, 0, 0);
    for _ in 0..80 {
        if b.is_dimmed() {
            break;
        }
        step(&mut b, 0, 0);
    }
    assert!(b.is_dimmed());
    step(&mut b, keys::DOWN, 0);
    assert_eq!(b.fight.state, fight::FIGHTING, "dimming must block Tactics open");
    assert!(b.tactics.is_none());
    for _ in 0..500 {
        if !b.is_dimmed() {
            break;
        }
        step(&mut b, 0, 0);
    }
    assert!(!b.is_dimmed());

    // 4. Clean UP opens Target selection, pauses battle, and costs 0 gauge.
    let gauge_before = b.gauge_for(0);
    step(&mut b, keys::UP, 0);
    assert_eq!(b.fight.state, fight::TACTICS);
    assert!(b.paused, "Tactics must pause the battle (BR4J 0x0800764A)");
    let gauge_at_open = b.gauge_for(0);
    let time_at_open = b.round.battle_time;
    assert!(gauge_at_open >= gauge_before, "Tactics must cost 0 gauge");
    let t = b.tactics.as_ref().expect("tactics state active");
    assert!(matches!(t.sides[0].phase, TacticsPhase::Opening { to_target: true }));
    assert_eq!(t.sides[1].phase, TacticsPhase::PromptOpening);

    // Advance 6 frames so side 1's OpponentPrompt chatbox opens, then B closes it over 6 frames.
    for _ in 0..6 {
        step(&mut b, 0, 0);
    }
    assert!(matches!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::OpponentPrompt { choice: 0 }));
    for i in 0..10 {
        step(&mut b, 0, if i == 1 { keys::B } else { 0 });
    }
    assert_eq!(b.round.battle_time, time_at_open, "battle_time stays frozen in Tactics");
    assert_eq!(b.gauge_for(0), gauge_at_open, "gauge stays frozen in Tactics");
    assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
    assert_eq!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::Waiting);

    // B cancels Target -> 8-frame collapse -> unpauses and returns to FIGHTING.
    step(&mut b, keys::B, 0);
    for _ in 0..12 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.fight.state, fight::FIGHTING);
    assert!(!b.paused);
    assert!(b.tactics.is_none());
}

#[test]
fn tactics_distance_selection_cycles_and_drives_ai_formation() {
    use saito_battle::battle::fight;
    use saito_battle::tactics::TacticsPhase;

    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b);
    assert_eq!(b.real_op_tactics[0].distance, 3, "default distance is 3 (BR4J 0x08024A8A)");

    // Open Distance selection with DOWN; side 1 waits through PromptOpening then declines with B.
    step(&mut b, keys::DOWN, 0);
    assert_eq!(b.fight.state, fight::TACTICS);
    for _ in 0..6 {
        step(&mut b, 0, 0);
    }
    for i in 0..10 {
        step(&mut b, 0, if i == 1 { keys::B } else { 0 });
    }
    assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Distance);
    assert_eq!(b.tactics.as_ref().unwrap().sides[0].distance, 3);

    // Realistic 4-frame human tap must move EXACTLY 1 step (never 2; BR4J reads `eJoypad.repeat` alone).
    // LEFT increments 3 -> 4 -> 5 -> 1 (BR4J 0x08021230).
    for expected in [4u8, 5, 1] {
        for _ in 0..4 {
            step(&mut b, keys::LEFT, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].distance, expected);
        step(&mut b, 0, 0);
    }
    // RIGHT decrements 1 -> 5 -> 4 -> 3 -> 2 -> 1 (BR4J 0x08021246).
    for expected in [5u8, 4, 3, 2, 1] {
        for _ in 0..4 {
            step(&mut b, keys::RIGHT, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].distance, expected);
        step(&mut b, 0, 0);
    }

    // Confirm distance = 1 with A -> collapse -> commits and unpauses.
    step(&mut b, keys::A, 0);
    for _ in 0..12 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.fight.state, fight::FIGHTING);
    assert_eq!(b.real_op_tactics[0].distance, 1);

    // Place side 0 at (1, 2) and side 1 at (4, 2). With distance = 1, CannonAim aims at (3, 2)
    // (front-most column on side 0). Verify side 0 walks forward to x == 3!
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    {
        let o0 = b.objects.get_mut(p0);
        o0.panel = saito_battle::object::PanelPos { x: 1, y: 2 };
        o0.future_panel = o0.panel;
        let o1 = b.objects.get_mut(p1);
        o1.panel = saito_battle::object::PanelPos { x: 4, y: 2 };
        o1.future_panel = o1.panel;
    }
    let mut reached_front = false;
    for _ in 0..180 {
        step(&mut b, 0, 0);
        if b.objects.get(p0).panel.x == 3 {
            reached_front = true;
            break;
        }
    }
    assert!(reached_front, "distance=1 must drive side 0 to front column x=3");

    // Now change distance to 5 (back column x=1): verify side 0 walks back to x == 1!
    step(&mut b, keys::DOWN, 0);
    for _ in 0..6 {
        step(&mut b, 0, 0);
    }
    for i in 0..10 {
        step(&mut b, 0, if i == 1 { keys::B } else { 0 });
    }
    for _ in 0..4 {
        step(&mut b, keys::RIGHT, 0); // 1 -> 5
    }
    step(&mut b, 0, 0);
    assert_eq!(b.tactics.as_ref().unwrap().sides[0].distance, 5);
    step(&mut b, keys::A, 0);
    for _ in 0..12 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.real_op_tactics[0].distance, 5);
    let mut reached_back = false;
    for _ in 0..200 {
        step(&mut b, 0, 0);
        if b.objects.get(p0).panel.x == 1 {
            reached_back = true;
            break;
        }
    }
    assert!(reached_back, "distance=5 must drive side 0 back to column x=1");
}

#[test]
fn tactics_can_select_either_of_the_two_starting_boulders() {
    let desc = STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-25\"");
    let mut b = start_battle(&desc, 7);
    advance_to_fight(&mut b);
    let enemy = b.player(1).unwrap();
    let rocks = [6, 7].map(|i| b.field.objects.slots[i].unwrap());
    for side in 0..2 {
        let list = saito_battle::tactics::collect_targets(&b, side);
        assert_eq!(list, [b.player(1 - side).unwrap(), rocks[0], rocks[1]]);
    }
    step(&mut b, keys::UP, 0);
    for _ in 0..6 {
        step(&mut b, 0, 0);
    }
    for i in 0..10 {
        step(&mut b, 0, if i == 1 { keys::B } else { 0 });
    }
    assert_eq!(b.tactics.as_ref().unwrap().sides[0].targets, [enemy, rocks[0], rocks[1]]);
    for rock in rocks {
        for _ in 0..4 {
            step(&mut b, keys::DOWN, 0);
        }
        step(&mut b, 0, 0);
        assert_eq!(b.tactics_highlighted_target(0).map(|(r, _)| r), Some(rock));
    }
    step(&mut b, keys::A, 0);
    for _ in 0..12 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.real_op_tactics[0].target, Some(rocks[1]));
    b.objects.get_mut(rocks[1]).hp = 0;
    step(&mut b, 0, 0);
    assert_eq!(b.real_op_tactics[0].target, None);
    assert_eq!(saito_battle::tactics::collect_targets(&b, 0), [enemy, rocks[0]]);
}

#[test]
fn tactics_target_selection_lists_obstacles_and_falls_back_when_destroyed() {
    use saito_battle::battle::fight;
    use saito_battle::tactics::TacticsPhase;

    // RockCube needs a solid, empty panel immediately in front of side 1.
    let desc = STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    let mut b = start_battle(&desc, 7);
    advance_to_fight(&mut b);

    // Use RockCube chip on side 1 so a live obstacle exists in `field.objects.slots`.
    let rockcube = b.content.defs.chip_by_key("rockcube").expect("rockcube chip");
    b.hands[1].push_real_op(rockcube, 0, 0, 0);
    let mut cube_ref = None;
    for _ in 0..240 {
        step(&mut b, 0, 0);
        if !b.is_dimmed()
            && let Some(r) = b.field.objects.slots.iter().flatten().copied().find(|&r| saito_battle::tactics::is_valid_target(&b, 0, r))
        {
            cube_ref = Some(r);
            break;
        }
    }
    let cube = cube_ref.expect("side 1 should spawn a RockCube obstacle");
    let enemy_navi = b.player(1).unwrap();

    // Open Target selection with UP; both opposing Navi and RockCube must appear.
    step(&mut b, keys::UP, 0);
    for _ in 0..6 {
        step(&mut b, 0, 0);
    }
    for i in 0..10 {
        step(&mut b, 0, if i == 1 { keys::B } else { 0 });
    }
    let st = &b.tactics.as_ref().unwrap().sides[0];
    assert_eq!(st.phase, TacticsPhase::Target);
    assert!(st.targets.len() >= 2, "targets must include enemy Navi and RockCube: {:?}", st.targets);
    assert_eq!(st.targets[0], enemy_navi);
    assert!(st.targets.contains(&cube));

    // Move cursor to RockCube and confirm with A.
    let cube_idx = st.targets.iter().position(|&r| r == cube).unwrap() as u8;
    while b.tactics.as_ref().unwrap().sides[0].target_cursor != cube_idx {
        for _ in 0..4 {
            step(&mut b, keys::DOWN, 0);
        }
        step(&mut b, 0, 0);
    }
    assert_eq!(b.tactics_highlighted_target(0).map(|(r, _)| r), Some(cube));
    step(&mut b, keys::A, 0);
    for _ in 0..12 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.fight.state, fight::FIGHTING);
    assert_eq!(b.real_op_tactics[0].target, Some(cube));

    // Destroy the RockCube (HP -> 0); ValidateOpTargets must clear target back to None.
    b.objects.get_mut(cube).hp = 0;
    step(&mut b, 0, 0);
    assert_eq!(b.real_op_tactics[0].target, None, "destroyed obstacle target must fall back to None (enemy Navi)");
}

#[test]
fn tactics_chip_info_run_message_two_player_chain_and_rollback_determinism() {
    use saito_battle::battle::fight;
    use saito_battle::tactics::TacticsPhase;

    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    // Let the game handle L for this RunMessage sequence. Saito matches normally suppress it.
    b.setup.host_keys.run = false;
    advance_to_fight(&mut b);

    // Snapshot right before opening Tactics to test rollback determinism across the entire flow.
    let snapshot = b.clone();

    let run_tactics_sequence = |b: &mut Battle| {
        // Side 0 presses UP (Target); side 1 gets PromptOpening -> OpponentPrompt.
        step(b, keys::UP, 0);
        assert_eq!(b.fight.state, fight::TACTICS);
        for _ in 0..6 {
            step(b, 0, 0);
        }
        assert!(matches!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::OpponentPrompt { choice: 0 }));

        // Side 1 chooses YES (A) on OpponentPrompt -> PromptClosing -> chained Target -> Distance (mask = 3).
        step(b, 0, keys::A);
        for _ in 0..16 {
            step(b, 0, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
        assert_eq!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::Target);

        // Side 1 tries B on chained Target -> refused (stays in Target, BR4J 0x080201C2).
        step(b, 0, keys::B);
        assert_eq!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::Target);
        step(b, 0, 0);

        // Side 0 presses R -> ChipInfo viewer (opens on center slot 1), cycles RIGHT to slot 2, exits with R.
        step(b, keys::R, 0);
        assert!(matches!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::ChipInfo { slot: 1, return_to_target: true }));
        step(b, 0, 0);
        for _ in 0..4 {
            step(b, keys::RIGHT, 0);
        }
        assert!(matches!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::ChipInfo { slot: 2, return_to_target: true }));
        step(b, 0, 0);
        step(b, keys::R, 0);
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
        assert_eq!(b.tactics_highlighted_target(0), Some((b.player(1).unwrap(), 0)));
        step(b, 0, 0);

        // Side 0 presses L to open RunMessage, then taps A to dismiss it back to Target.
        step(b, keys::L, 0);
        assert!(matches!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::RunMessage { return_to_target: true }));
        for i in 0..80 {
            if b.tactics.as_ref().unwrap().sides[0].phase == TacticsPhase::Target {
                break;
            }
            step(b, if i % 4 == 1 { keys::A } else { 0 }, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
        assert_eq!(b.tactics_highlighted_target(0), Some((b.player(1).unwrap(), 0)));

        // Side 0 confirms Target (A) -> enters Waiting; battle stays in TACTICS until side 1 finishes.
        step(b, keys::A, 0);
        for _ in 0..10 {
            step(b, 0, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Waiting);
        assert_eq!(b.fight.state, fight::TACTICS);

        // Side 1 confirms Target (A) -> chains to Distance!
        step(b, 0, keys::A);
        for _ in 0..20 {
            step(b, 0, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::Distance);

        // Side 1 presses B on chained Distance -> re-opens Target!
        step(b, 0, keys::B);
        for _ in 0..20 {
            step(b, 0, 0);
        }
        assert_eq!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::Target);

        // Side 1 confirms Target -> Distance -> LEFT (dist 4) -> A -> syncs & resumes combat!
        step(b, 0, keys::A);
        for _ in 0..20 {
            step(b, 0, 0);
        }
        for _ in 0..4 {
            step(b, 0, keys::LEFT);
        }
        step(b, 0, 0);
        step(b, 0, keys::A);
        for _ in 0..12 {
            step(b, 0, 0);
        }
        assert_eq!(b.fight.state, fight::FIGHTING);
        assert!(!b.paused);
        assert!(b.tactics.is_none());
        assert_eq!(b.real_op_tactics[1].distance, 4);
    };

    run_tactics_sequence(&mut b);
    let digest_a = b.digest();

    let mut replayed = snapshot;
    run_tactics_sequence(&mut replayed);
    let digest_b = replayed.digest();

    assert_eq!(digest_a, digest_b, "Tactics screen must be 100% rollback-deterministic");
}

#[test]
fn tactics_respects_custom_screen_limit_and_auto_dismisses_all_phases() {
    use saito_battle::battle::fight;
    use saito_battle::tactics::TacticsPhase;

    // 1. Timed Link Battle: stalling OpponentPrompt or sub-menu hits `custom_screen_limit` deterministically.
    let mut b = start_battle(STARTER_FOLDER_TOML, 7);
    b.setup.custom_screen_limit = Some(30);
    advance_to_fight(&mut b);

    step(&mut b, keys::UP, 0);
    assert_eq!(b.fight.state, fight::TACTICS);
    assert_eq!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::PromptOpening);
    for _ in 0..6 {
        step(&mut b, 0, 0);
    }
    assert!(matches!(b.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::OpponentPrompt { .. }));

    // Neither player sends any input: both sides must time out and return to FIGHTING.
    for _ in 0..60 {
        if b.fight.state == fight::FIGHTING {
            break;
        }
        step(&mut b, 0, 0);
    }
    assert_eq!(b.fight.state, fight::FIGHTING, "custom_screen_limit must break out of stalled Tactics");
    assert!(!b.paused);
    assert!(b.tactics.is_none());

    // 2. Practice auto-dismiss: even if side 1 entered chained Target->Distance + ChipInfo and disconnected,
    // `tactics_auto_dismiss_keys` cleanly exits every phase back to FIGHTING.
    let mut b2 = start_battle(STARTER_FOLDER_TOML, 7);
    advance_to_fight(&mut b2);
    step(&mut b2, keys::UP, 0);
    for _ in 0..6 {
        step(&mut b2, 0, 0);
    }
    step(&mut b2, 0, keys::A); // Side 1 accepts OpponentPrompt -> PromptClosing -> chained Target->Distance
    for _ in 0..16 {
        step(&mut b2, 0, 0);
    }
    step(&mut b2, keys::A, keys::R); // Side 0 finishes -> Waiting; side 1 opens ChipInfo!
    for _ in 0..10 {
        step(&mut b2, 0, 0);
    }
    assert_eq!(b2.tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Waiting);
    assert!(matches!(b2.tactics.as_ref().unwrap().sides[1].phase, TacticsPhase::ChipInfo { .. }));

    for _ in 0..80 {
        if b2.fight.state == fight::FIGHTING {
            break;
        }
        let r_keys = b2.tactics_auto_dismiss_keys(1).unwrap_or(0);
        step(&mut b2, 0, r_keys);
    }
    assert_eq!(b2.fight.state, fight::FIGHTING, "auto-dismiss must cleanly exit ChipInfo -> Target -> Distance -> Waiting");
    assert!(!b2.paused);
}

#[test]
fn plus_chips_affect_only_the_next_chip_executed_on_the_same_side() {
    for (plus, next, extra) in [
        ("atk-10", "cannon", 10),
        ("atk-30", "cannon", 30),
        ("atk-10", "roll", 10),
        ("navi-20", "roll", 20),
        ("navi-20", "cannon", 0),
        ("atk-10", "areagrab", 0),
    ] {
        let mut b = start_battle(STARTER_FOLDER_TOML, 7);
        advance_to_fight(&mut b);
        let actor = b.player_actor(0).unwrap();
        let other = b.player(1).unwrap();
        let target = b.content.defs.chip_by_key(next).unwrap();
        // Both chips can be queued before the plus action runs.
        for key in [plus, next] {
            let chip = b.content.defs.chip_by_key(key).unwrap();
            assert!(b.hands[0].push_real_op(chip, b.content.chip(chip).damage, 0, 0));
        }
        let hp = b.objects.get(other).hp;
        let mut seen = false;
        for _ in 0..180 {
            step(&mut b, 0, 0);
            let attack = &b.actors.get(actor).attack;
            if attack.chip == Some(target) {
                assert_eq!(attack.extra, extra, "{plus} -> {next}");
                seen = true;
                break;
            }
        }
        assert!(seen, "{plus} -> {next} never fired");
        if next == "cannon" {
            for _ in 0..60 {
                step(&mut b, 0, 0);
                if b.objects.get(other).hp < hp {
                    break;
                }
            }
            assert_eq!(hp - b.objects.get(other).hp, 40 + extra, "{plus} -> {next}");
        }
        assert_eq!((b.sides[0].special_attack_bonus, b.sides[0].special_navi_bonus), (0, 0));
    }
}

#[test]
fn starter_folder_can_form_giga_cannon_without_spending_atk_plus_as_a_boost() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 739);
    advance_to_fight(&mut b);
    let cannon = b.content.defs.chip_by_key("cannon").unwrap();
    let plus = b.content.defs.chip_by_key("atk-10").unwrap();
    let result = b.content.defs.chip_by_key("gigacan1").unwrap();
    assert_eq!(b.real_op_hud[0].unwrap().slots, [Some(cannon), Some(cannon), Some(plus)]);
    for key in [keys::SELECT, keys::RIGHT, keys::A, keys::RIGHT, keys::A, keys::RIGHT, keys::A] {
        step(&mut b, key, 0);
        step(&mut b, 0, 0);
    }
    assert!(!b.real_op_hud[0].unwrap().pa_mode);
    assert!(b.gauge_for(0) < 0x100);
    assert_eq!(b.real_op_hud[0].unwrap().deck_remaining, 26);
    let actor = b.player_actor(0).unwrap();
    for _ in 0..120 {
        let attack = &b.actors.get(actor).attack;
        if attack.chip == Some(result) {
            assert_eq!((attack.damage, attack.extra), (300, 0));
            return;
        }
        step(&mut b, 0, 0);
    }
    panic!("Giga Cannon 1 did not fire");
}

#[test]
fn five_nonmatching_pa_chips_stay_until_timeout() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 739);
    advance_to_fight(&mut b);
    step(&mut b, keys::SELECT, 0);
    for _ in 0..5 {
        step(&mut b, 0, 0);
        step(&mut b, keys::A, 0);
    }
    let hud = b.real_op_hud[0].unwrap();
    assert_eq!(hud.pa_count, 5);
    assert_eq!(hud.deck_remaining, 25);
    // The confirm frame runs the first idle tick.
    for _ in 0..178 {
        step(&mut b, 0, 0);
    }
    assert!(b.real_op_hud[0].unwrap().pa_mode);
    step(&mut b, 0, 0);
    assert!(!b.real_op_hud[0].unwrap().pa_mode);
    assert_eq!(b.gauge_for(0), 0);
}

#[test]
fn consecutive_boosts_replace_each_other_and_previews_do_not_consume_them() {
    use saito_battle::kinds::player::next_chip_bonus;
    let mut b = start_battle(STARTER_FOLDER_TOML, 739);
    advance_to_fight(&mut b);
    // Normal A on the starter folder's third slot (right of starting center slot 1) activates Atk+10.
    step(&mut b, keys::RIGHT, 0);
    step(&mut b, keys::A, 0);
    for _ in 0..60 {
        if b.sides[0].special_attack_bonus != 0 {
            break;
        }
        step(&mut b, 0, 0);
    }
    assert_eq!(b.sides[0].special_attack_bonus, 10);
    assert!(b.gauge_for(0) >= 0x1500);
    let plus = b.content.defs.chip_by_key("atk-30").unwrap();
    assert!(b.hands[0].push_real_op(plus, 30, 0, 0));
    for _ in 0..60 {
        step(&mut b, 0, 0);
        if b.sides[0].special_attack_bonus == 30 {
            break;
        }
    }
    let cannon = b.content.defs.chip_by_key("cannon").unwrap();
    for hand in &mut b.hands {
        assert!(hand.push_real_op(cannon, 40, 0, 0));
    }
    for _ in 0..2 {
        assert_eq!(next_chip_bonus(&b, b.player(0).unwrap()), 30);
        assert_eq!(next_chip_bonus(&b, b.player(1).unwrap()), 0);
    }
}

#[test]
fn pa_shuffle_keeps_the_sequence_and_empty_timeout_preserves_gauge() {
    let mut b = start_battle(STARTER_FOLDER_TOML, 739);
    advance_to_fight(&mut b);
    step(&mut b, keys::SELECT, 0);
    let mut empty = b.clone();
    for _ in 0..180 {
        step(&mut empty, 0, 0);
    }
    assert!(!empty.real_op_hud[0].unwrap().pa_mode);
    assert!(empty.gauge_for(0) >= 0x1500);
    step(&mut b, keys::A, 0);
    step(&mut b, keys::B, 0);
    assert!(b.real_op_hud[0].unwrap().shuffling);
    for _ in 0..50 {
        step(&mut b, 0, 0);
    }
    let hud = b.real_op_hud[0].unwrap();
    assert!(hud.pa_mode && !hud.shuffling);
    assert_eq!(hud.pa_count, 1);
    assert_eq!(hud.deck_remaining, 29);
    assert!(b.gauge_for(0) < 0x1500);
}

fn queue(b: &mut Battle, key: &str) {
    let chip = b.content.defs.chip_by_key(key).unwrap();
    assert!(b.hands[0].push_real_op(chip, b.content.chip(chip).damage, 0, 0));
}

fn open_field() -> Battle {
    let template = STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    let mut b = start_battle(&template, 7);
    advance_to_fight(&mut b);
    b
}

fn fight_with(key: &str) -> Battle {
    let mut b = open_field();
    queue(&mut b, key);
    b
}

#[test]
fn operation_modes_use_their_own_attack_blocks_and_yield_to_confirmed_chips() {
    // On an open field side 0 starts at (2, 2): SwordMode steps to the front-most
    // column (3, 2) via state 4 (`BR4J 0x08027E8C`: hit_param = 30).
    for (mode, key, damage, hit_param) in [("cannonmode", "cannon", 40, 30), ("ballmode", "ball", 100, 30), ("swordmode", "longswrd", 80, 30)] {
        let mut b = fight_with(mode);
        let actor = b.player_actor(0).unwrap();
        let target = b.content.defs.chip_by_key(key).unwrap();
        let mut fired = false;
        for _ in 0..150 {
            step(&mut b, 0, 0);
            let attack = &b.actors.get(actor).attack;
            if attack.chip == Some(target) {
                assert_eq!((attack.damage, attack.hit_param), (damage, hit_param), "{mode}");
                fired = true;
                break;
            }
        }
        assert!(fired, "{mode}");
        queue(&mut b, "airshot");
        let next = b.content.defs.chip_by_key("airshot").unwrap();
        let mut used = false;
        for _ in 0..210 {
            step(&mut b, 0, 0);
            let attack = b.actors.get(actor).attack.chip;
            used |= attack == Some(next);
            assert!(!used || attack != Some(target), "{mode} resumed");
        }
        assert!(used, "{mode} never yielded");
    }
}

#[test]
fn elemental_powers_apply_to_matching_chips_only_and_replace_each_other() {
    for (power, key, extra, double) in [
        ("fireplus", "heatshot", 40, false),
        ("thunderplus", "thunder1", 40, false),
        ("woodpower", "woodpwdr", 0, true),
        ("aquapower", "widesht1", 0, true),
        ("aquapower", "heatshot", 0, false),
    ] {
        let mut b = fight_with("fireplus");
        if power != "fireplus" {
            queue(&mut b, power);
        }
        queue(&mut b, key);
        let actor = b.player_actor(0).unwrap();
        let target = b.content.defs.chip_by_key(key).unwrap();
        let mut fired = false;
        for _ in 0..600 {
            step(&mut b, 0, 0);
            let attack = &b.actors.get(actor).attack;
            if attack.chip == Some(target) {
                assert_eq!((attack.extra, attack.damage & 0x8000 != 0), (extra, double), "{power} {key}");
                fired = true;
                break;
            }
        }
        assert!(fired, "{power} {key}");
    }
}

#[test]
fn marking_advances_without_shooting_and_black_weapon_trades_hp_for_buster_power() {
    use saito_battle::kinds::player::{NaviAction, EngineAction};

    let mut b = fight_with("marking");
    let me = b.player(0).unwrap();
    let other = b.player(1).unwrap();
    let actor = b.player_actor(0).unwrap();
    let hp = b.objects.get(other).hp;
    // Move opponent to top row (y=1) so Marking must both step forward to x=3 and align vertically.
    b.objects.get_mut(other).panel.y = 1;
    b.objects.get_mut(other).future_panel.y = 1;
    let mut marking_started = false;
    let mut saw_aligned = false;
    for _ in 0..200 {
        step(&mut b, 0, 0);
        if b.hands[0].remaining() == 0 && b.actors.get(actor).navi_action == NaviAction::Idle {
            marking_started = true;
        }
        if marking_started {
            // S-399 / BR4J 0x080B85E8 -> OperatedCommand(0) -> gCommandNothing:
            // Marking must NEVER fire buster or any R/L weapon while active!
            assert!(
                matches!(
                    b.actors.get(actor).navi_action,
                    NaviAction::Idle | NaviAction::Engine(EngineAction::Move)
                ),
                "Marking must not run any weapon/buster action (S-399 / BR4J 0x080B85E8), got {:?}",
                b.actors.get(actor).navi_action
            );
        }
        let p = b.objects.get(me).panel;
        if p.x == 3 && p.y == 1 {
            saw_aligned = true;
        }
    }
    assert!(marking_started && saw_aligned, "Marking must step to front column x=3 and align with opponent row y=1");
    assert_eq!(b.objects.get(other).hp, hp, "Marking must deal 0 damage (no buster shots, S-399)");

    // Even with R stance pressed while Marking is active, Marking (BR4J 0x08024FF4 behaviour 0)
    // suppresses R/L charging and firing (no buster / charge shot / instant Guard).
    step(&mut b, keys::R, 0);
    for _ in 0..120 {
        step(&mut b, 0, 0);
        assert_eq!(charge_anim(&b, 0), None, "Marking must suppress R/L charge glow");
        assert!(
            matches!(
                b.actors.get(actor).navi_action,
                NaviAction::Idle | NaviAction::Engine(EngineAction::Move)
            ),
            "Marking with R stance must not fire any weapon/buster action, got {:?}",
            b.actors.get(actor).navi_action
        );
    }
    assert_eq!(b.objects.get(other).hp, hp, "Marking with R stance must still deal 0 damage");

    queue(&mut b, "blackweapon");
    let hp = b.objects.get(me).hp;
    let mut saw_black_palette = false;
    let mut saw_white_flash = false;
    for _ in 0..350 {
        step(&mut b, 0, 0);
        for r in b.objects.in_order() {
            if b.local_kind_key(r) == "blackweapon/actor" {
                let s = b.objects.sprite(r);
                if s.look.palette == 1 {
                    saw_black_palette = true;
                }
                if s.look.white {
                    saw_white_flash = true;
                }
            }
        }
    }
    assert!(saw_black_palette, "BlackWeapon must flash the navi's black silhouette palette (BR4J 0x0800C39E)");
    assert!(!saw_white_flash, "BlackWeapon must not use white flash");
    assert_eq!((b.stats[0].rapid, b.stats[0].charge, b.stats[0].bugs.hp_drain), (4, 4, 6));
    assert_eq!(b.stats[1].bugs.hp_drain, 0);
    assert!(b.objects.get(me).hp < hp);
    queue(&mut b, "bugfix");
    for _ in 0..360 {
        step(&mut b, 0, 0);
    }
    assert_eq!((b.stats[0].rapid, b.stats[0].charge, b.stats[0].bugs.hp_drain), (4, 4, 0));
    let fixed = b.objects.get(me).hp;
    for _ in 0..24 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.objects.get(me).hp, fixed);
}

#[test]
fn final_gun_charges_interruptibly_then_fires_twelve_shots() {
    use saito_content_api::{AssetKind, keys::local};
    let mut b = fight_with("finalgun");
    let me = b.player(0).unwrap();
    let other = b.player(1).unwrap();
    b.objects.get_mut(other).hp = 1000;
    for _ in 0..70 {
        step(&mut b, 0, 0);
    }
    let mut interrupted = b.clone();
    let enemy_hit = b.content.defs.chip_by_key("protoman").unwrap();
    assert!(interrupted.hands[1].push_real_op(enemy_hit, 100, 0, 0));
    let mut replay = b.clone();
    let mut flashes = 0usize;
    let mut impacts = 0usize;
    for _ in 0..440 {
        for battle in [&mut b, &mut interrupted, &mut replay] {
            step(battle, 0, 0);
        }
        for r in b.objects.in_order() {
            let s = b.objects.sprite(r);
            let Some(id) = s.id.filter(|_| s.steps == 1) else { continue };
            match local(b.content.assets.name(AssetKind::Sprite, id.0).unwrap()) {
                "pink-flash" if s.anim == 0 => {
                    let z = b.objects.get(r).pos.z >> 16;
                    assert!((9..=24).contains(&z), "expected FinalGun spark z near 16px, got {z}");
                    flashes += 1;
                }
                "impact" => impacts += 1,
                _ => {}
            }
        }
    }
    assert_eq!(b.digest(), replay.digest());
    assert!(interrupted.objects.get(me).hp < b.objects.get(me).hp);
    assert_eq!(interrupted.objects.get(other).hp, 1000);
    assert_eq!(b.objects.get(other).hp, 400);
    assert_eq!((flashes, impacts), (12, 0));
}

#[test]
fn final_gun_can_be_interrupted_after_charging_before_idle() {
    let mut b = fight_with("finalgun");
    let me = b.player(0).unwrap();
    let other = b.player(1).unwrap();
    let hp = b.objects.get(other).hp;
    let mine = b.objects.get(me).hp;
    for _ in 0..70 {
        step(&mut b, 0, 0);
    }
    assert_eq!(charge_anim(&b, 0), Some(0));
    // The PA input window holds the controller while the charge clock runs out.
    step(&mut b, keys::SELECT, 0);
    for _ in 0..70 {
        step(&mut b, 0, 0);
    }
    assert!(b.real_op_hud[0].unwrap().pa_mode);
    assert!(!b.is_dimmed());
    assert_eq!(charge_anim(&b, 0), Some(2));
    let mut unhurt = b.clone();
    let enemy_hit = b.content.defs.chip_by_key("protoman").unwrap();
    assert!(b.hands[1].push_real_op(enemy_hit, 100, 0, 0));
    for _ in 0..580 {
        step(&mut b, 0, 0);
        step(&mut unhurt, 0, 0);
    }
    assert_eq!(charge_anim(&unhurt, 0), None);
    assert_eq!(charge_anim(&b, 0), None);
    assert_eq!(unhurt.objects.get(other).hp, hp - 600);
    assert!(b.objects.get(me).hp < mine);
    assert_eq!(b.objects.get(other).hp, hp);
}

#[test]
fn folder_editor_lists_exactly_the_playable_br4j_library() {
    use saito_battle::custom::FolderChip;
    use saito_match::folders::{Folder, View};
    let mut b = open_field();
    let content = b.content.clone();
    let compat = exe45_compat::Compat::from_toml(include_str!("../../../content/exe45/compat/chips.toml")).unwrap();
    let library: toml::Value = toml::from_str(include_str!("../../../content/exe45/library.toml")).unwrap();
    let mut folder = Folder::EMPTY;
    let view = View::of(&content, "exe45", &mut b, 0, &folder).unwrap();
    assert_eq!((view.size, view.mega.limit, view.giga.limit), (30, 5, 1));
    assert_eq!(library["chips"].as_table().unwrap().len(), 4);
    let mut ordered = std::collections::BTreeSet::new();
    for (section, count) in [("standard", 190), ("mega", 85), ("giga", 11), ("program_advance", 30)] {
        let entries = library["chips"][section].as_array().unwrap();
        assert_eq!(entries.len(), count);
        let mut last = 0;
        for entry in entries {
            let key = entry.as_str().unwrap();
            let record = compat.chip(key).unwrap();
            let id = content.defs.chip_by_key(key).unwrap();
            assert!(record.library > last && ordered.insert(key), "{key}");
            last = record.library;
            assert_eq!(content.chip(id).element, record.element, "{key}");
            assert_eq!(view.lists(id), section != "program_advance", "{key}");
        }
    }
    let mut listed = 0;
    for (key, record) in compat.chips() {
        if (0x161..=0x16c).contains(&record.id) {
            // The blank Soul slots have no battle definition.
            assert!(compat.card(record.id).is_none());
            continue;
        }
        let id = content.defs.chip_by_key(key).unwrap();
        assert_eq!(view.lists(id), compat.card(record.id).is_some(), "{key}");
        if view.lists(id) {
            listed += 1;
            assert!(ordered.contains(key));
            assert_eq!(content.chip(id).codes, [saito_battle::content::ChipCode(0)], "{key}");
        }
    }
    assert_eq!(listed, 286);
    for (i, key) in ["marking", "marking", "marking", "fireplus", "thunderplus", "aquapower", "woodpower", "blackweapon", "finalgun"].iter().enumerate() {
        let id = content.defs.chip_by_key(key).unwrap();
        folder.chips[i] = Some(FolderChip::new(id, saito_battle::content::ChipCode(0)));
    }
    let full = View::of(&content, "exe45", &mut b, 0, &folder).unwrap();
    assert!(full.problems.is_empty(), "{:?}", full.problems);
    for key in ["marking", "fireplus", "roll", "finalgun", "deltaray"] {
        assert!(full.refusal(content.defs.chip_by_key(key).unwrap()).is_some(), "{key}");
    }
}

#[test]
fn positioning_obeys_tactics_front_row_and_the_direct_use_flag() {
    for (key, distance, blocked, x) in [
        ("cannon", 1, false, 3),
        ("cannon", 5, false, 1),
        ("cannon", 5, true, 2),
        ("magbolt1", 5, false, 3),
        ("rollaro1", 1, false, 2),
    ] {
        let mut b = fight_with(key);
        b.real_op_tactics[0].distance = distance;
        if blocked {
            // 0x08027ABC scans forward from the broken back panel to column 2.
            let me = b.player(0).unwrap();
            let actor = b.objects.get_mut(me);
            actor.panel.x = 3;
            actor.future_panel = actor.panel;
            b.set_panel_type(1, 2, b.game_rules().panels.roles.broken);
        }
        for _ in 0..90 {
            step(&mut b, 0, 0);
            if b.hands[0].remaining() == 0 {
                break;
            }
        }
        assert_eq!(b.hands[0].remaining(), 0, "{key}");
        assert_eq!(b.objects.get(b.player(0).unwrap()).panel.x, x, "{key} {distance} {blocked}");
    }
}

// The name and description archives split at chip 0x100. Each starts with
// relative u16 offsets. Only the descriptions have a seven-byte prologue.
fn chip_text(rom: &[u8], jp: &toml::Value, id: usize, description: bool) -> String {
    let base = if description { [0x76937c, 0x76bc60] } else { [0x765190, 0x765b18] }[id >> 8];
    let offset = base + (id & 255) * 2;
    let start = base + u16::from_le_bytes([rom[offset], rom[offset + 1]]) as usize;
    let mut script = &rom[start..];
    if description {
        script = script.strip_prefix(&[0xfc, 6, 0xe7, 2, 0xf0, 0, 0]).unwrap();
    }
    let mut text = String::new();
    let mut bytes = script.iter().copied();
    while let Some(b) = bytes.next() {
        match b {
            0xe5 | 0xe6 => return text,
            0xe8 => text.push('\n'),
            0xe4 => text.push_str(jp["dialogue_glyphs"][bytes.next().unwrap() as usize].as_str().unwrap()),
            0..=0xe3 => text.push_str(jp["glyphs"][b as usize].as_str().unwrap()),
            _ => panic!("chip {id:#x} unexpected control byte {b:#x}"),
        }
    }
    panic!("unterminated chip text {id:#x}")
}

/// Optional local cross-check. Only the content and compatibility data ship.
#[test]
fn chip_records_match_br4j_when_available() {
    let Some(path) = std::env::var_os("SAITO_EXE45_ROM") else {
        return;
    };
    let rom = saito_files::read(path).unwrap();
    assert_eq!(&rom[0xac..0xb0], b"BR4J");
    let content = saito_match::testing::exe45_content();
    let compat = exe45_compat::Compat::from_toml(include_str!("../../../content/exe45/compat/chips.toml")).unwrap();
    let text: toml::Value = toml::from_str(include_str!("../../../content/exe45/compat/text.toml")).unwrap();
    let ja: toml::Value = toml::from_str(include_str!("../../../content/exe45/locales/ja.toml")).unwrap();
    let mut checked = 0;
    let mut offered = 0;
    for (id, row) in rom[0x1af0c..].chunks_exact(44).take(0x186).enumerate() {
        let half = |offset| u16::from_le_bytes([row[offset], row[offset + 1]]);
        if row[8] < 3 && row[9] & 0x40 != 0 {
            assert!(compat.card(id as u16).is_some(), "missing chip {id:#x}");
            offered += 1;
        }
        let Some(key) = compat.key(id as u16) else {
            continue;
        };
        let c = compat.chip(key).unwrap();
        assert_eq!((c.element as u8, c.power, c.library), (row[4], half(26), half(28)), "{key}");
        assert_eq!((c.ai_category, c.ai_range, c.use_cap), (row[31], row[23], row[30]), "{key}");
        if compat.card(c.id).is_none() && c.class != exe45_compat::CompatChipClass::ProgramAdvance {
            continue;
        }
        checked += 1;
        let name = chip_text(&rom, &text["jp"], id, false);
        assert_eq!(c.name, name, "{key}");
        assert_eq!(ja["chips"][key]["name"].as_str().unwrap(), name, "{key}");
        assert_eq!(ja["chips"][key]["description"].as_str().unwrap(), chip_text(&rom, &text["jp"], id, true), "{key}");
        let chip = content.chip(content.defs.chip_by_key(key).unwrap());
        assert_eq!(chip.family.0, row[7], "{key}");
        let codes: Vec<_> = row[..4].iter().copied().filter(|&c| c != 0xff).collect();
        assert_eq!(chip.codes.iter().map(|c| c.0).collect::<Vec<_>>(), codes, "{key}");
        assert_eq!(chip.class as u8, row[8], "{key}");
        if chip.formula.is_none() {
            assert_eq!(chip.damage, c.power, "{key}");
        }
        assert_eq!((chip.rarity, chip.mb, chip.hit_param, chip.flags.0), (row[5], row[6], row[10], row[9]), "{key}");
    }
    // Also verify internal FinalGunShot (`0x182`) record bytes directly against BR4J.
    let fg_row = &rom[0x1af0c + 0x182 * 44..0x1af0c + 0x183 * 44];
    let fg = content.chip(content.defs.chip_by_key("finalgunshot").unwrap());
    assert_eq!(fg.family.0, fg_row[7], "finalgunshot family");
    assert_eq!(fg.damage, u16::from_le_bytes([fg_row[26], fg_row[27]]), "finalgunshot damage");
    assert_eq!((fg.rarity, fg.mb, fg.hit_param, fg.flags.0), (fg_row[5], fg_row[6], fg_row[10], fg_row[9]), "finalgunshot header");
    assert_eq!(offered, 286);
    assert_eq!(checked, 316);
}

#[test]
fn fire_plus_changes_both_areas_and_expires_on_the_battle_clock() {
    let mut b = fight_with("fireplus");
    for _ in 0..260 {
        step(&mut b, 0, 0);
    }
    for x in 1..=6 {
        for y in 1..=3 {
            assert_eq!(b.game_rules().panels.name(b.field.panel(x, y).unwrap().kind), "grass");
        }
    }
    let mut active = b.clone();
    for _ in 0..500 {
        step(&mut b, 0, 0);
    }
    for (battle, bonus) in [(&mut active, 40), (&mut b, 0)] {
        let target = battle.player(1).unwrap();
        let hp = battle.objects.get(target).hp;
        let heat = battle.content.defs.chip_by_key("heatshot").unwrap();
        let damage = battle.content.chip(heat).damage;
        queue(battle, "heatshot");
        for _ in 0..100 {
            step(battle, 0, 0);
            if battle.objects.get(target).hp < hp {
                break;
            }
        }
        assert_eq!(hp - battle.objects.get(target).hp, (damage + bonus) * 2);
    }
}

#[test]
fn all_library_chips_and_advances_run_from_either_side() {
    let base = open_field();
    let library: toml::Value = toml::from_str(include_str!("../../../content/exe45/library.toml")).unwrap();
    for entry in library["chips"].as_table().unwrap().values().flat_map(|v| v.as_array().unwrap()) {
        let key = entry.as_str().unwrap();
        let chip = base.content.defs.chip_by_key(key).unwrap();
        for side in 0..2 {
            let mut b = base.clone();
            let damage = saito_battle::hand::chip_damage(&b, Some(chip), side as u8);
            assert!(b.hands[side].push_real_op(chip, damage, 0, 0));
            // Run past hand consumption, through the summon and the user's return.
            for tick in 0..1400 {
                step(&mut b, 0, 0);
                if let Some(saito_battle::battle::RoundEnd::Error(msg)) = b.round_end() {
                    panic!("{key} side {side} tick {tick}: {msg:?}");
                }
                if b.round_end().is_some() || (tick >= 260 && !b.is_dimmed() && b.hands[side].remaining() == 0) {
                    break;
                }
            }
            assert_eq!(b.hands[side].remaining(), 0, "{key} side {side}");
            assert!(!b.is_dimmed(), "{key} side {side} stuck in time freeze");
        }
    }
}

#[test]
fn operated_chips_follow_their_own_attack_counts_without_button_input() {
    let base = stationary_target("megaman");
    for (key, hits, damage) in [
        ("bugcharg", 5, 80), ("deltaray", 3, 260),
        ("numbrbl1", 2, 37), ("numbrbl2", 3, 37), ("numbrbl3", 4, 37),
        // This stage is sunny.
        ("gunsol1", 60, 4), ("gunsol2", 90, 4), ("gunsol3", 120, 4), ("gunsolex", 120, 4),
        // Seed 7 chooses SonicBoom for VarSwrd, outside a plain sword's reach.
        ("varswrd", 1, 150), ("neovari", 1, 240),
    ] {
        let mut b = base.clone();
        let user = b.player(0).unwrap();
        b.objects.get_mut(user).hp = 937;
        let chip = b.content.defs.chip_by_key(key).unwrap();
        let power = saito_battle::hand::chip_damage(&b, Some(chip), 0);
        assert!(b.hands[0].push_real_op(chip, power, 0, 0));
        let target = b.player(1).unwrap();
        let mut hp = b.objects.get(target).hp;
        let mut count = 0;
        for _ in 0..420 {
            step(&mut b, 0, 0);
            let next = b.objects.get(target).hp;
            if next != hp {
                assert_eq!(hp - next, damage, "{key}");
                count += 1;
                hp = next;
            }
        }
        assert_eq!(count, hits, "{key}");
    }
}

const OPERATORS: [(&str, u16, usize); 21] = [
    ("megaman", 1000, 60), ("roll", 900, 20), ("gutsman", 1300, 100), ("windman", 1000, 0),
    ("searchman", 1200, 80), ("fireman", 1400, 60), ("thunderman", 1400, 60), ("protoman", 1000, 40),
    ("numberman", 1000, 90), ("metalman", 1300, 60), ("junkman", 1100, 90), ("aquaman", 1000, 30),
    ("woodman", 1500, 70), ("starman", 900, 70), ("shadowman", 1200, 70), ("knightman", 1300, 180),
    ("napalmman", 1300, 180), ("iceman", 900, 60), ("elecman", 1400, 120), ("plantman", 1500, 60),
    ("bass", 1300, 180),
];

fn operator_battle(name: &str) -> Battle {
    let description = STARTER_FOLDER_TOML.replacen("megaman", name, 1)
        .replace("[left]", "[left]\naction_l = \"shield\"")
        .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    let mut b = start_battle(&description, 7);
    advance_to_fight(&mut b);
    b
}

#[test]
fn real_operation_roster() {
    use saito_battle::collision::f1;
    use saito_match::binary::{read_side, side_bytes};
    use saito_match::build::{Builds, Checked};

    let content = saito_match::testing::exe45_content();
    assert_eq!(saito_match::navis(&content, "exe45").len(), OPERATORS.len());
    let builds = Builds::of(&content, "exe45").unwrap();
    let mut side = builds.new_build(&content, "").unwrap();
    assert_eq!(content.defs.navi(side.navi(&content)).key, "megaman");
    builds.take_preset(&content, &mut side, "action_l", "shield").unwrap();
    for (name, hp, _) in OPERATORS {
        let navi = content.defs.navi_by_key(name).unwrap();
        builds.set_navi(&content, &mut side, navi).unwrap();
        assert_eq!(builds.preset_of(&content, &side, "action_l").unwrap().id, "shield", "{name}");
        assert!(Checked::of(&content, "exe45", &side).ready(), "{name}");
        assert_eq!(read_side(&content, &side_bytes(&content, &side)).unwrap(), side);
        let b = operator_battle(name);
        let stats = &b.stats[0];
        assert_eq!(stats.navi, navi);
        assert_eq!(b.objects.get(b.player(0).unwrap()).hp, hp, "{name}");
        let col = b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap());
        let expected = match name {
            "roll" | "starman" | "shadowman" | "elecman" | "bass" => f1::FLOATSHOE,
            "gutsman" => f1::UNDERSHIRT,
            "windman" => f1::FLOATSHOE | f1::AIRSHOE,
            "metalman" => f1::FLOATSHOE | f1::SUPERARMOR,
            "junkman" | "knightman" => f1::SUPERARMOR,
            _ => 0,
        };
        let innate = f1::FLOATSHOE | f1::AIRSHOE | f1::SUPERARMOR | f1::UNDERSHIRT;
        assert_eq!(col.f1 & innate, expected, "{name}");
        assert_eq!(stats.super_armor, expected & f1::SUPERARMOR != 0, "{name}");
        assert_eq!(stats.undershirt, expected & f1::UNDERSHIRT != 0, "{name}");
        assert_eq!(stats.float_shoes, expected & f1::FLOATSHOE != 0, "{name}");
        assert_eq!(stats.air_shoes, expected & f1::AIRSHOE != 0, "{name}");
        let barrier_hp = match name { "roll" => 10, "bass" => 100, _ => 0 };
        assert_eq!(col.barrier_hp, barrier_hp, "{name}");
    }
}

#[test]
fn native_float_shoes_prevent_poison_panel_damage() {
    use saito_battle::collision::{f1, timer};
    for name in ["megaman", "roll", "windman", "metalman", "starman", "shadowman", "elecman", "bass"] {
        let mut b = operator_battle(name);
        let victim = b.player(0).unwrap();
        let obj = b.objects.get(victim);
        let (c, pos, hp) = (obj.collision.unwrap(), obj.panel, obj.hp);
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 90;
        b.set_panel_type(pos.x, pos.y, b.game_rules().panels.named("poison").unwrap());
        for _ in 0..30 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.objects.get(victim).panel, pos, "{name}");
        assert_eq!(b.objects.get(victim).hp == hp, name != "megaman", "{name}");
    }
}

#[test]
fn native_armor_undershirt_and_opening_barriers_against_cannon() {
    use saito_battle::collision::{f1, timer};
    for (name, armor, barrier) in [
        ("metalman", true, 0), ("junkman", true, 0), ("knightman", true, 0),
        ("gutsman", false, 0), ("roll", false, 10), ("bass", false, 100),
    ] {
        let mut b = operator_battle(name);
        let victim = b.player(0).unwrap();
        let c = b.objects.get(victim).collision.unwrap();
        if name == "gutsman" {
            b.objects.get_mut(victim).hp = 40; // Lethal without Undershirt.
        }
        let hp = b.objects.get(victim).hp;
        assert_eq!(b.collision.get(c).barrier_hp, barrier, "{name}");
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 180;
        let shot = b.content.defs.chip_by_key("cannon").unwrap();
        assert!(b.hands[1].push_real_op(shot, 40, 0, 0));
        let mut flinched = false;
        for _ in 0..100 {
            step(&mut b, 0, 0);
            flinched |= b.collision.get(c).f1 & f1::FLINCHING != 0;
        }
        let damage = if barrier > 0 { 0 } else if name == "gutsman" { 39 } else { 40 };
        assert_eq!(hp - b.objects.get(victim).hp, damage, "{name}");
        assert_eq!(flinched, !armor && barrier == 0, "{name}");
        assert_eq!(b.collision.get(c).barrier_hp, barrier.saturating_sub(40), "{name}");
    }
}

#[test]
fn operator_weapons_wait_for_their_slot_and_replay_from_mid_charge() {
    // All BusterUPs collected. Zero means a non-damaging command.
    let primary = [30, 20, 100, 0, 15, 90, 60, 80, 30, 60, 100, 60, 80, 50, 100, 200, 120, 70, 60, 40, 140];
    let secondary = [0, 0, 10, 0, 0, 0, 0, 0, 0, 150, 100, 0, 30, 0, 0, 100, 90, 0, 0, 0, 9];
    let delay = [0, 180, 0, 0, 0, 0, 0, 0, 0, 120, 90, 0, 80, 0, 120, 80, 90, 0, 0, 0, 80];
    for (i, (name, _, ticks)) in OPERATORS.into_iter().enumerate() {
        for (key, min_ticks, expected) in [(keys::R, ticks, primary[i]), (keys::L, delay[i], secondary[i])] {
            let mut b = operator_battle(name);
            let actor = b.player_actor(0).unwrap();
            step(&mut b, key, 0);
            for _ in 1..min_ticks {
                step(&mut b, 0, 0);
                assert_eq!(b.actors.get(actor).attack.damage, 0, "{name} fired early");
            }
            let mut snapshot = b.clone();
            let mut fired = false;
            for _ in 0..180 {
                step(&mut b, 0, 0);
                let attack = &b.actors.get(actor).attack;
                if attack.damage != 0 {
                    assert_eq!(attack.damage, expected, "{name} button {key}");
                    fired = true;
                }
            }
            assert_eq!(fired, expected != 0, "{name} button {key}");
            if expected == 0 {
                assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{name} button {key}");
            }
            for _ in 0..180 {
                step(&mut snapshot, 0, 0);
            }
            assert_eq!(snapshot.digest(), b.digest(), "{name} button {key}");
        }
    }
}

#[test]
fn changing_button_discards_an_unfinished_operator_charge() {
    let mut b = operator_battle("bass");
    step(&mut b, keys::R, 0);
    for _ in 0..120 {
        step(&mut b, 0, 0);
    }
    step(&mut b, keys::L, 0);
    let actor = b.player_actor(0).unwrap();
    for _ in 1..80 {
        step(&mut b, 0, 0);
        assert_eq!(b.actors.get(actor).attack.damage, 0);
    }
    for _ in 0..20 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.actors.get(actor).attack.damage, 9);
}

// BR4J 08073D0A filters fixed mystery data by the top five bits of byte 1.
// Walk the map lists independently of the playable roster and skill tables.
fn buster_ups(rom: &[u8]) -> [u8; 23] {
    let word = |at: usize| u32::from_le_bytes(*rom[at..].first_chunk().unwrap());
    let offset = |ptr: u32| (ptr - 0x0800_0000) as usize;
    let mut counts = [0; 23];
    for group in (0x739b0..).step_by(4).map(word).take_while(|&p| p != 1).filter(|&p| p != 0) {
        for map in (offset(group)..).step_by(4).map(word).take_while(|&p| p != 0) {
            for record in (offset(map)..).step_by(12).take_while(|&at| rom[at] != 0) {
                if rom[record] == 3 {
                    let reward = offset(word(record + 8));
                    if rom[reward] == 4 && word(reward + 4) == 0x22 {
                        counts[usize::from(rom[record + 1] >> 3)] += 1;
                    }
                }
            }
        }
    }
    counts
}

// Controller 3 hooks load the field and value into r1/r2 immediately
// before calling the NaviStats setter at 0800E3BC. Read those writes
// independently of the names in the roster, including the empty hook.
fn check_native_abilities(rom: &[u8], id: usize, name: &str, b: &Battle) {
    let hook = u32::from_le_bytes(*rom[0xe784 + 4 * id..].first_chunk().unwrap());
    let start = (hook - 0x0800_0001) as usize;
    let half = |at: usize| u16::from_le_bytes([rom[at], rom[at + 1]]);
    let mut fields = [0; 0x22];
    for pc in (start..start + 64).step_by(2) {
        if matches!(half(pc), 0x46f7 | 0xbd00) {
            break;
        }
        // All these Thumb BLs have a negative displacement within 4 KiB.
        if half(pc) != 0xf7ff || half(pc + 2) & 0xf800 != 0xf800 {
            continue;
        }
        let target = pc + 4 - 0x1000 + 2 * usize::from(half(pc + 2) & 0x7ff);
        if target == 0xe3bc {
            assert_eq!((rom[pc - 3], rom[pc - 1]), (0x21, 0x22), "{name}");
            fields[rom[pc - 4] as usize] = rom[pc - 2];
        }
    }
    let stats = &b.stats[0];
    let flags = [stats.super_armor, stats.float_shoes, stats.air_shoes, stats.undershirt];
    assert_eq!(flags.map(u8::from), fields[1..=4], "{name}");
    let barrier = fields[0x21] as usize;
    let hp = if barrier == 0 { 0 } else { half(0x19d28 + 6 * barrier) };
    let col = b.objects.get(b.player(0).unwrap()).collision.unwrap();
    assert_eq!(b.collision.get(col).barrier_hp, hp, "{name}");
    // 0800D4DC sets the body element separately from the weapons.
    assert_eq!(b.collision.get(col).element, rom[0xd504 + id], "{name}");
}

#[test]
fn operator_limits_abilities_and_charge_delays_match_br4j_when_available() {
    let Some(path) = std::env::var_os("SAITO_EXE45_ROM") else { return };
    let rom = saito_files::read(path).unwrap();
    assert_eq!(&rom[0xac..0xb0], b"BR4J");
    let content = saito_match::testing::exe45_content();
    let upgrades = buster_ups(&rom);
    for (index, (name, hp, charge)) in OPERATORS.into_iter().enumerate() {
        let id = if index < 13 { index } else { index + 2 };
        let hp_at = 0xf94 + 2 * id;
        let limit = u16::from_le_bytes([rom[hp_at], rom[hp_at + 1]]);
        assert_eq!(hp, limit, "{name} HP");
        let b = operator_battle(name);
        check_native_abilities(&rom, id, name, &b);
        assert_eq!(b.stats[0].attack, upgrades[id], "{name} BusterUP");
        let base = u32::from_le_bytes(*rom[0x3038c + 4 * id..].first_chunk().unwrap());
        assert_eq!(rom[0x24228 + 3 * id + 2] as usize, charge, "{name}");
        for (hp, valid) in [(base, true), (base - 1, false), (u32::from(limit), true), (u32::from(limit + 1), false)] {
            let setup = STARTER_FOLDER_TOML.replacen("megaman", name, 1).replace("[left]", &format!("[left]\nhp = {hp}"));
            assert_eq!(saito_match::file::parse(&content, &setup).is_ok(), valid, "{name} HP {hp}");
        }
    }
}

#[test]
fn operator_shots_reach_a_stationary_opponent() {
    use saito_battle::collision::{f1, timer};
    for name in ["roll", "gutsman", "searchman", "fireman", "thunderman", "protoman", "numberman", "metalman", "junkman",
        "aquaman", "woodman", "starman", "shadowman", "knightman", "napalmman", "iceman", "elecman", "plantman", "bass"] {
        let mut b = operator_battle(name);
        let enemy = b.player(1).unwrap();
        if matches!(name, "gutsman" | "knightman") {
            b.real_op_tactics[0].distance = 1;
            b.real_op_tactics[1].distance = 1;
            for _ in 0..32 {
                step(&mut b, 0, 0);
            }
            assert_eq!(b.objects.get(enemy).panel.x, 4);
        }
        let c = b.objects.get(enemy).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let before = b.objects.get(enemy).hp;
        step(&mut b, keys::R, 0);
        for _ in 0..380 {
            step(&mut b, 0, 0);
        }
        assert!(b.objects.get(enemy).hp < before, "{name}");
    }
}

fn charge_anim(b: &Battle, side: u8) -> Option<u8> {
    use saito_content_api::{AssetKind, keys::local};

    let actor = b.actors.get(b.player_actor(side).unwrap());
    let glow = actor.charge_glow?;
    let sprite = b.objects.sprite(glow);
    assert_eq!(b.objects.get(glow).related[0], b.player(side));
    assert_eq!(local(b.content.assets.name(AssetKind::Sprite, sprite.id.unwrap().0).unwrap()), "charge-glow");
    assert_eq!(actor.charge_source, 2);
    Some(sprite.anim)
}

#[test]
fn rockman_glow_and_both_charge_cues_follow_the_active_slot() {
    use saito_battle::SoundCue;
    use saito_content_api::{AssetKind, keys::local};

    let mut b = operator_battle("megaman");
    step(&mut b, keys::R, 0);
    for tick in 1..=60 {
        step(&mut b, 0, 0);
        let expected = match tick { 1..=9 => None, 10..=59 => Some(0), _ => Some(2) };
        assert_eq!(charge_anim(&b, 0), expected, "tick {tick}");
        assert_eq!(charge_anim(&b, 1), None);
        for side in 0..2 {
            let cues: Vec<_> = b.sound_cues_for(side).iter().filter_map(|cue| {
                let SoundCue::Effect(id) = cue else { return None };
                let name = local(b.content.assets.name(AssetKind::Sound, id.0)?);
                name.starts_with("buster-charge").then_some(name)
            }).collect();
            let wanted: &[&str] = match tick { 10 => &["buster-charge"], 60 => &["buster-charged"], _ => &[] };
            assert_eq!(cues, wanted, "side {side} tick {tick}");
        }
    }
    let mut paused = b.clone();
    step(&mut paused, keys::UP, 0);
    assert!(paused.paused);
    for _ in 0..20 {
        step(&mut paused, 0, 0);
        assert_eq!(charge_anim(&paused, 0), Some(2));
    }
    let mut interrupted = b.clone();
    queue(&mut interrupted, "cannon");
    step(&mut interrupted, 0, 0);
    assert_eq!(charge_anim(&interrupted, 0), None);
    assert_eq!(interrupted.actors.get(interrupted.player_actor(0).unwrap()).charge_counter, 0);

    let mut released = b.clone();
    for _ in 0..5 {
        step(&mut released, 0, 0);
    }
    assert_eq!(charge_anim(&released, 0), None);
    for cancel in [keys::R, keys::L, keys::SELECT] {
        let mut changed = b.clone();
        step(&mut changed, cancel, 0);
        assert_eq!(charge_anim(&changed, 0), None, "button {cancel}");
    }
}

#[test]
fn charge_glows_match_br4j_for_both_slots_and_viewpoints_when_available() {
    let Some(path) = std::env::var_os("SAITO_EXE45_ROM") else { return };
    let rom = saito_files::read(path).unwrap();
    assert_eq!(&rom[0xac..0xb0], b"BR4J");
    for (index, (name, _, _)) in OPERATORS.into_iter().enumerate() {
        let id = if index < 13 { index } else { index + 2 };
        let description = STARTER_FOLDER_TOML.replace("megaman", name)
            .replace("[left]", "[left]\naction_l = \"shield\"")
            .replace("[right]", "[right]\naction_l = \"shield\"");
        let mut base = start_battle(&description, 7);
        advance_to_fight(&mut base);
        for (key, slot) in [(keys::R, 2), (keys::L, 1)] {
            let mut b = base.clone();
            let ticks = rom[0x24228 + id * 3 + slot];
            step(&mut b, key, key);
            for _ in 0..12 {
                step(&mut b, 0, 0);
            }
            for side in 0..2 {
                assert_eq!(charge_anim(&b, side), (ticks != 0).then_some(0), "{name} slot {slot} side {side}");
                if ticks == 0 { continue }
                let glow = b.actors.get(b.player_actor(side).unwrap()).charge_glow.unwrap();
                let p = b.objects.get(b.player(side).unwrap()).pos;
                let g = b.objects.get(glow).pos;
                let x = i32::from(rom[0xab220 + id * 2] as i8) * if side == 0 { 1 } else { -1 };
                let z = i32::from(rom[0xab221 + id * 2] as i8);
                assert_eq!((g.x - p.x, g.y - p.y, g.z - p.z), (x << 16, 0, z << 16), "{name} side {side}");
            }
        }
    }
}

#[test]
fn finalgun_charge_stays_hidden_during_a_zero_damage_flinch() {
    use saito_battle::kinds::player::NaviAction;

    let mut b = fight_with("finalgun");
    for _ in 0..60 {
        step(&mut b, 0, 0);
    }
    assert_eq!(charge_anim(&b, 0), Some(0));
    // Enter the reaction without invoking the damage hook that cancels FinalGun.
    let owner = b.player(0).unwrap();
    saito_battle::kinds::player::set_navi_action(&mut b, owner, NaviAction::Flinch);
    b.objects.get_mut(owner).phase_init = 0;
    for _ in 0..10 {
        step(&mut b, 0, 0);
        assert_eq!(b.actors.get(b.player_actor(0).unwrap()).navi_action, NaviAction::Flinch);
        assert_eq!(charge_anim(&b, 0), None);
    }
}

#[test]
fn confirming_a_chip_while_moving_clears_charge_immediately() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};

    let mut b = operator_battle("megaman");
    // Force a formation change once CannonAim opens at full charge.
    b.real_op_tactics[0].distance = 1;
    step(&mut b, keys::R, 0);
    for _ in 0..300 {
        step(&mut b, 0, 0);
        let actor = b.actors.get(b.player_actor(0).unwrap());
        if actor.navi_action == NaviAction::Engine(EngineAction::Move) && actor.charge_counter >= 9 {
            b.sides[0].gauge = 0x4000;
            step(&mut b, keys::A, 0);
            assert_eq!(b.real_op_hud[0].unwrap().deck_remaining, 29);
            assert_eq!(charge_anim(&b, 0), None);
            return;
        }
    }
    panic!("expected movement while charging");
}

#[test]
fn player_layers_leave_with_the_deleted_navi() {
    for key in ["bass", "fireman", "knightman", "numberman", "aquaman", "windman", "metalman"] {
        let mut b = operator_battle(key);
        let owner = b.player(0).unwrap();
        let layer = b.objects.get(owner).related[1].unwrap();
        let second = b.objects.get(owner).second_overlay;
        assert_eq!(second.is_some(), key == "windman");
        b.objects.get_mut(owner).hp = 1;
        let hit = b.content.defs.chip_by_key("protoman").unwrap();
        if key == "bass" {
            // The first strike takes down his 100 HP opening barrier.
            assert!(b.hands[1].push_real_op(hit, 100, 0, 0));
        }
        assert!(b.hands[1].push_real_op(hit, 100, 0, 0));
        for _ in 0..600 {
            step(&mut b, 0, 0);
            if !b.objects.is_allocated(owner) {
                break;
            }
        }
        assert!(!b.objects.is_allocated(owner), "{key}: not deleted");
        assert!(!b.objects.is_allocated(layer), "{key}: orphaned layer");
        if let Some(extra) = second {
            assert!(!b.objects.is_allocated(extra), "{key}: orphaned second layer");
        }
    }
}

#[test]
fn shadowman_vanish_throw_and_landing_cues_follow_the_jump() {
    use saito_battle::SoundCue;
    use saito_content_api::{AssetKind, keys::local};

    let mut b = operator_battle("shadowman");
    let player = b.player(0).unwrap();
    let mut heard = Vec::new();
    for tick in 0..180 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        for cue in b.sound_cues_for(0) {
            if let SoundCue::Effect(id) = cue {
                let name = local(b.content.assets.name(AssetKind::Sound, id.0).unwrap());
                if matches!(name, "trap-vanish" | "boomerang" | "panel-crack" | "minibomb-throw") {
                    heard.push((tick, name.to_owned(), b.objects.get(player).pos.z >> 16));
                }
            }
        }
    }
    let first = heard[0].0;
    assert_eq!(heard, [
        (first, "trap-vanish".into(), 160),
        (first + 6, "boomerang".into(), 48),
        // BR4J calls 08000534 twice for 95 on this tick (080A0AFE, 080A0B22).
        (first + 22, "panel-crack".into(), 48),
        (first + 22, "panel-crack".into(), 48),
    ]);
    assert_eq!(b.objects.get(player).pos.z, 0);
}

#[test]
fn bass_rapid_fires_eight_pairs_and_replays_mid_volley() {
    let mut b = operator_battle("bass");
    let mut ticks = Vec::new();
    let mut replay = None;
    for tick in 0..171 {
        step(&mut b, if tick == 0 { keys::L } else { 0 }, 0);
        let live = b.objects.in_order().filter(|&r| b.local_kind_key(r) == "bass/shot" && b.objects.get(r).timer == 1).count();
        if live > 0 {
            assert_eq!(live, 2);
            ticks.push(tick);
            if ticks.len() == 4 {
                replay = Some((b.clone(), tick));
            }
        }
    }
    assert_eq!(ticks.len(), 8);
    assert!(ticks.windows(2).all(|t| t[1] - t[0] == 8));
    let (mut restored, tick) = replay.unwrap();
    for _ in tick + 1..171 {
        step(&mut restored, 0, 0);
    }
    assert_eq!(restored.digest(), b.digest());
}

#[test]
fn windman_escape_retires_smoke_without_spawning_a_warp() {
    let mut b = operator_battle("windman");
    let mut input = [PlayerTick::buttons(0); 2];
    input[0].escape = true;
    b.tick(&input, TickEvents::default());
    let mut smoke = None;
    for _ in 0..155 {
        step(&mut b, 0, 0);
        if let Some(ef) = b.escape_forfeit {
            if ef.phase >= 3 {
                assert!(!b.objects.is_allocated(smoke.expect("escape should show smoke")));
                return;
            }
            if let Some(fx) = ef.visual.filter(|&r| b.objects.is_allocated(r)) {
                assert!(saito_battle::kinds::effect::look(&b, fx).is_some());
                smoke = Some(fx);
            }
        }
    }
    panic!("escape did not reach the draw banner");
}

#[test]
fn warp_retires_both_windman_layers() {
    use saito_battle::kinds::navi_warp::{self, Warp};

    let mut b = operator_battle("windman");
    let navi = b.player(0).unwrap();
    let warp = navi_warp::spawn(&mut b, navi, Warp::Out).unwrap();
    let mut layers = None;
    for _ in 0..16 {
        step(&mut b, 0, 0);
        if b.objects.is_allocated(warp) {
            let image = b.objects.get(warp);
            if let (Some(one), Some(two)) = (image.related[1], image.second_overlay) {
                layers = Some((one, two));
            }
        }
        if let Some((one, two)) = layers
            && !b.objects.is_allocated(one) && !b.objects.is_allocated(two)
        {
            return;
        }
    }
    panic!("warp did not create and release both layers: {layers:?}");
}

#[test]
fn escape_forfeit_hides_worn_layers_and_barrier_visuals() {
    for name in ["bass", "fireman", "knightman", "windman"] {
        let template = STARTER_FOLDER_TOML.replace("megaman", name);
        for side in 0..2u8 {
            let mut b = start_battle(&template, 7);
            advance_to_fight(&mut b);
            let navi = b.player(side).unwrap();
            let first = b.objects.get(navi).related[1]
                .unwrap_or_else(|| panic!("{name} side {side} should wear a primary layer"));
            let second = b.objects.get(navi).second_overlay;
            let barrier = b.objects.get(navi).actor.and_then(|a| b.actors.get(a).barrier_visual);
            assert!(b.visible_to(first, 0) && b.visible_to(first, 1), "{name} side {side} primary layer visible before escape");

            let mut input = [PlayerTick::buttons(0); 2];
            input[side as usize].escape = true;
            b.tick(&input, TickEvents::default());

            let mut reached_draw = false;
            for _ in 0..180 {
                step(&mut b, 0, 0);
                if b.escape_forfeit.is_some_and(|ef| ef.phase >= 3) {
                    reached_draw = true;
                    break;
                }
            }
            assert!(reached_draw, "{name} side {side} did not reach Draw banner phase");
            for viewer in 0..2u8 {
                assert!(!b.visible_to(navi, viewer), "{name} side {side} navi still visible to viewer {viewer}");
                assert!(!b.visible_to(first, viewer), "{name} side {side} primary layer still visible to viewer {viewer}");
                if let Some(layer) = second {
                    assert!(!b.visible_to(layer, viewer), "{name} side {side} second overlay still visible to viewer {viewer}");
                }
                if let Some(vis) = barrier
                    && b.objects.is_allocated(vis)
                {
                    assert!(!b.visible_to(vis, viewer), "{name} side {side} barrier visual still visible to viewer {viewer}");
                }
            }
            let other = b.player(side ^ 1).unwrap();
            let other_first = b.objects.get(other).related[1].unwrap();
            assert!(b.visible_to(other, 0) && b.visible_to(other, 1), "{name} side {side} opponent must stay visible");
            assert!(b.visible_to(other_first, 0) && b.visible_to(other_first, 1), "{name} side {side} opponent layer must stay visible");
        }
    }
}

#[test]
fn operator_specials_land_once_and_release_the_button_on_either_side() {
    use saito_battle::collision::{f1, timer};
    for (name, damage) in [("bass", 140), ("shadowman", 100), ("junkman", 100), ("metalman", 60)] {
        for (side, seat) in [(0, "left"), (1, "right")] {
            // One JunkMan only. The mirror match can put the victim into
            // invincibility from a 10-damage scrap before the press lands.
            let desc = STARTER_FOLDER_TOML
                .replace(&format!("[{seat}]\nnavi = \"megaman\""), &format!("[{seat}]\nnavi = \"{name}\""))
                .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
            let mut b = start_battle(&desc, 7);
            advance_to_fight(&mut b);
            let victim = b.player(1 - side).unwrap();
            let c = b.objects.get(victim).collision.unwrap();
            b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
            b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 600;
            let hp = b.objects.get(victim).hp;
            step(&mut b, if side == 0 { keys::R } else { 0 }, if side == 1 { keys::R } else { 0 });
            let ticks = if name == "junkman" { 220 } else { 460 };
            for _ in 0..ticks {
                step(&mut b, 0, 0);
            }
            assert_eq!(b.real_op_hud[side as usize].unwrap().stance, 0, "{name} side {side}");
            assert_eq!(hp - b.objects.get(victim).hp, damage, "{name} side {side}");
        }
    }
}

#[test]
fn bass_burst_occupies_the_center_then_returns_and_cannot_land_on_a_body() {
    use saito_battle::collision::{f1, timer};
    for blocked in [false, true] {
        let mut b = operator_battle("bass");
        if blocked {
            b.real_op_tactics[1].distance = 1;
            for _ in 0..32 {
                step(&mut b, 0, 0);
            }
        }
        let own = b.player(0).unwrap();
        let target = b.player(1).unwrap();
        assert_eq!(b.objects.get(target).panel.x == 4, blocked);
        let c = b.objects.get(target).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let before = b.objects.get(target).hp;
        let mut landed = false;
        let mut home = None;
        for tick in 0..350 {
            step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
            let o = b.objects.get(own);
            if o.anim == 10 {
                home.get_or_insert((o.panel.x, o.panel.y));
            }
            if o.anim == 15 {
                assert_eq!((o.panel.x, o.panel.y), (4, 2));
                assert_eq!(home, Some((o.future_panel.x, o.future_panel.y)));
                landed = true;
            }
            if home.is_some() && o.anim == 3 {
                assert_eq!(home, Some((o.panel.x, o.panel.y)));
                break;
            }
        }
        assert!(home.is_some());
        assert_ne!(landed, blocked);
        assert_eq!(before - b.objects.get(target).hp, if blocked { 0 } else { 140 });
    }
}

#[test]
fn guard_offsets_follow_br4j_for_every_operator_on_both_sides() {
    let Some(path) = std::env::var_os("SAITO_EXE45_ROM") else { return };
    let rom = std::fs::read(path).unwrap();
    for (index, (name, _, _)) in OPERATORS.into_iter().enumerate() {
        let id = if index < 13 { index } else { index + 2 };
        let offset = 0xb61d4 + id * 2;
        let desc = STARTER_FOLDER_TOML.replace("megaman", name);
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let guard = b.content.defs.chip_by_key("guard1").unwrap();
        for side in 0..2 {
            assert!(b.hands[side].push_real_op(guard, 10, 0, 0));
        }
        let mut raised = [false; 2];
        for _ in 0..150 {
            step(&mut b, 0, 0);
            for side in 0..2 {
                let user = b.objects.get(b.player(side).unwrap());
                let Some(shield) = user.related[0] else { continue };
                if b.local_kind_key(shield) != "guard-shield" || b.objects.sprite(shield).id.is_none() {
                    continue;
                }
                let pos = b.objects.get(shield).pos;
                let dir = if side == 0 { 1 } else { -1 };
                assert_eq!((pos.x - user.pos.x) >> 16, dir * i32::from(rom[offset]), "{name} side {side}");
                assert_eq!(pos.y, user.pos.y);
                assert_eq!((pos.z - user.pos.z) >> 16, i32::from(rom[offset + 1]), "{name} side {side}");
                raised[side as usize] = true;
            }
            if raised == [true; 2] { break }
        }
        assert_eq!(raised, [true; 2], "{name}");
    }
}

#[test]
fn elecman_sends_one_homing_ball_instead_of_three_row_hits() {
    use saito_battle::collision::{f1, timer};

    let mut b = operator_battle("elecman");
    let enemy = b.player(1).unwrap();
    let c = b.objects.get(enemy).collision.unwrap();
    b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
    b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
    let hp = b.objects.get(enemy).hp;
    let mut launch = None;
    let mut hit = None;
    for tick in 0..350 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        let mut balls = b.objects.in_order().filter(|&r| b.local_kind_key(r) == "thunder/ball");
        if let Some(ball) = balls.next() {
            assert_eq!(balls.next(), None);
            if launch.is_none() {
                launch = Some(tick);
                assert_eq!(b.objects.get(ball).pos.z >> 16, 20);
                assert_eq!(b.objects.get(enemy).hp, hp);
            }
        }
        if b.objects.get(enemy).hp < hp && hit.is_none() {
            hit = Some(tick);
            assert_ne!(b.collision.get(c).status_timers[timer::PARALYZE], 0);
        }
    }
    assert!(hit.unwrap() > launch.unwrap() + 30);
    assert_eq!(hp - b.objects.get(enemy).hp, 60);
}

fn bass_rapid_battle(side: u8) -> Battle {
    // Shoot an unshielded opponent so flinch and flash remain observable.
    let seat = if side == 0 { "left" } else { "right" };
    let desc = STARTER_FOLDER_TOML
        .replace(&format!("[{seat}]\nnavi = \"megaman\""), &format!("[{seat}]\naction_l = \"shield\"\nnavi = \"bass\""))
        .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    let mut b = start_battle(&desc, 7);
    advance_to_fight(&mut b);
    b
}

#[test]
fn bass_rapid_flinches_without_mercy_flash() {
    use saito_battle::collision::{f1, timer};
    for side in 0..2 {
        let mut b = bass_rapid_battle(side);
        let target = b.player(1 - side).unwrap();
        let c = b.objects.get(target).collision.unwrap();
        let mut hp = b.objects.get(target).hp;
        let mut hits = 0;
        let mut flinched = false;
        for tick in 0..200 {
            let press = if tick == 0 { keys::L } else { 0 };
            step(&mut b, if side == 0 { press } else { 0 }, if side == 1 { press } else { 0 });
            let col = b.collision.get(c);
            let after = b.objects.get(target).hp;
            if after < hp {
                assert_eq!(hp - after, 9, "side {side}, tick {tick}");
                hits += 1;
                hp = after;
            }
            flinched |= col.f1 & f1::FLINCHING != 0;
            assert_eq!(col.status_timers[timer::FLASH], 0, "side {side}, tick {tick}");
            assert_eq!(col.f1 & (f1::FLASHING | f1::INVISIBLE), 0);
        }
        assert!(flinched && hits > 1, "side {side}: {hits} hits");
    }
}

#[test]
fn bass_rapid_keeps_its_variant_and_pairs_each_muzzle_flash_with_two_bursts() {
    use saito_content_api::{AssetKind, keys::local};
    for side in 0..2 {
        let mut b = bass_rapid_battle(side);
        let user = b.player(side).unwrap();
        let mut flashes = Vec::new();
        let mut bursts = 0;
        let mut shots = 0;
        for tick in 0..260 {
            let input = if tick == 0 { keys::L } else { 0 };
            step(&mut b, if side == 0 { input } else { 0 }, if side == 1 { input } else { 0 });
            for r in b.objects.in_order() {
                let obj = b.objects.get(r);
                if b.local_kind_key(r) == "bass/shot" && obj.timer == 1 {
                    assert_eq!(obj.action, 2);
                    shots += 1;
                }
                let s = b.objects.sprite(r);
                let Some(id) = s.id.filter(|_| s.steps == 1) else { continue };
                match local(b.content.assets.name(AssetKind::Sprite, id.0).unwrap()) {
                    "rapid-burst" => bursts += 1,
                    "hit-sparks" if s.anim == 8 => {
                        let p = b.objects.get(user).pos;
                        let dx = ((obj.pos.x - p.x) >> 16) * if side == 0 { 1 } else { -1 };
                        let dz = (obj.pos.z - p.z) >> 16;
                        assert!((10..=42).contains(&dx) && (25..=56).contains(&dz));
                        flashes.push((dx, dz));
                    }
                    _ => {}
                }
            }
        }
        assert_eq!((shots, flashes.len(), bursts), (16, 8, 16), "side {side}");
        assert!(flashes.windows(2).any(|pair| pair[0] != pair[1]));
    }
}

#[test]
fn aqua_shot_arcs_two_panels_then_cracks_only_the_landing_panel() {
    use saito_battle::collision::{f1, timer};
    let desc = STARTER_FOLDER_TOML.replace("megaman", "aquaman")
        .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    for side in 0..2 {
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let user = b.player(side).unwrap();
        let victim = b.player(1 - side).unwrap();
        let c = b.objects.get(victim).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 400;
        let hp = b.objects.get(victim).hp;
        let mut flight = Vec::new();
        let mut warn_at = None;
        let mut warnings = Vec::new();
        let mut landing = None;
        for tick in 0..170 {
            let input = if tick == 0 { keys::R } else { 0 };
            step(&mut b, if side == 0 { input } else { 0 }, if side == 1 { input } else { 0 });
            if let Some(w) = b.objects.in_order().find(|&r| b.local_kind_key(r) == "operator/aqua-warning") {
                let marker = b.objects.get(w);
                assert_eq!(marker.alliance, side);
                assert!(marker.collision.is_none());
                warnings.push((flight.len(), marker.timer, marker.panel));
            }
            if let Some(r) = b.objects.in_order().find(|&r| b.local_kind_key(r) == "operator/aqua-shot") {
                assert_eq!(b.objects.sprite(r).look.hflip, side == 1);
                let o = b.objects.get(r);
                if o.action == 4 {
                    landing = Some(o.panel);
                } else if landing.is_none() {
                    assert_eq!(b.objects.get(victim).hp, hp);
                    let dir = if side == 0 { 1 } else { -1 };
                    if o.timer == 10 {
                        warn_at = Some(o.panel);
                    }
                    flight.push(((o.pos.x - b.objects.get(user).pos.x) * dir, o.pos.z));
                }
            }
        }
        assert_eq!(flight.len(), 20);
        assert!(flight.windows(2).all(|pair| pair[1].0 - pair[0].0 == 0x2cccc && pair[1].1 < pair[0].1));
        let p = landing.unwrap();
        assert_eq!(warnings.len(), 21, "{warnings:?}");
        assert_eq!((warnings[0].0, warnings[0].1), (10, 20));
        assert_eq!(warnings[20].1, 0);
        assert!(warnings.iter().all(|&(_, _, cell)| Some(cell) == warn_at && cell.y == p.y));
        let panel = |x| b.game_rules().panels.name(b.field.panel(x, p.y).unwrap().kind);
        assert_eq!(panel(p.x), "cracked");
        assert_eq!(panel(if side == 0 { p.x + 1 } else { p.x - 1 }), "normal");
        assert_eq!(hp - b.objects.get(victim).hp, 60);
    }
}

#[test]
fn real_op_avoids_aqua_warnings_when_choosing_a_step() {
    use saito_battle::{kinds, object::Vec3};
    use saito_content_api::SpawnAt;
    let mut b = start_battle(&STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-1\""), 7);
    advance_to_fight(&mut b);
    let player = b.player(0).unwrap();
    let enemy = b.player(1).unwrap();
    let marker = b.content.defs.kind_by_key("operator/aqua-warning").unwrap();
    // From (2,2) to (3,1) there are two possible first steps. Warn
    // one at a time. Both sides' warning bits exclude step candidates.
    for (col, row, side, expected) in [(3, 2, 0, (2, 1)), (2, 1, 1, (3, 2))] {
        let mut game = b.clone();
        let (x, y) = kinds::player::panel_coordinates(col, row);
        let w = kinds::spawn(&mut game, marker, SpawnAt::End, Vec3 { x, y, z: 0 }, [0; 4]).unwrap();
        game.objects.get_mut(w).alliance = side;
        step(&mut game, 0, 0);
        game.real_op_tactics[0].distance = 1;
        game.objects.get_mut(enemy).panel.y = 1;
        let mut first = None;
        for _ in 0..20 {
            step(&mut game, 0, 0);
            let dst = game.objects.get(player).future_panel;
            if (dst.x, dst.y) != (2, 2) {
                first = Some((dst.x, dst.y));
                break;
            }
        }
        assert_eq!(first, Some(expected), "warning at ({col},{row})");
    }
}

#[test]
fn target_shader_fades_for_31_ticks_and_restarts_on_cursor_movement() {
    use saito_battle::tactics::TacticsPhase;
    let desc = STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-25\"");
    let mut b = start_battle(&desc, 7);
    for _ in 0..300 {
        step(&mut b, 0, 0);
        if b.tactics.as_ref().is_some_and(|t| t.sides[0].phase == TacticsPhase::Target) {
            break;
        }
    }
    let enemy = b.player(1).unwrap();
    let rock = b.field.objects.slots[6].unwrap();
    assert_eq!(b.tactics_highlighted_target(0), Some((enemy, 0)));
    for level in (1..=30).rev().chain((1..=31).rev()) {
        step(&mut b, 0, 0);
        assert_eq!(b.tactics_highlighted_target(0), Some((enemy, level * 0x421)));
    }
    let mut replay = b.clone();
    for game in [&mut b, &mut replay] {
        // Inputs reach the menu after the match's input delay.
        for _ in 0..5 {
            let (_, prior) = game.tactics_highlighted_target(1).unwrap();
            step(game, keys::DOWN, 0);
            let next = if prior == 0x421 { 0x7fff } else { prior - 0x421 };
            assert_eq!(game.tactics_highlighted_target(1), Some((game.player(0).unwrap(), next)));
            if game.tactics_highlighted_target(0).unwrap().0 == rock {
                break;
            }
        }
        assert_eq!(game.tactics_highlighted_target(0), Some((rock, 30 * 0x421)));
        for _ in 0..5 {
            step(game, keys::A, 0);
            if game.tactics_highlighted_target(0).is_none() {
                break;
            }
        }
        assert_eq!(game.tactics_highlighted_target(0), None);
    }
}

#[test]
fn heavy_operators_jump_for_35_ticks_and_restore_their_collision_on_landing() {
    use saito_battle::collision::f1;
    for name in ["knightman", "woodman"] {
        let mut b = operator_battle(name);
        let user = b.player(0).unwrap();
        let c = b.objects.get(user).collision.unwrap();
        let start = b.objects.get(user).pos;
        b.real_op_tactics[0].distance = 1;
        for _ in 0..30 {
            step(&mut b, 0, 0);
            if b.objects.get(user).anim == 4 {
                break;
            }
        }
        let dest = b.objects.get(user).future_panel;
        assert_eq!((dest.x, dest.y), (3, 2), "{name}");
        let mut replay = None;
        for t in 0..=51 {
            if t > 0 {
                step(&mut b, if t == 1 { keys::R } else { 0 }, 0);
            }
            let o = b.objects.get(user);
            let col = b.collision.get(c);
            assert_eq!(b.field.panel(3, 2).unwrap().reserver, (t < 41).then_some(user), "{name} t={t}");
            assert_eq!(col.f1 & f1::MOVING != 0, t < 50);
            assert_eq!(col.f1 & f1::FLOATSHOE != 0, (7..41).contains(&t));
            assert_eq!(col.region.is_none(), (7..41).contains(&t));
            assert_eq!(
                o.anim,
                if t < 41 {
                    4
                } else if t < 51 {
                    3
                } else {
                    0
                }
            );
            let n = (t - 6).clamp(0, 35);
            assert_eq!(o.pos.z, n * (35 - n) * 0x4000);
            assert_eq!(o.pos.x - start.x, if t < 41 { n * 0x12492 } else { 40 << 16 });
            if t == 24 {
                replay = Some(b.clone());
            }
        }
        // BR4J 0x0800C7F2 + 0x0800D60E + 0x080B87B8: pressing R mid-jump buffers REQ_R
        // until Idle after landing (charge stays 0 during the jump), whereas an already-armed
        // stance before takeoff keeps charging throughout the jump.
        let digest_51 = b.digest();
        assert_eq!(b.actors.get(b.player_actor(0).unwrap()).charge_counter, 0, "{name}: mid-jump R does not charge before landing");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{name}: mid-jump R stays deferred until Idle");
        let mut replay = replay.unwrap();
        for _ in 25..=51 {
            step(&mut replay, 0, 0);
        }
        assert_eq!(digest_51, replay.digest());
        for _ in 0..5 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "{name}: buffered R activates on Idle after landing");
        assert!(b.actors.get(b.player_actor(0).unwrap()).charge_counter > 0, "{name}: charging starts after landing");
        // Verify pre-armed stance charges continuously across an actual 52-tick jump.
        let mut armed = operator_battle(name);
        let armed_user = armed.player(0).unwrap();
        step(&mut armed, keys::R, 0);
        step(&mut armed, 0, 0);
        assert!(armed.actors.get(armed.player_actor(0).unwrap()).charge_counter > 0, "{name}: armed before jump");
        // Flag the panel ahead as threatened so `run_attack_ai` triggers a dodge jump while charging.
        let mut jumped = false;
        let mut charge_at_takeoff = 0u16;
        for _ in 0..30 {
            let p = armed.objects.get(armed_user).panel;
            if let Some(panel) = armed.field.panel_mut(p.x + 1, p.y) {
                panel.flags |= 0x1000_0000;
            }
            step(&mut armed, 0, 0);
            if armed.objects.get(armed_user).anim == 4 {
                jumped = true;
                charge_at_takeoff = armed.actors.get(armed.player_actor(0).unwrap()).charge_counter;
                break;
            }
        }
        assert!(jumped, "{name}: pre-armed navi must actually start a jump");
        for _ in 0..40 {
            step(&mut armed, 0, 0);
        }
        assert!(
            armed.actors.get(armed.player_actor(0).unwrap()).charge_counter >= charge_at_takeoff + 35,
            "{name}: pre-armed charge must keep advancing while airborne (start={charge_at_takeoff}, now={})",
            armed.actors.get(armed.player_actor(0).unwrap()).charge_counter
        );
    }
}

#[test]
fn knightman_throws_with_l_and_swings_with_r() {
    use saito_battle::collision::{f1, timer};
    for (input, kind, anim, damage) in
        [(keys::L, "operator/knight-ball", 10, 100), (keys::R, "operator/knight-spin", 15, 200)]
    {
        let mut b = operator_battle("knightman");
        let user = b.player(0).unwrap();
        let worn = b.objects.get(user).related[1].unwrap();
        let enemy = b.player(1).unwrap();
        if input == keys::R {
            b.real_op_tactics[0].distance = 1;
            b.real_op_tactics[1].distance = 1;
            for _ in 0..32 {
                step(&mut b, 0, 0);
            }
        }
        let c = b.objects.get(enemy).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let hp = b.objects.get(enemy).hp;
        let mut positions = Vec::new();
        let mut hidden = 0;
        for tick in 0..420 {
            step(&mut b, if tick == 0 { input } else { 0 }, 0);
            if !b.visible_to(worn, 0) {
                hidden += 1;
            }
            if let Some(r) = b.objects.in_order().find(|&r| b.local_kind_key(r) == kind) {
                let o = b.objects.get(r);
                assert_eq!(o.anim, 19);
                assert_eq!(b.objects.get(user).anim, anim);
                assert!(!b.visible_to(worn, 0));
                if positions.is_empty() {
                    use saito_battle::kinds::player::{NaviAction, set_navi_action};
                    let mut interrupted = b.clone();
                    set_navi_action(&mut interrupted, user, NaviAction::Flinch);
                    interrupted.objects.get_mut(user).phase_init = 0;
                    step(&mut interrupted, 0, 0);
                    assert!(interrupted.visible_to(worn, 0));
                }
                let p = b.objects.get(user).pos;
                positions.push(((o.pos.x - p.x) >> 16, (o.pos.y - p.y) >> 16, o.pos.z >> 16));
            }
        }
        assert_eq!(hp - b.objects.get(enemy).hp, damage);
        assert!(b.visible_to(worn, 0));
        if input == keys::L {
            assert_eq!(hidden, 85);
            assert_eq!(positions[0], (44, 0, 42));
            assert!(positions.iter().any(|&(x, _, _)| x > 160));
        } else {
            assert_eq!(hidden, 58);
            assert_eq!(positions[7], (0, 30, 16));
            assert_eq!(positions[15], (30, 0, 16));
            assert_eq!(positions[23], (0, -30, 16));
        }
    }
}

#[test]
fn plantman_warns_before_the_vine_grows_and_paralyzes_once() {
    use saito_battle::collision::{f1, timer};
    let mut b = operator_battle("plantman");
    let user = b.player(0).unwrap();
    let enemy = b.player(1).unwrap();
    let c = b.objects.get(enemy).collision.unwrap();
    b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
    b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
    let hp = b.objects.get(enemy).hp;
    let p = b.objects.get(enemy).panel;
    let mut start = None;
    let mut caught = false;
    let mut second = false;
    for tick in 0..210 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        if b.objects.get(user).anim == 15 {
            start.get_or_insert(tick);
        }
        let Some(t) = start.map(|s| tick - s) else { continue };
        let marker = b.objects.in_order().find(|&r| b.local_kind_key(r) == "operator/panel-warning");
        assert_eq!(marker.is_some(), (36..=46).contains(&t), "t={t}");
        let vine = b.objects.in_order().find(|&r| b.local_kind_key(r) == "operator/plant-vine");
        let grass = b.game_rules().panels.name(b.field.panel(p.x, p.y).unwrap().kind) == "grass";
        assert_eq!(grass, t >= 45);
        if t < 45 {
            assert!(vine.is_none());
            assert_eq!(b.objects.get(enemy).hp, hp);
        }
        if let Some(r) = vine {
            assert_eq!(b.objects.get(r).panel, p);
            second |= b.objects.get(r).anim == 1;
        }
        caught |= b.collision.get(c).status_timers[timer::PARALYZE] > 0;
    }
    assert!(caught && second);
    assert_eq!(hp - b.objects.get(enemy).hp, 40);
    assert!(!b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/plant-vine"));
}

#[test]
fn thunderman_cloud_patrols_from_the_top_and_paralyzes_on_contact_without_damage() {
    use saito_battle::collision::{f1, timer};
    for side in 0..2 {
        let seat = if side == 0 { "left" } else { "right" };
        let desc = STARTER_FOLDER_TOML
            .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"")
            .replace(&format!("[{seat}]\nnavi = \"megaman\""), &format!("[{seat}]\nnavi = \"thunderman\""));
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let cloud = b.objects.in_order().find(|&r| b.local_kind_key(r) == "operator/thunder-cloud").unwrap();
        let o = b.objects.get(cloud);
        assert_eq!(o.alliance, side);
        assert_eq!((o.panel.x, o.panel.y), (if side == 0 { 2 } else { 5 }, 1));
        let enemy = b.player(1 - side).unwrap();
        let hp = b.objects.get(enemy).hp;
        let c = b.objects.get(enemy).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let victim = b.objects.get_mut(enemy);
        victim.panel.y = 3;
        victim.future_panel = victim.panel;
        victim.pos.y = saito_battle::kinds::player::panel_coordinates(victim.panel.x, 3).1;
        b.update_collision_panels(enemy);
        let mut contact = false;
        for _ in 0..215 {
            step(&mut b, 0, 0);
            let o = b.objects.get(cloud);
            if b.collision.get(c).status_timers[timer::PARALYZE] > 0 {
                assert_eq!(o.panel, b.objects.get(enemy).panel);
                contact = true;
                break;
            }
        }
        assert!(contact, "side {side}");
        assert_eq!(b.objects.get(enemy).hp, hp);
    }
}

#[test]
fn woodman_leaps_in_place_then_warns_and_raises_one_set_of_towers() {
    use saito_battle::collision::{f1, timer};
    let mut b = operator_battle("woodman");
    let user = b.player(0).unwrap();
    let enemy = b.player(1).unwrap();
    let hp = b.objects.get(enemy).hp;
    let c = b.objects.get(enemy).collision.unwrap();
    b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
    b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
    let p = b.objects.get(user).panel;
    let mut start = None;
    let mut replay = None;
    for tick in 0..250 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        let o = b.objects.get(user);
        if o.anim == 4 {
            start.get_or_insert(tick);
        }
        let Some(t) = start.map(|s| tick - s) else { continue };
        if t <= 89 {
            let col = b.collision.get(o.collision.unwrap());
            assert_eq!(o.panel, p);
            assert_eq!(b.field.panel(p.x, p.y).unwrap().reserver, (t < 60).then_some(user));
            assert_eq!(col.f1 & f1::MOVING != 0, t < 60);
            assert_eq!(col.f1 & f1::FLOATSHOE != 0, (7..60).contains(&t));
            assert_eq!(col.region.is_none(), (7..60).contains(&t));
            let n = if (7..60).contains(&t) { t - 6 } else { 0 };
            assert_eq!(o.pos.z, n * (55 - n) * 0x8000, "t={t}");
            assert_eq!(
                o.anim,
                match t {
                    0..=32 => 4,
                    33..=59 => 15,
                    60..=66 => 7,
                    67..=88 => 10,
                    _ => 0,
                },
                "t={t}"
            );
        }
        if t == 33 {
            replay = Some(b.clone());
        }
        if t <= 110 {
            let mut positions = Vec::new();
            for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "woodman/tower") {
                let tower = b.objects.get(r);
                assert_eq!((tower.element, tower.damage), (4, 80));
                assert_eq!(b.collision.get(tower.collision.unwrap()).hit_mod_base, 3);
                assert_eq!(b.visible_to(r, 0), t == 110, "t={t}");
                assert!(!positions.contains(&tower.panel));
                positions.push(tower.panel);
            }
            if t < 79 {
                assert!(positions.is_empty());
            } else {
                assert!((3..=4).contains(&positions.len()));
                assert!(positions.contains(&b.objects.get(enemy).panel));
                assert_eq!(
                    positions.len(),
                    b.objects.in_order().filter(|&r| b.local_kind_key(r) == "operator/panel-warning").count()
                );
            }
        }
        if t == 120 {
            let mut replay = replay.unwrap();
            for _ in 34..=120 {
                step(&mut replay, 0, 0);
            }
            assert_eq!(b.digest(), replay.digest());
            assert_eq!(hp - b.objects.get(enemy).hp, 80);
            return;
        }
    }
    panic!("WoodMan did not finish the high jump");
}

#[test]
fn woodman_machine_gun_fires_three_traveling_wood_rounds() {
    use saito_battle::collision::{f1, timer};
    for side in 0..2 {
        let seat = if side == 0 { "left" } else { "right" };
        let desc = STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"").replace(
            &format!("[{seat}]\nnavi = \"megaman\""),
            &format!("[{seat}]\naction_l = \"shield\"\nnavi = \"woodman\""),
        );
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let user = b.player(side).unwrap();
        let enemy = b.player(1 - side).unwrap();
        let c = b.objects.get(enemy).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let hp = b.objects.get(enemy).hp;
        let mut start = None;
        let mut launches = Vec::new();
        let sign = if side == 0 { 1 } else { -1 };
        for tick in 0..220 {
            let key = if tick == 0 { keys::L } else { 0 };
            if side == 0 {
                step(&mut b, key, 0);
            } else {
                step(&mut b, 0, key);
            }
            let o = b.objects.get(user);
            if o.anim == 18 {
                start.get_or_insert(tick);
            }
            let Some(t) = start.map(|s| tick - s) else { continue };
            if t <= 56 {
                assert_eq!(o.anim == 18, t < 56, "t={t}");
            }
            if t <= 11 {
                assert_eq!(b.objects.sprite(user).steps, 1);
            }
            for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "flying-shot") {
                let shot = b.objects.get(r);
                assert_eq!((shot.element, shot.damage), (4, 30));
                assert_eq!(shot.vel.x, sign * 0x40000);
                assert_eq!(shot.pos.z, 0x200000);
                if shot.pos.x - o.pos.x == sign * 0x240000 {
                    launches.push(t);
                }
            }
            if t <= 26 {
                assert_eq!(b.objects.get(enemy).hp, hp);
            }
        }
        assert_eq!(launches, [11, 28, 45]);
        assert_eq!(hp - b.objects.get(enemy).hp, 90);
    }
}

#[test]
fn woodman_chip_keeps_its_own_tower_count_and_hit_modifier() {
    let mut b = fight_with("woodman");
    for _ in 0..360 {
        step(&mut b, 0, 0);
        let mut count = 0;
        for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "woodman/tower") {
            let tower = b.objects.get(r);
            assert_eq!(b.collision.get(tower.collision.unwrap()).hit_mod_base, 1);
            assert_eq!(tower.damage, 130);
            count += 1;
        }
        if count > 0 {
            assert!((4..=5).contains(&count));
            assert!(!b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/panel-warning"));
            return;
        }
    }
    panic!("WoodMan chip did not raise any towers");
}

fn stationary_target(name: &str) -> Battle {
    use saito_battle::collision::{f1, timer};
    let mut b = operator_battle(name);
    let c = b.objects.get(b.player(1).unwrap()).collision.unwrap();
    b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
    b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 600;
    b
}

#[test]
fn junkman_starts_with_trash_and_releases_one_every_120_ticks_on_either_side() {
    use saito_battle::collision::f1;
    for (side, seat) in [(0, "left"), (1, "right")] {
        let desc = STARTER_FOLDER_TOML
            .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"")
            .replace(&format!("[{seat}]\nnavi = \"megaman\""), &format!("[{seat}]\nnavi = \"junkman\""));
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let mut launches = Vec::new();
        let mut broken = None;
        let mut start_x = 0;
        for t in 0..=360 {
            if t > 0 { step(&mut b, 0, 0); }
            for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "operator/junk-trash") {
                let o = b.objects.get(r);
                if o.timer == 1 {
                    launches.push(t);
                    assert_eq!((o.alliance, o.panel.x, o.hp, o.damage, o.stamina), (side, 2 + side * 3, 1, 10, 128));
                    start_x = o.pos.x;
                    if t == 0 { broken = Some((b.clone(), r)); }
                }
                if t % 120 < 21 {
                    assert_eq!(o.pos.x, start_x);
                    assert_eq!(o.anim, u8::from(t % 120 >= 7));
                } else if t % 120 == 21 {
                    let dx = (o.pos.x - start_x) * (1 - 2 * i32::from(side));
                    assert!(matches!(dx, 0x20000 | 0x30000 | 0x3c000));
                }
            }
        }
        assert_eq!(launches, [0, 120, 240, 360]);
        let (mut b, r) = broken.unwrap();
        let c = b.objects.get(r).collision.unwrap();
        b.collision.get_mut(c).acc.element_damage[0] = 1;
        step(&mut b, 0, 0);
        let o = b.objects.get(r);
        assert_eq!((o.hp, o.anim, o.vel.x.abs()), (10, 2, 0xc000));
        assert_ne!(b.collision.get(c).f1 & f1::GUARD, 0);
        b.collision.get_mut(c).acc.element_damage[0] = 10;
        step(&mut b, 0, 0);
        assert!(!b.objects.is_allocated(r) || b.local_kind_key(r) != "operator/junk-trash");
    }
}

#[test]
fn junk_press_holds_the_last_frame_until_recovery_or_interruption() {
    use saito_battle::kinds::player::{NaviAction, set_navi_action};
    let mut b = stationary_target("junkman");
    let user = b.player(0).unwrap();
    let mut frames = 0;
    for tick in 0..225 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        let hand = b.objects.in_order().find(|&r| b.local_kind_key(r) == "operator/junk-press");
        assert_eq!(hand.is_some(), b.objects.get(user).anim == 15);
        if let Some(r) = hand {
            frames += 1;
            assert_eq!(b.objects.get(r).timer, frames.min(26));
            assert!(b.visible_to(r, 0));
            if frames == 35 {
                let mut interrupted = b.clone();
                set_navi_action(&mut interrupted, user, NaviAction::Flinch);
                interrupted.objects.get_mut(user).phase_init = 0;
                step(&mut interrupted, 0, 0);
                assert!(!interrupted.objects.in_order().any(|q| interrupted.local_kind_key(q) == "operator/junk-press"));
            }
        }
    }
    assert_eq!(frames, 50);
}

#[test]
fn ice_and_napalm_bombs_fly_before_impact_and_replay_midair() {
    for (name, input, kind, anim, delay, flight, damage) in [
        ("iceman", keys::R, "operator/ice-bomb", 6, 9, 50, 70),
        ("napalmman", keys::R, "operator/napalm-bomb", 7, 21, 45, 120),
        ("napalmman", keys::L, "operator/fire-bomb", 10, 2, 60, 90),
    ] {
        let mut b = stationary_target(name);
        let enemy = b.player(1).unwrap();
        let user = b.player(0).unwrap();
        let hp = b.objects.get(enemy).hp;
        let mut start = None;
        let mut snapshot = None;
        let mut shots = Vec::new();
        let mut impacts = Vec::new();
        let mut flame = None;
        for tick in 0..300 {
            step(&mut b, if tick == 0 { input } else { 0 }, 0);
            if b.objects.get(user).anim == anim { start.get_or_insert(tick); }
            let Some(t) = start.map(|s| tick - s - delay) else { continue };
            for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == kind) {
                let o = b.objects.get(r);
                if i32::from(o.timer) == flight - 1 && o.action == 0 {
                    shots.push(t);
                    assert_eq!(o.damage, damage);
                    assert!(o.pos.z > 48 << 16);
                }
                if o.action == 4 && o.timer == (if input == keys::L { 18 } else if name == "iceman" { 0 } else { 4 }) {
                    assert_eq!(o.pos.z, 0);
                    impacts.push(t);
                }
            }
            if t == 24 { snapshot = Some((b.clone(), tick)); }
            if t <= flight {
                assert_eq!(hp - b.objects.get(enemy).hp, if t == flight { damage } else { 0 }, "{kind} t={t}");
            }
            if name == "iceman" {
                if t == 0 {
                    assert!(b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/panel-warning" && b.objects.get(r).timer2 == 4));
                }
                if t == flight {
                    assert_eq!(b.objects.in_order().filter(|&r| b.local_kind_key(r) == "operator/ice-pillar").count(), 3);
                }
                for y in 1..=3 {
                    let kind = b.game_rules().panels.name(b.field.panel(5, y).unwrap().kind);
                    assert_eq!(kind == "ice", t >= flight + 25, "t={t} row {y}");
                }
            } else if input == keys::R && t == flight - 2 {
                assert!(b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/panel-warning" && b.objects.get(r).timer2 == 15));
            } else if b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/bomb-flame") {
                flame.get_or_insert(t);
            }
        }
        if input == keys::L {
            assert_eq!(shots, [0, 17]);
            assert_eq!(impacts, [60, 77]);
            assert_eq!(flame, Some(96));
        } else {
            assert_eq!(shots, [0]);
            assert_eq!(impacts, [flight]);
        }
        let (mut replay, tick) = snapshot.unwrap();
        for _ in tick + 1..300 { step(&mut replay, 0, 0); }
        assert_eq!(b.digest(), replay.digest());
    }
}

#[test]
fn numberman_die_only_hits_on_the_final_burst() {
    let mut b = stationary_target("numberman");
    let enemy = b.player(1).unwrap();
    let hp = b.objects.get(enemy).hp;
    let mut face = 0;
    let mut start = None;
    let mut release = None;
    let mut count = None;
    for tick in 0..270 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        if b.objects.get(b.player(0).unwrap()).anim == 6 { start.get_or_insert(tick); }
        if let Some(r) = b.objects.in_order().find(|&r| b.local_kind_key(r) == "dice") {
            let o = b.objects.get(r);
            release.get_or_insert(tick);
            if let Some(c) = o.collision { assert!(b.collision.get(c).region.is_none()); }
            if o.action == 8 && o.anim < 6 {
                count.get_or_insert(tick);
                face = u16::from(o.anim + 1);
            }
        }
        if b.objects.get(enemy).hp != hp {
            assert_eq!(tick - count.unwrap(), 61);
            assert_eq!(release.unwrap() - start.unwrap(), 10);
            assert_eq!(hp - b.objects.get(enemy).hp, 30 * face);
            return;
        }
    }
    panic!("die never burst");
}

#[test]
fn searchman_marks_once_and_fires_five_shots_ten_ticks_apart() {
    let mut b = stationary_target("searchman");
    let user = b.player(0).unwrap();
    let enemy = b.player(1).unwrap();
    let mut mark = None;
    let mut shots = Vec::new();
    for t in 0..220 {
        step(&mut b, if t == 0 { keys::R } else { 0 }, 0);
        if b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/scope-mark") {
            mark.get_or_insert(t);
        }
        for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "serchman/shot") {
            assert_eq!(b.objects.get(user).anim, 10);
            assert_eq!(b.objects.get(r).panel, b.objects.get(enemy).panel);
            shots.push(t - mark.unwrap());
        }
    }
    assert_eq!(shots, [25, 35, 45, 55, 65]);
}

#[test]
fn woodman_does_not_commit_the_landing_before_takeoff() {
    use saito_battle::collision::{f1, timer};
    use saito_battle::kinds::player::NaviAction;
    let mut b = operator_battle("woodman");
    let user = b.player(0).unwrap();
    let origin = b.objects.get(user).panel;
    b.real_op_tactics[0].distance = 1;
    for _ in 0..30 {
        step(&mut b, 0, 0);
        if matches!(b.actors.get(b.player_actor(0).unwrap()).navi_action, NaviAction::Content(_)) {
            assert_eq!(b.objects.get(user).future_panel, origin);
            let c = b.objects.get(user).collision.unwrap();
            b.collision.get_mut(c).f1 |= f1::IMMOBILIZED;
            b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 10;
            step(&mut b, 0, 0);
            assert_eq!(b.objects.get(user).future_panel, origin);
            assert_eq!(b.objects.get(user).panel, origin);
            assert_eq!(b.field.panel(3, 2).unwrap().reserver, None);
            return;
        }
    }
    panic!("no deferred jump");
}

#[test]
fn fireman_roars_four_times_during_the_flame() {
    use saito_battle::SoundCue;
    use saito_content_api::{AssetKind, keys::local};
    let mut b = stationary_target("fireman");
    let user = b.player(0).unwrap();
    let mut start = None;
    let mut sounds = Vec::new();
    let mut columns = std::collections::BTreeSet::new();
    for tick in 0..240 {
        step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
        if b.objects.get(user).anim == 15 && start.is_none() {
            start = Some(tick);
            b.objects.get_mut(user).flip = 1;
        }
        for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "fireman/flame") {
            let o = b.objects.get(r);
            assert_eq!(o.flip, 0);
            columns.insert(o.panel.x);
        }
        for cue in b.sound_cues_for(0) {
            if let SoundCue::Effect(id) = cue
                && local(b.content.assets.name(AssetKind::Sound, id.0).unwrap()) == "roar"
            {
                sounds.push(tick - start.unwrap());
            }
        }
    }
    assert_eq!(sounds, [11, 27, 43, 59]);
    assert_eq!(columns.len(), 3);
}

#[test]
fn chip_throws_release_on_tick_nine() {
    for (chip, kind) in [
        ("minibomb", "bomb"), ("energbom", "bomb"), ("megenbom", "bomb"), ("darkbomb", "bomb"),
        ("blkbomb", "blkbomb/bomb"), ("bugbomb", "bugbomb/bomb"), ("geyser", "geyser/bomb"),
        ("seekbom1", "seekbom/bomb"), ("seekbom2", "seekbom/bomb"), ("seekbom3", "seekbom/bomb"),
        ("binder1", "binder/binder"), ("binder2", "binder/binder"), ("binder3", "binder/binder"),
        ("ball", "ball/ball"), ("vdoll", "vdoll/doll"),
    ] {
        let mut b = fight_with(chip);
        let user = b.player(0).unwrap();
        let mut start = None;
        let mut release = None;
        for tick in 0..150 {
            step(&mut b, 0, 0);
            if b.objects.get(user).anim == 6 {
                start.get_or_insert(tick);
            }
            if b.objects.in_order().any(|r| b.local_kind_key(r) == kind) {
                release = Some(tick);
                break;
            }
        }
        assert!(start.is_some(), "{chip} never started");
        assert_eq!(release, start.map(|t| t + 9), "{chip}");
    }
}

#[test]
fn minibomb_uses_alliance_for_both_release_and_flight_even_when_turned_around() {
    for (side, direction) in [(0, 1), (1, -1)] {
        let mut base = open_field();
        let chip = base.content.defs.chip_by_key("minibomb").unwrap();
        assert!(base.hands[side as usize].push_real_op(chip, base.content.chip(chip).damage, 0, 0));
        let user = base.player(side).unwrap();
        for _ in 0..90 {
            step(&mut base, 0, 0);
            if base.objects.get(user).anim == 6 { break; }
        }
        assert_eq!(base.objects.get(user).anim, 6);
        for flip in 0..=1 {
            let mut b = base.clone();
            b.objects.get_mut(user).flip = flip;
            for _ in 0..9 { step(&mut b, 0, 0); }
            let r = b.objects.in_order().find(|&r| b.local_kind_key(r) == "bomb").unwrap();
            let o = b.objects.get(r);
            let p = b.objects.get(user).pos;
            assert_eq!(o.pos.x - p.x, direction * ((4 << 16) + 0x2e666));
            assert_eq!(o.vel.x, direction * 0x2e666);
            assert_eq!(o.pos.z - p.z, (48 << 16) + 0x20666 - 0x2800);
        }
    }
}

#[test]
fn throws_that_choose_a_landing_panel_ignore_the_users_flip() {
    for (chip, kind) in [
        ("blkbomb", "blkbomb/bomb"), ("bugbomb", "bugbomb/bomb"), ("geyser", "geyser/bomb"),
        ("ball", "ball/ball"), ("vdoll", "vdoll/doll"),
    ] {
        let mut base = fight_with(chip);
        let user = base.player(0).unwrap();
        for _ in 0..90 {
            step(&mut base, 0, 0);
            if base.objects.get(user).anim == 6 { break; }
        }
        assert_eq!(base.objects.get(user).anim, 6, "{chip}");
        let flight = |flip| {
            let mut b = base.clone();
            b.objects.get_mut(user).flip = flip;
            for _ in 0..14 { step(&mut b, 0, 0); }
            assert_eq!(b.objects.get(user).flip, flip, "{chip}");
            let r = b.objects.in_order().find(|&r| b.local_kind_key(r) == kind).expect(chip);
            let o = b.objects.get(r);
            (o.pos.x, o.vel.x, o.flip)
        };
        assert_eq!(flight(0), flight(1), "{chip}");
    }
}

#[test]
fn barrier_and_aura_visual_offsets_match_br4j_per_navi_tables() {
    for (navi, chip, exp_dx, exp_dz) in [
        ("shadowman", "barrier", 0, 20),
        ("shadowman", "lifeaura", 0, 32),
        ("iceman", "barrier", 3, -3),
        ("iceman", "lifeaura", 3, 0),
        ("bass", "lifeaura", 0, 13),
    ] {
        let desc = STARTER_FOLDER_TOML.replace("megaman", navi);
        for side in 0..2u8 {
            let mut b = start_battle(&desc, 7);
            advance_to_fight(&mut b);
            let id = b.content.defs.chip_by_key(chip).unwrap();
            assert!(b.hands[side as usize].push_real_op(id, 0, 0, 0));
            let user = b.player(side).unwrap();
            let mut visual = None;
            for _ in 0..100 {
                step(&mut b, 0, 0);
                visual = b.objects.in_order().find(|&r| {
                    b.local_kind_key(r) == "barrier-visual" && b.objects.get(r).alliance == side
                });
                if visual.is_some() {
                    break;
                }
            }
            let v = visual.unwrap_or_else(|| panic!("{navi} {chip} side {side} barrier-visual"));
            let op = b.objects.get(user).pos;
            let vp = b.objects.get(v).pos;
            let sign = if side == 0 { 1 } else { -1 };
            assert_eq!((vp.x - op.x) >> 16, sign * exp_dx, "{navi} {chip} side {side} dx");
            assert_eq!((vp.y - op.y) >> 16, -2, "{navi} {chip} side {side} dy");
            assert_eq!((vp.z - op.z) >> 16, exp_dz - 2, "{navi} {chip} side {side} dz");
        }
    }
}

#[test]
fn status_mark_bugchain_bugcurse_and_elem_offsets_match_br4j_tables() {
    // 1. status_mark table (BR4J 0x080AB394)
    let b0 = start_battle(STARTER_FOLDER_TOML, 7);
    let c = &b0.content;
    for (navi, expected) in [
        ("megaman", (8, 50)),
        ("windman", (-4, 74)),
        ("aquaman", (0, 40)),
        ("shadowman", (0, 84)),
        ("iceman", (4, 41)),
        ("bass", (10, 64)),
    ] {
        let n = c.defs.navi_by_key(navi).unwrap();
        let id = c.identity(c.navi(n).identity);
        assert_eq!(id.status_mark, Some(expected), "{navi} status_mark");
    }

    // 2. BugChain mark (BR4J 0x080AF9F4): ShadowMan (+4, +26), Bass (+9, +20)
    {
        let desc = STARTER_FOLDER_TOML
            .replacen("megaman", "shadowman", 1)
            .replacen("megaman", "bass", 1);
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let id = b.content.defs.chip_by_key("bugchain").unwrap();
        assert!(b.hands[0].push_real_op(id, 0, 0, 0));
        let mut marks = Vec::new();
        for _ in 0..100 {
            step(&mut b, 0, 0);
            marks = b.objects.in_order().filter(|&r| b.local_kind_key(r) == "bugchain/mark").collect();
            if marks.len() == 2 {
                break;
            }
        }
        assert_eq!(marks.len(), 2);
        for (side, exp_dx, exp_dz) in [(0u8, 4, 26), (1u8, 9, 20)] {
            let m = marks.iter().copied().find(|&r| b.objects.get(r).alliance == side).unwrap();
            let u = b.player(side).unwrap();
            let sign = if side == 0 { 1 } else { -1 };
            let mp = b.objects.get(m).pos;
            let up = b.objects.get(u).pos;
            assert_eq!((mp.x - up.x) >> 16, sign * exp_dx, "bugchain side {side} dx");
            assert_eq!((mp.z - up.z) >> 16, exp_dz, "bugchain side {side} dz");
        }
    }

    // 3. BugCurse (BR4J 0x080A427C): enemy WindMan (-4 * caster_sign, +24)
    {
        let desc = STARTER_FOLDER_TOML.replacen("megaman", "shadowman", 1).replacen("megaman", "windman", 1);
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let id = b.content.defs.chip_by_key("bugcurse").unwrap();
        assert!(b.hands[0].push_real_op(id, 0, 0, 0));
        let enemy = b.player(1).unwrap();
        let mut curse = None;
        for _ in 0..100 {
            step(&mut b, 0, 0);
            curse = b.objects.in_order().find(|&r| b.local_kind_key(r) == "bugcurse/curse");
            if curse.is_some() {
                break;
            }
        }
        let r = curse.expect("bugcurse/curse");
        let cp = b.objects.get(r).pos;
        let ep = b.objects.get(enemy).pos;
        assert_eq!((cp.x - ep.x) >> 16, -4, "bugcurse dx");
        assert_eq!((cp.z - ep.z) >> 16, 24, "bugcurse dz");
    }

    // 4. Elem flame (BR4J 0x080B77EC): ShadowMan (-7, 57)
    {
        let desc = STARTER_FOLDER_TOML.replacen("megaman", "shadowman", 1);
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let id = b.content.defs.chip_by_key("elemflar").unwrap();
        assert!(b.hands[0].push_real_op(id, 100, 0, 0));
        let mut flame = None;
        for _ in 0..120 {
            step(&mut b, 0, 0);
            flame = b.objects.in_order().find(|&r| b.local_kind_key(r) == "elem/flame");
            if flame.is_some() {
                break;
            }
        }
        let r = flame.expect("elem/flame");
        let fp = b.objects.get(r).pos;
        assert_eq!(fp.z >> 16, 57, "ShadowMan elem/flame z");
    }
}

#[test]
fn navi_chip_warps_keep_the_operators_layer_on_both_sides() {
    use saito_content_api::{AssetKind, keys::local};
    for (name, layer) in [("bass", "bass-cape"), ("fireman", "fireman-flame"), ("knightman", "knightman-ball")] {
        let template = STARTER_FOLDER_TOML.replace("megaman", name).replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
        for side in 0..2 {
            let mut b = start_battle(&template, 7);
            advance_to_fight(&mut b);
            let player = b.player(side).unwrap();
            let original = b.objects.get(player).related[1].unwrap();
            let chip = b.content.defs.chip_by_key("bass").unwrap();
            assert!(b.hands[side as usize].push_real_op(chip, 60, 0, 0));
            let mut seen = [false; 2];
            let mut bursts = 0;
            for tick in 0..540 {
                step(&mut b, 0, 0);
                for r in b.objects.in_order() {
                    let sprite = b.objects.sprite(r);
                    if sprite.steps == 1 && sprite.id.is_some_and(|id| {
                        local(b.content.assets.name(AssetKind::Sprite, id.0).unwrap()) == "rapid-burst"
                    }) {
                        bursts += 1;
                    }
                    if b.local_kind_key(r) != "navi-chip-warp" || !b.visible_to(r, side) {
                        continue;
                    }
                    let warp = b.objects.get(r);
                    let part = warp.related[1].unwrap_or_else(|| panic!("{name} side {side} missing warp layer at {tick}"));
                    assert_ne!(part, original);
                    assert_eq!(b.objects.get(part).related[0], Some(r));
                    assert_eq!(b.objects.get(part).pos, warp.pos);
                    let overlay = b.objects.sprite(part);
                    assert_eq!(local(b.content.assets.name(AssetKind::Sprite, overlay.id.unwrap().0).unwrap()), layer);
                    assert_eq!(overlay.anim, sprite.anim);
                    for viewer in 0..2 {
                        assert!(b.visible_to(part, viewer), "{name} side {side} hidden warp layer at {tick}");
                    }
                    seen[(sprite.anim - 3) as usize] = true;
                }
            }
            assert_eq!(seen, [true, true], "{name} side {side}");
            assert_eq!(bursts, 48);
            assert!(!b.is_dimmed() && b.visible_to(player, side) && b.visible_to(original, side));
            assert_eq!(b.objects.in_order().filter(|&r| b.local_kind_key(r) == "engine/form-overlay").count(), 2);
        }
    }
}

#[test]
fn forte_keeps_the_same_cape_frame_across_time_freezes_and_temporary_bodies() {
    let base = operator_battle("bass");
    let player = base.player(0).unwrap();
    let cape = base.objects.get(player).related[1].unwrap();
    for (key, copy) in [
        ("areagrab", None),
        ("magnum", Some("magnum/gunner")),
        ("popup", Some("popup/glow")),
        ("holydrem", Some("holydrem/stand-in")),
        ("bugcharg", Some("bugcharg/actor")),
        ("finalgun", Some("finalgunshot/actor")),
    ] {
        let mut b = base.clone();
        queue(&mut b, key);
        let mut frozen = false;
        let mut seen = false;
        for tick in 0..430 {
            step(&mut b, 0, 0);
            frozen |= b.is_dimmed();
            let body = b.objects.sprite(player);
            let layer = b.objects.sprite(cape);
            assert_eq!((layer.anim, layer.steps), (body.anim, body.steps), "{key} tick {tick}");
            if key == "finalgun" && charge_anim(&b, 0).is_some() {
                // The glow is effect 5. The body has no red tint during charge.
                assert_eq!(b.look_for(player, 0).color_shader, 0);
            }
            for r in b.objects.in_order() {
                if Some(b.local_kind_key(r)) != copy || !b.visible_to(r, 0) {
                    continue;
                }
                let part = b.objects.get(r).related[1].unwrap_or_else(|| panic!("missing cape {key} tick {tick}"));
                assert_ne!(part, cape);
                assert!(b.visible_to(part, 0), "{key} tick {tick}");
                assert_eq!(b.objects.sprite(part).id, layer.id);
                assert_eq!(b.objects.sprite(part).anim, b.objects.sprite(r).anim, "{key} tick {tick}");
                assert_eq!(b.objects.get(part).pos, b.objects.get(r).pos);
                seen = true;
            }
        }
        assert!(frozen && !b.is_dimmed(), "{key}");
        assert_eq!(seen, copy.is_some(), "{key}");
        assert_eq!(b.objects.in_order().filter(|&r| b.local_kind_key(r) == "engine/form-overlay").count(), 1);
    }
}

#[test]
fn giga_cannon_uses_the_operator_for_its_afterimage() {
    for key in ["gigacan1", "gigacan2", "gigacan3"] {
        let mut b = operator_battle("bass");
        let body = b.objects.sprite(b.player(0).unwrap()).id;
        queue(&mut b, key);
        let mut seen = false;
        for _ in 0..70 {
            step(&mut b, 0, 0);
            for r in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "engine/afterimage") {
                let sprite = b.objects.sprite(r);
                if sprite.anim == 9 {
                    assert_eq!(sprite.id, body, "{key}");
                    seen = true;
                }
            }
        }
        assert!(seen, "{key}");
    }
}

#[test]
fn slasher_strikes_an_existing_intruder_without_waiting_for_a() {
    let mut b = stationary_target("megaman");
    let enemy = b.player(1).unwrap();
    let pos = b.objects.get(enemy).panel;
    let hp = b.objects.get(enemy).hp;
    b.field.panel_mut(pos.x, pos.y).unwrap().alliance = 0;
    queue(&mut b, "slasher");
    for _ in 0..60 {
        step(&mut b, 0, 0);
    }
    assert_eq!(hp - b.objects.get(enemy).hp, 240);
}

#[test]
fn magnum_changes_knightmans_layer_from_aim_to_fire_during_the_freeze() {
    let mut b = operator_battle("knightman");
    queue(&mut b, "magnum");
    let mut poses = Vec::new();
    for _ in 0..360 {
        step(&mut b, 0, 0);
        for gunner in b.objects.in_order().filter(|&r| b.local_kind_key(r) == "magnum/gunner" && b.visible_to(r, 0)) {
            let layer = b.objects.get(gunner).related[1].unwrap();
            let anim = b.objects.sprite(gunner).anim;
            assert_eq!(b.objects.sprite(layer).anim, anim);
            if poses.last() != Some(&anim) {
                poses.push(anim);
            }
        }
    }
    assert_eq!(poses, [0, 0x10]);
}

#[test]
fn auto_charge_keeps_attack_stance_and_recharges_repeatedly() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};
    use saito_battle::setup::effects::{REAL_OP_AUTO_CHARGE_P1, REAL_OP_AUTO_CHARGE_P2};

    let count_attacks_side = |b: &mut Battle, side: u8, key: u16, ticks: usize| -> (usize, u8) {
        let p = b.player(side).unwrap();
        if side == 0 {
            step(b, key, 0);
        } else {
            step(b, 0, key);
        }
        let mut fired = 0usize;
        let mut in_attack = false;
        for _ in 0..ticks {
            step(b, 0, 0);
            let now = b.objects.get(p).actor.is_some_and(|id| {
                !matches!(
                    b.actors.get(id).navi_action,
                    NaviAction::Idle | NaviAction::Flinch | NaviAction::Engine(EngineAction::Move)
                )
            });
            if now && !in_attack {
                fired += 1;
            }
            in_attack = now;
        }
        (fired, b.real_op_hud[side as usize].unwrap().stance)
    };
    let count_attacks = |b: &mut Battle, key: u16, ticks: usize| count_attacks_side(b, 0, key, ticks);

    // Original default (Off): Roll fires once and drops stance.
    let mut off = stationary_target("roll");
    let (fired_off, stance_off) = count_attacks(&mut off, keys::R, 200);
    assert_eq!(fired_off, 1, "original rule fires charge attack once");
    assert_eq!(stance_off, 0, "original rule clears stance after firing");

    // Auto Charge P1 only: Roll (P1) re-fires repeatedly while P2 (without P2 bit) fires once and drops stance.
    let mut p1_only = stationary_target("roll");
    p1_only.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
    let (fired_on, stance_on) = count_attacks(&mut p1_only, keys::R, 240);
    assert!(fired_on >= 2, "auto charge should re-fire Roll Arrow automatically (got {fired_on})");
    assert_eq!(stance_on, 1, "auto charge must keep R stance active");
    step(&mut p1_only, keys::R, 0);
    for _ in 0..60 {
        step(&mut p1_only, 0, 0);
    }
    assert_eq!(p1_only.real_op_hud[0].unwrap().stance, 0, "pressing R again cancels auto charge");

    // Per-side isolation: P1 bit does NOT auto-charge P2, and P2 bit ONLY auto-charges P2.
    let mut p2_only = operator_battle("roll");
    p2_only.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P2;
    let (p1_fired, p1_stance) = count_attacks_side(&mut p2_only, 0, keys::R, 200);
    assert_eq!(p1_fired, 1, "P1 without P1 bit fires only once");
    assert_eq!(p1_stance, 0, "P1 without P1 bit drops stance");
    let (p2_fired, p2_stance) = count_attacks_side(&mut p2_only, 1, keys::R, 300);
    assert!(p2_fired >= 2, "P2 with P2 bit re-fires automatically (got {p2_fired})");
    assert_eq!(p2_stance, 1, "P2 with P2 bit keeps stance active");

    // Swapped binding (L = charge): Auto Charge follows skill kind, not the R button.
    let swapped = STARTER_FOLDER_TOML
        .replace("[left]", "[left]\naction_r = \"buster\"\naction_l = \"charge\"")
        .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    let mut b_swap = start_battle(&swapped, 7);
    advance_to_fight(&mut b_swap);
    b_swap.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
    let (fired_l, stance_l) = count_attacks(&mut b_swap, keys::L, 320);
    assert!(fired_l >= 2, "charge attack bound to L must also auto-recharge (got {fired_l})");
    assert_eq!(stance_l, 2, "L stance must remain active");

    // 2nd-slot ("shield") offensive charge skill: Bass's rapid volley on L auto-recharges.
    let mut bass = stationary_target("bass");
    bass.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
    let (fired_bass, stance_bass) = count_attacks(&mut bass, keys::L, 420);
    assert!(fired_bass >= 2, "2nd-slot attack charge (Bass rapid) must auto-recharge (got {fired_bass})");
    assert_eq!(stance_bass, 2, "2nd-slot attack charge must keep L stance active");

    // Check ProtoMan (uses `start_chip_attack(longswrd, 2)`) against a live moving opponent.
    let mut proto = operator_battle("protoman");
    proto.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
    let (fired_proto, stance_proto) = count_attacks(&mut proto, keys::R, 300);
    assert!(fired_proto >= 2, "ProtoMan sword must auto-recharge and fire repeatedly (got {fired_proto}, stance={stance_proto})");
    assert_eq!(stance_proto, 1, "ProtoMan R stance must stay active");

    // Check EVERY offensive charge skill across all 21 navis against a live opponent.
    let offensive: &[(&str, u16, usize)] = &[
        ("megaman", keys::R, 400),
        ("roll", keys::R, 300),
        ("gutsman", keys::R, 500),
        ("searchman", keys::R, 600),
        ("fireman", keys::R, 450),
        ("thunderman", keys::R, 600),
        ("protoman", keys::R, 350),
        ("numberman", keys::R, 450),
        ("metalman", keys::R, 500),
        ("metalman", keys::L, 600),
        ("junkman", keys::R, 550),
        ("aquaman", keys::R, 300),
        ("woodman", keys::R, 500),
        ("woodman", keys::L, 500),
        ("starman", keys::R, 400),
        ("shadowman", keys::R, 550),
        ("knightman", keys::R, 700),
        ("knightman", keys::L, 550),
        ("napalmman", keys::R, 700),
        ("napalmman", keys::L, 500),
        ("iceman", keys::R, 400),
        ("elecman", keys::R, 550),
        ("plantman", keys::R, 450),
        ("bass", keys::R, 750),
        ("bass", keys::L, 500),
    ];
    for &(navi, key, ticks) in offensive {
        let mut b = operator_battle(navi);
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        let (fired, stance) = count_attacks(&mut b, key, ticks);
        let a = b.actors.get(b.objects.get(p0).actor.unwrap());
        assert!(fired >= 2, "{navi} key={key:#x} must fire >= 2 times (got {fired}, stance={stance}, charge={})", a.charge_counter);
        assert_eq!(stance, if key == keys::R { 1 } else { 2 }, "{navi} key={key:#x} must keep stance");
    }
}

#[test]
fn auto_charge_excludes_defensive_wind_and_poltergeist_skills() {
    use saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1;

    let cases: &[(&str, u16, usize, &str)] = &[
        ("megaman", keys::L, 120, "guard"),
        ("roll", keys::L, 300, "barrier"),
        ("shadowman", keys::L, 260, "shadow invisibility"),
        ("windman", keys::R, 120, "wind suction"),
        ("windman", keys::L, 120, "wind fan"),
        ("junkman", keys::L, 260, "poltergeist"),
    ];
    for &(navi, key, ticks, label) in cases {
        let mut b = stationary_target(navi);
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        // Fight starts with gauge = 0x1500 (>= 0x0B00 cost for guard/barrier/shadow/winds).
        let pre_gauge = b.gauge_for(0);
        assert!(pre_gauge >= 0x0B00);
        let expected_stance = if key == keys::R { 1 } else { 2 };
        step(&mut b, key, 0);
        let mut executed_and_dropped = b.real_op_hud[0].unwrap().stance == 0 && b.gauge_for(0) < pre_gauge;
        if !executed_and_dropped {
            assert_eq!(b.real_op_hud[0].unwrap().stance, expected_stance, "{label}: stance activates");
            for _ in 0..ticks {
                step(&mut b, 0, 0);
                if b.real_op_hud[0].unwrap().stance == 0 {
                    executed_and_dropped = true;
                    break;
                }
            }
        }
        assert!(executed_and_dropped, "{label}: excluded skill must drop stance after firing even with Auto Charge On");
    }
}

#[test]
fn attack_ai_fires_on_poison_panels_matching_br4j() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};
    use saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1;

    // BR4J `IsPanelThreatened` (0x080255E8) only checks enemy attack/body/warning flags, not
    // poison panels. ProtoMan (dist=2) aims onto column 3, which is poison on `netbattle-55`,
    // and must fire normally both manually and under Auto Charge instead of dodging off in a loop.
    let desc = STARTER_FOLDER_TOML
        .replace("[left]\nnavi = \"megaman\"", "[left]\nnavi = \"protoman\"")
        .replace("[[round]]", "[[round]]\nstage = \"netbattle-55\"");

    for auto_charge in [false, true] {
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        if auto_charge {
            b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        }
        let p0 = b.player(0).unwrap();
        let mut fired = 0usize;
        let mut was_attack = false;
        for tick in 0..360 {
            step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
            let is_attack = b.objects.get(p0).actor.is_some_and(|id| {
                !matches!(
                    b.actors.get(id).navi_action,
                    NaviAction::Idle | NaviAction::Flinch | NaviAction::Engine(EngineAction::Move)
                )
            });
            if is_attack && !was_attack {
                fired += 1;
            }
            was_attack = is_attack;
        }
        if auto_charge {
            assert!(fired >= 2, "auto charge on poison stage must fire repeatedly (got {fired})");
            assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        } else {
            assert_eq!(fired, 1, "manual R on poison stage must fire instead of dodging forever");
            assert_eq!(b.real_op_hud[0].unwrap().stance, 0);
        }
    }
}

#[test]
fn marking_grants_invulnerability_green_glow_and_overrides_stance_pulse() {
    use saito_battle::collision::f1;

    let mut b = fight_with("marking");
    let me = b.player(0).unwrap();
    let other = b.player(1).unwrap();
    let hp_before = b.objects.get(me).hp;

    // Wait for Marking to activate (invulnerable flag + green shader).
    let mut saw_green = false;
    for _ in 0..80 {
        step(&mut b, 0, 0);
        let coll_id = b.objects.get(me).collision.unwrap();
        if b.collision.get(coll_id).f1 & f1::INVULNERABLE != 0 {
            // Even with R stance pressed, Marking takes precedence at BR4J 0x08024FF4
            // so the green invulnerability glow is not overwritten by blue pulse.
            step(&mut b, keys::R, 0);
            let shader = b.objects.sprite(me).look.color_shader;
            if (shader & 0x03E0) != 0 && (shader & 0x7C00) == 0 {
                saw_green = true;
                break;
            }
        }
    }
    assert!(saw_green, "Marking must grant invulnerability with green glow (not blue stance pulse)");

    // Enemy fires Cannon while Marking is active: player takes 0 damage.
    let cannon = b.content.defs.chip_by_key("cannon").unwrap();
    b.hands[1].push_real_op(cannon, 40, 0, 0);
    let y = b.objects.get(me).panel.y;
    b.objects.get_mut(other).panel.y = y;
    b.objects.get_mut(other).future_panel.y = y;
    for _ in 0..120 {
        step(&mut b, 0, 0);
    }
    assert_eq!(b.objects.get(me).hp, hp_before, "Marking invulnerability must block incoming damage");
}

#[test]
fn flinch_cancels_all_operated_modes_and_non_flinching_hits_keep_finalgun() {
    use saito_battle::kinds::player::NaviAction;

    // 1. BR4J 0x080113A0 -> 0x08024D1E: Flinch cancels CannonMode, CannonBallMode, SwordMode, and FinalGun.
    for (mode, weapon) in [
        ("cannonmode", "cannon"),
        ("ballmode", "ball"),
        ("swordmode", "longswrd"),
    ] {
        let mut b = fight_with(mode);
        let me = b.player(0).unwrap();
        let actor = b.player_actor(0).unwrap();
        let weapon_id = b.content.defs.chip_by_key(weapon).unwrap();
        // Wait until the mode has fired once so we know it is active.
        let mut active = false;
        for _ in 0..150 {
            step(&mut b, 0, 0);
            if b.actors.get(actor).attack.chip == Some(weapon_id) {
                active = true;
                break;
            }
        }
        assert!(active, "{mode} did not activate");
        // Trigger a flinch (Action 3 -> BR4J 0x08024D1E).
        saito_battle::kinds::player::set_navi_action(&mut b, me, NaviAction::Flinch);
        b.objects.get_mut(me).phase_init = 0;
        b.actors.get_mut(actor).attack.chip = None;
        for _ in 0..200 {
            step(&mut b, 0, 0);
            assert_ne!(
                b.actors.get(actor).attack.chip,
                Some(weapon_id),
                "{mode} must stay cancelled after flinch (BR4J 0x08024D1E)"
            );
        }
    }

    // 2. Non-flinching hit (MetalMan's native SuperArmor): does NOT enter Action 3/4/5,
    //    so FinalGun must NOT be cancelled!
    let mut b = operator_battle("metalman");
    let fg = b.content.defs.chip_by_key("finalgun").unwrap();
    assert!(b.hands[0].push_real_op(fg, 50, 0, 0));
    let me = b.player(0).unwrap();
    let other = b.player(1).unwrap();
    b.objects.get_mut(other).hp = 1000;
    for _ in 0..70 {
        step(&mut b, 0, 0);
    }
    let enemy_hit = b.content.defs.chip_by_key("protoman").unwrap();
    assert!(b.hands[1].push_real_op(enemy_hit, 100, 0, 0));
    let hp_before = b.objects.get(me).hp;
    for _ in 0..600 {
        step(&mut b, 0, 0);
    }
    assert!(b.objects.get(me).hp < hp_before, "SuperArmor navi must still take damage");
    assert_eq!(
        b.objects.get(other).hp,
        400,
        "Non-flinching damage must not cancel FinalGun (BR4J 0x08024D1E only runs on Flinch/Paralysis/Drag)"
    );
}

#[test]
fn finalgunshot_skips_knightman_layer_and_junkman_shadow_and_starts_in_anim_0a() {
    // 1. KnightMan (navi 17): BR4J 0x0809115A skips EquipNaviCopyLayer during FinalGunShot.
    let mut kb = operator_battle("knightman");
    let fg = kb.content.defs.chip_by_key("finalgun").unwrap();
    assert!(kb.hands[0].push_real_op(fg, 50, 0, 0));
    let mut saw_actor = false;
    let mut saw_init_anim_0a = false;
    for _ in 0..420 {
        step(&mut kb, 0, 0);
        for r in kb.objects.in_order() {
            let o = kb.objects.get(r);
            if kb.local_kind_key(r) == "finalgunshot/actor" {
                saw_actor = true;
                if o.anim == 0x0A {
                    saw_init_anim_0a = true;
                }
                assert!(
                    o.related[1].is_none(),
                    "FinalGunShot must skip KnightMan's mace layer (BR4J 0x0809115A)"
                );
            }
        }
    }
    assert!(saw_actor, "KnightMan FinalGunShot actor never spawned");
    assert!(saw_init_anim_0a, "FinalGunShot actor must start in anim 0x0A (BR4J 0x08091122)");

    // 2. JunkMan (navi 10): BR4J 0x08091112 / 0x08090F72 suppresses ground shadow.
    let mut jb = operator_battle("junkman");
    let fg = jb.content.defs.chip_by_key("finalgun").unwrap();
    assert!(jb.hands[0].push_real_op(fg, 50, 0, 0));
    let mut saw_junk_actor = false;
    for _ in 0..420 {
        step(&mut jb, 0, 0);
        for r in jb.objects.in_order() {
            if jb.local_kind_key(r) == "finalgunshot/actor" {
                saw_junk_actor = true;
                assert_eq!(
                    jb.objects.sprite(r).look.shadow,
                    saito_battle::object::sprite::Shadow::Hidden,
                    "FinalGunShot must suppress JunkMan's shadow (BR4J 0x08091112)"
                );
            }
        }
    }
    assert!(saw_junk_actor, "JunkMan FinalGunShot actor never spawned");
}

#[test]
fn swordmode_and_ballmode_adjust_horizontal_distance_per_br4j() {
    // 1. SwordMode: starting at back column (1, 2) must move directly to front-most column x=3
    // before swinging LongSwrd (never stand at x=1 swinging into empty air).
    let mut b = fight_with("swordmode");
    let p0 = b.player(0).unwrap();
    let actor = b.player_actor(0).unwrap();
    let longswrd = b.content.defs.chip_by_key("longswrd").unwrap();
    b.objects.get_mut(p0).panel = saito_battle::object::PanelPos { x: 1, y: 2 };
    b.objects.get_mut(p0).future_panel = saito_battle::object::PanelPos { x: 1, y: 2 };
    let mut swung_at = None;
    for _ in 0..180 {
        step(&mut b, 0, 0);
        if b.actors.get(actor).attack.chip == Some(longswrd) {
            swung_at = Some((b.objects.get(p0).panel.x, b.actors.get(actor).attack.hit_param));
            break;
        }
    }
    assert_eq!(swung_at, Some((3, 30)), "SwordMode must move to front column x=3 before swinging (hit_param=30)");

    // 2. CannonBallMode: with target at (6, 1) and Navi at (1, 2), must move to (3, 1)
    // (3 columns behind target in target's row) before throwing CannonBall.
    let mut b2 = fight_with("ballmode");
    let p0 = b2.player(0).unwrap();
    let p1 = b2.player(1).unwrap();
    let actor = b2.player_actor(0).unwrap();
    let ball = b2.content.defs.chip_by_key("ball").unwrap();
    b2.objects.get_mut(p0).panel = saito_battle::object::PanelPos { x: 1, y: 2 };
    b2.objects.get_mut(p0).future_panel = saito_battle::object::PanelPos { x: 1, y: 2 };
    b2.objects.get_mut(p1).panel = saito_battle::object::PanelPos { x: 6, y: 1 };
    b2.objects.get_mut(p1).future_panel = saito_battle::object::PanelPos { x: 6, y: 1 };
    let mut threw_at = None;
    for _ in 0..180 {
        step(&mut b2, 0, 0);
        if b2.actors.get(actor).attack.chip == Some(ball) {
            threw_at = Some((b2.objects.get(p0).panel.x, b2.objects.get(p0).panel.y));
            break;
        }
    }
    assert_eq!(threw_at, Some((3, 1)), "CannonBallMode must move to (target.x - 3*dir, target.y) before firing");
}

#[test]
fn gutsman_operator_hammer_does_not_break_guard_and_rocks_stay_on_enemy_area() {
    use saito_battle::collision::f1;
    use saito_battle::kinds::player::panel_coordinates;

    // 1. GutsMan operator hammer hitbox uses collision.attack (BR4J 0x080B9A26 / 0x080B9A38:
    //    r4 = 0x04050601 -> self_type 4 = attack, target 5 = hits_navis, spark 6 = heavy, region 1).
    let mut b = stationary_target("gutsman");
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    for (r, x, y) in [(p0, 3u8, 2u8), (p1, 4u8, 2u8)] {
        let o = b.objects.get_mut(r);
        o.panel = saito_battle::object::PanelPos { x, y };
        o.future_panel = o.panel;
        let (px, py) = panel_coordinates(x, y);
        o.pos.x = px;
        o.pos.y = py;
        b.update_collision_panels(r);
    }
    let hp_before = b.objects.get(p1).hp;
    let mut saw_hammer = false;
    step(&mut b, keys::R, 0);
    for _ in 0..220 {
        let c1 = b.objects.get(p1).collision.unwrap();
        b.collision.get_mut(c1).f1 |= f1::GUARD;
        step(&mut b, 0, 0);
        if b.objects.get(p0).anim == 10 {
            saw_hammer = true;
        }
    }
    assert!(saw_hammer, "GutsMan should execute operator hammer");
    assert_eq!(b.objects.get(p1).hp, hp_before, "GutsMan operator hammer must not break Guard (BR4J 0x080B9A38: self_type 4)");

    // 2. Even if Tactics targets an own-side RockCube, GutsMan's operator quake falling
    //    rocks target the opposing Navi + enemy panels only (BR4J 0x08097D4C).
    let mut b2 = stationary_target("gutsman");
    let p0 = b2.player(0).unwrap();
    // Stand at (1, 2) so RockCube spawns on own panel (2, 2).
    {
        let o0 = b2.objects.get_mut(p0);
        o0.panel = saito_battle::object::PanelPos { x: 1, y: 2 };
        o0.future_panel = o0.panel;
        let (px, py) = panel_coordinates(1, 2);
        o0.pos.x = px;
        o0.pos.y = py;
        b2.update_collision_panels(p0);
    }
    let rockcube = b2.content.defs.chip_by_key("rockcube").unwrap();
    b2.hands[0].push_real_op(rockcube, 0, 0, 0);
    let mut own_cube = None;
    for _ in 0..180 {
        step(&mut b2, 0, 0);
        if let Some(r) = b2.field.objects.slots[0..3].iter().flatten().copied().next() {
            own_cube = Some(r);
            break;
        }
    }
    let own_cube = own_cube.expect("own RockCube obstacle");
    assert!(b2.objects.get(own_cube).panel.x <= 3, "RockCube should be on own area");
    // Wait for RockCube's time-freeze dimming to finish before pressing R.
    for _ in 0..120 {
        if !b2.is_dimmed() {
            break;
        }
        step(&mut b2, 0, 0);
    }
    assert!(!b2.is_dimmed());
    b2.real_op_tactics[0].target = Some(own_cube);

    step(&mut b2, keys::R, 0);
    assert_eq!(b2.real_op_hud[0].unwrap().stance, 1);
    let mut rock_xs = Vec::new();
    for _ in 0..300 {
        step(&mut b2, 0, 0);
        for r in b2.objects.in_order() {
            if b2.local_kind_key(r) == "gutsman/rock" {
                let x = b2.objects.get(r).panel.x;
                if !rock_xs.contains(&(r, x)) {
                    rock_xs.push((r, x));
                }
            }
        }
    }
    assert_eq!(rock_xs.len(), 3, "GutsMan operator quake must spawn 3 falling rocks (BR4J 0x08097D4C)");
    for &(_, x) in &rock_xs {
        assert!(x >= 4, "GutsMan operator rocks must land only on enemy panels (x>=4), got x={x}");
    }
}

#[test]
fn real_op_confirm_and_shuffle_play_br4j_sfx() {
    use saito_battle::SoundCue;
    use saito_content_api::{AssetKind, keys::local};

    let mut b = open_field();
    let has_sound = |b: &Battle, expected: &str| {
        b.sound_cues_for(0).iter().any(|c| match c {
            SoundCue::Effect(id) => b.content.assets.name(AssetKind::Sound, id.0).is_some_and(|n| local(n) == expected),
            _ => false,
        })
    };

    // Normal chip confirm plays 0x1C2 (`real-op-chip`), not custom-ok (0x080).
    step(&mut b, keys::A, 0);
    assert!(has_sound(&b, "real-op-chip"), "A confirm must play real-op-chip (0x1C2)");
    assert!(!has_sound(&b, "custom-ok"), "A confirm must not play custom-ok (0x080)");

    // Press B to shuffle: BR4J StartController3Shuffle (0x080253AE) plays no extra confirm SFX,
    // and UpdateController3Shuffle (0x08025314) runs on the same frame, firing 0x1D2 (`real-op-shuffle`)
    // exactly 5 times on ticks 0, 10, 20, 30, 40 without ever playing `custom-pick`.
    b.sides[0].gauge = 0x1500;
    let mut shuffle_ticks = Vec::new();
    for t in 0..=55 {
        step(&mut b, if t == 0 { keys::B } else { 0 }, 0);
        assert!(
            !has_sound(&b, "custom-pick"),
            "B shuffle must not play custom-pick (tick {t})"
        );
        if has_sound(&b, "real-op-shuffle") {
            shuffle_ticks.push(t);
        }
    }
    assert_eq!(
        shuffle_ticks,
        vec![0, 10, 20, 30, 40],
        "Shuffle must play real-op-shuffle (0x1D2) 5 times starting on the B-press frame"
    );
    assert!(!b.real_op_hud[0].unwrap().shuffling, "shuffle must finish after 50 frames");
}

#[test]
fn exe45_timebomb_skips_0x80000_blocked_enemy_front_panels() {
    use saito_battle::collision::{CollisionId, f1, timer};
    use saito_battle::object::PanelPos;

    // BR4J 0x080ADE64 forbids 0x0F88_0080 (including bit 0x0008_0000) when selecting a free
    // panel in the enemy's front column; without 0x0008_0000, bomb.luau could pick a panel
    // that countdown.luau's appear() check later rejects with a smoke puff.
    let template = STARTER_FOLDER_TOML.replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    for seed in 1..=8u32 {
        let mut b = start_battle(&template, seed);
        advance_to_fight(&mut b);
        let bomb_kind = b.content.defs.kind_by_key("timebomb/countdown").expect("timebomb/countdown kind");
        // Place both navis face-to-face on the front line: left (3, 2), right (4, 2), keeping
        // side 1 immobilized on (4, 2) so it does not step onto (4, 3) before dimming starts.
        let (p0, p1) = (b.player(0).unwrap(), b.player(1).unwrap());
        for (p, x, y) in [(p0, 3, 2), (p1, 4, 2)] {
            let o = b.objects.get_mut(p);
            o.panel = PanelPos { x, y };
            o.future_panel = o.panel;
        }
        let c1 = b.objects.get(p1).collision.unwrap();
        b.collision.get_mut(c1).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c1).status_timers[timer::IMMOBILIZE] = 600;
        b.collision.get_mut(CollisionId(31)).self_flags = 0x0008_0000;
        b.collision.masks[1 * 8 + 4] |= 0x8000_0000 >> 31;
        b.collision.get_mut(CollisionId(30)).self_flags = 0x0400_0000;
        b.collision.masks[2 * 8 + 4] |= 0x8000_0000 >> 30;
        b.field.refresh(&b.content.rules().panels, &b.collision, 4, 1);
        b.field.refresh(&b.content.rules().panels, &b.collision, 4, 2);
        assert_ne!(b.field.flags(4, 1) & 0x0008_0000, 0);
        assert_ne!(b.field.flags(4, 2) & 0x0400_0000, 0);

        let timebomb = b.content.defs.chip_by_key("timebomb").unwrap();
        assert!(b.hands[0].push_real_op(timebomb, 150, 0, 0));
        let mut landed = None;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if let Some(pos) = b.objects.in_order().find_map(|r| {
                let o = b.objects.get(r);
                (o.kind == bomb_kind).then_some((o.panel.x, o.panel.y))
            }) {
                landed = Some(pos);
                break;
            }
        }
        assert_eq!(
            landed,
            Some((4, 3)),
            "seed {seed}: TimeBomb must avoid body at (4, 2) and 0x0008_0000 blocker at (4, 1) and land on (4, 3)"
        );
        // Advance past the 16-tick rise animation and confirm the bomb stays alive (no puff).
        for _ in 0..25 {
            step(&mut b, 0, 0);
        }
        let still_alive = b.objects.in_order().any(|r| {
            let o = b.objects.get(r);
            o.kind == bomb_kind && o.panel == PanelPos { x: 4, y: 3 }
        });
        assert!(still_alive, "seed {seed}: TimeBomb at (4, 3) must survive its rise animation");
    }
}

#[test]
fn exe45_redsun_and_bluemoon_use_br4j_fixed_damage() {
    let b = open_field();
    let redsun = b.content.defs.chip_by_key("redsun").expect("redsun");
    let bluemoon = b.content.defs.chip_by_key("bluemoon").expect("bluemoon");

    let rs_dmg = saito_battle::hand::chip_damage(&b, Some(redsun), 0);
    let bm_dmg = saito_battle::hand::chip_damage(&b, Some(bluemoon), 0);
    assert_eq!(rs_dmg, 300, "EXE4.5 RedSun deals fixed 300 damage (BR4J 0x0801ADD8)");
    assert_eq!(bm_dmg, 400, "EXE4.5 BlueMoonRay deals fixed 400 damage (BR4J 0x0801AE10)");
}

#[test]
fn operator_float_shoes_navis_do_not_get_air_shoes() {
    use saito_battle::collision::f1;

    let float_navis = ["roll", "windman", "metalman", "starman", "shadowman", "elecman", "bass"];
    for (name, _, _) in OPERATORS {
        let b = operator_battle(name);
        let s = &b.stats[0];
        let c = b.collision.get(b.objects.get(b.player(0).unwrap()).collision.unwrap());
        let expect_float = float_navis.contains(&name);
        let expect_air = name == "windman";
        assert_eq!(s.float_shoes, expect_float, "{name} float_shoes stat");
        assert_eq!(c.f1 & f1::FLOATSHOE != 0, expect_float, "{name} FLOATSHOE flag");
        assert_eq!(s.air_shoes, expect_air, "{name} air_shoes stat");
        assert_eq!(c.f1 & f1::AIRSHOE != 0, expect_air, "{name} AIRSHOE flag");
    }
}

#[test]
fn bass_dark_overload_lands_on_hole_breaks_guard_pierces_invis_and_lingers_ten_ticks() {
    use saito_battle::collision::{f1, timer};
    use saito_battle::field::PanelType;

    // 1. Dark Overload lands on (4, 2) even when it is broken (BR4J 0x080C0E88: require=0, exclude=0x0F800000),
    //    breaks Guard, pierces Invisible, and arms its 6 hitboxes for 10 ticks (BR4J 0x080C0FBC).
    for status_bit in [f1::GUARD, f1::INVISIBLE] {
        let mut b = operator_battle("bass");
        b.field.panel_mut(4, 2).unwrap().kind = PanelType(1); // broken panel
        let own = b.player(0).unwrap();
        let target = b.player(1).unwrap();
        let c = b.objects.get(target).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED | status_bit;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let before = b.objects.get(target).hp;
        let mut landed_on_hole = false;
        let mut saw_lingering_hitbox = false;
        for tick in 0..350 {
            let c = b.objects.get(target).collision.unwrap();
            b.collision.get_mut(c).f1 |= status_bit;
            step(&mut b, if tick == 0 { keys::R } else { 0 }, 0);
            let o = b.objects.get(own);
            if o.anim == 15 {
                assert_eq!((o.panel.x, o.panel.y), (4, 2));
                landed_on_hole = true;
            }
            for r in b.objects.in_order() {
                let ho = b.objects.get(r);
                if ho.alliance == 0 && ho.damage == 140 && ho.timer >= 5 {
                    saw_lingering_hitbox = true;
                }
            }
            if b.objects.get(target).hp < before && saw_lingering_hitbox {
                break;
            }
        }
        assert!(landed_on_hole, "Dark Overload must land on broken (4,2) per BR4J 0x080C0E88");
        assert!(saw_lingering_hitbox, "Dark Overload hitboxes must linger 10 ticks per BR4J 0x080C0FBC");
        assert_eq!(before - b.objects.get(target).hp, 140, "Dark Overload must pierce status_bit={status_bit:#x}");
    }
}

#[test]
fn metalman_blade_is_slash_not_piercing_or_breaking() {
    use saito_battle::collision::{f1, timer};

    for status_bit in [f1::GUARD, f1::INVISIBLE] {
        let mut b = stationary_target("metalman");
        let target = b.player(1).unwrap();
        let c = b.objects.get(target).collision.unwrap();
        b.collision.get_mut(c).f1 |= f1::IMMOBILIZED | status_bit;
        b.collision.get_mut(c).status_timers[timer::IMMOBILIZE] = 500;
        let before = b.objects.get(target).hp;
        let mut saw_blade = false;
        step(&mut b, keys::R, 0);
        for _ in 0..220 {
            let c = b.objects.get(target).collision.unwrap();
            b.collision.get_mut(c).f1 |= status_bit;
            step(&mut b, 0, 0);
            for r in b.objects.in_order() {
                if b.local_kind_key(r) == "operator/metal-blade" {
                    saw_blade = true;
                }
            }
        }
        assert!(saw_blade, "MetalMan should launch operator/metal-blade");
        assert_eq!(
            b.objects.get(target).hp,
            before,
            "Metal Blade (BR4J Attack 8F: self_type 7 = slash) must not bypass status_bit={status_bit:#x}",
        );
    }
}

#[test]
fn lr_input_cleared_by_chip_and_d5bc_attacks_matching_br4j() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};

    let is_attack = |b: &Battle, p: saito_battle::object::ObjectRef| {
        b.objects.get(p).actor.is_some_and(|id| {
            !matches!(
                b.actors.get(id).navi_action,
                NaviAction::Idle | NaviAction::Flinch | NaviAction::Paralysis | NaviAction::Drag | NaviAction::Engine(EngineAction::Move)
            )
        })
    };

    // 1. Battle Chip (Cannon -> BR4J 0x0800D5BC clears 0x603F): pressing R or L during
    //    attack frames must NOT activate stance mid-attack AND must be discarded on exit.
    for key in [keys::R, keys::L] {
        let mut b = stationary_target("megaman");
        let p0 = b.player(0).unwrap();
        queue(&mut b, "cannon");
        let mut entered = false;
        for _ in 0..40 {
            step(&mut b, 0, 0);
            if is_attack(&b, p0) {
                entered = true;
                break;
            }
        }
        assert!(entered, "Cannon must enter attack frames");
        step(&mut b, key, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "key={key:#x} must not activate stance mid-chip");
        assert_eq!(b.look_for(p0, 0).color_shader, 0, "no stance pulse mid-chip");
        // Wait for Cannon to exit back to Idle and run a few Idle ticks.
        let mut returned_idle = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if !is_attack(&b, p0) {
                returned_idle = true;
                break;
            }
        }
        assert!(returned_idle, "Cannon must finish");
        for _ in 0..5 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "BR4J 0x0800D5BC must wipe R/L pressed during Cannon (key={key:#x})");
        assert_eq!(b.actors.get(b.player_actor(0).unwrap()).charge_counter, 0);
    }

    // 2. Guard (BR4J Action 0x25 -> 0x0800D5BC): pressing R during Guard is wiped on exit.
    {
        let mut b = stationary_target("megaman");
        let p0 = b.player(0).unwrap();
        step(&mut b, keys::L, 0); // Guard fires immediately on Idle
        assert!(is_attack(&b, p0), "MegaMan Guard must be in attack frames");
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "R during Guard must not activate mid-Guard");
        for _ in 0..80 {
            step(&mut b, 0, 0);
        }
        assert!(!is_attack(&b, p0), "Guard must finish");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "BR4J 0x0800D5BC must wipe R pressed during Guard");
    }

    // 3. ProtoMan Sword (Action 0x0A -> 0x0800D5BC) and IceMan Ice (Action 0x88 -> 0x0800D5BC):
    //    pressing R during their attack frames is wiped on exit (with Auto Charge OFF).
    for navi in ["protoman", "iceman"] {
        let mut b = stationary_target(navi);
        let p0 = b.player(0).unwrap();
        step(&mut b, keys::R, 0);
        let mut entered = false;
        for _ in 0..200 {
            step(&mut b, 0, 0);
            if is_attack(&b, p0) {
                entered = true;
                break;
            }
        }
        assert!(entered, "{navi} R attack must fire");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi} drops stance on fire");
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi}: R mid-attack must not activate");
        let mut exited = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if !is_attack(&b, p0) {
                exited = true;
                break;
            }
        }
        assert!(exited, "{navi} attack must end");
        for _ in 0..5 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi}: BR4J 0x0800D5BC must wipe R pressed during attack");
    }

    // 4. Existing R stance + Battle Chip:
    //    - Pressing L during the chip (switch) is wiped by 0x0800D5BC -> stays R (1).
    //    - Pressing R during the chip (cancel 0x20000, outside 0x603F) survives -> cancels to 0 on Idle.
    for (mid_key, expected_after) in [(keys::L, 1u8), (keys::R, 0u8)] {
        let mut b = stationary_target("megaman");
        let p0 = b.player(0).unwrap();
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        queue(&mut b, "cannon");
        let mut entered = false;
        for _ in 0..40 {
            step(&mut b, 0, 0);
            if is_attack(&b, p0) {
                entered = true;
                break;
            }
        }
        assert!(entered);
        step(&mut b, mid_key, 0);
        // Mid-chip stance must not change yet.
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "mid_key={mid_key:#x} must not mutate stance during Cannon");
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if !is_attack(&b, p0) {
                break;
            }
        }
        step(&mut b, 0, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, expected_after, "after Cannon with mid_key={mid_key:#x}");
    }
}

#[test]
fn lr_input_deferred_to_idle_across_d5ec_weapon_attacks_matching_br4j() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};

    let is_attack = |b: &Battle, p: saito_battle::object::ObjectRef| {
        b.objects.get(p).actor.is_some_and(|id| {
            !matches!(
                b.actors.get(id).navi_action,
                NaviAction::Idle | NaviAction::Flinch | NaviAction::Paralysis | NaviAction::Drag | NaviAction::Engine(EngineAction::Move)
            )
        })
    };

    // Roll Arrow (0x2D) and MegaMan ChargedShot (0x24) end via BR4J 0x0800D5EC (clears 0x3F only):
    // pressing R mid-attack does NOT activate stance, pulse, or charge during the attack frames,
    // and pressing R twice mid-attack does NOT toggle it off; it activates cleanly on the first Idle tick.
    for navi in ["roll", "megaman"] {
        let mut b = stationary_target(navi);
        let p0 = b.player(0).unwrap();
        step(&mut b, keys::R, 0);
        let mut entered = false;
        for _ in 0..200 {
            step(&mut b, 0, 0);
            if is_attack(&b, p0) {
                entered = true;
                break;
            }
        }
        assert!(entered, "{navi} charge attack must fire");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0);
        // Press R twice during attack frames: must stay 0 throughout the attack and NOT toggle off.
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi}: no immediate stance mid-attack");
        assert_eq!(b.look_for(p0, 0).color_shader, 0, "{navi}: no blue pulse mid-attack");
        step(&mut b, 0, 0);
        if is_attack(&b, p0) {
            step(&mut b, keys::R, 0);
            assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi}: second R mid-attack still deferred");
        }
        // Wait for attack to exit to Idle (0x0800D5EC preserves 0x4000).
        let mut exited = false;
        for _ in 0..80 {
            if !is_attack(&b, p0) {
                exited = true;
                break;
            }
            assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi}: stance stays 0 until attack ends");
            assert_eq!(b.actors.get(b.player_actor(0).unwrap()).charge_counter, 0);
            step(&mut b, 0, 0);
        }
        assert!(exited);
        // First Idle tick consumes buffered REQ_R and arms charge; next tick begins charging.
        step(&mut b, 0, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "{navi}: buffered R activates on first Idle tick after D5EC");
        step(&mut b, 0, 0);
        assert!(b.actors.get(b.player_actor(0).unwrap()).charge_counter >= 1, "{navi}: charging starts after Idle arm");
    }
}

#[test]
fn flinch_paralysis_and_drag_stop_lr_and_auto_charge_matching_br4j() {
    use saito_battle::collision::{f1, timer};
    use saito_battle::kinds::player::{NaviAction, set_navi_action};
    use saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1;

    // 1. Flinch from a real hit (Cannon) stops active L/R stance both with Auto Charge OFF and ON.
    for auto_charge in [false, true] {
        let mut b = open_field();
        if auto_charge {
            b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        }
        let p0 = b.player(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        for _ in 0..15 {
            step(&mut b, 0, 0);
        }
        assert!(b.actors.get(b.player_actor(0).unwrap()).charge_counter > 0);
        // Enemy fires Cannon to flinch P1.
        let cannon = b.content.defs.chip_by_key("cannon").unwrap();
        assert!(b.hands[1].push_real_op(cannon, 40, 0, 0));
        let mut flinched = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if b.collision.get(c0).f1 & f1::FLINCHING != 0 {
                flinched = true;
                break;
            }
        }
        assert!(flinched, "P1 must flinch from Cannon (auto_charge={auto_charge})");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "Flinch must stop L/R (BR4J 0x080113A0 -> 0x08024D1E)");
        assert_eq!(b.actors.get(b.player_actor(0).unwrap()).charge_counter, 0);
        // After flinch finishes, stance must stay 0 (even with Auto Charge ON).
        for _ in 0..40 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "Auto Charge must stay stopped after flinch");
    }

    // 2. Non-flinch hit (SuperArmor) must NOT stop L/R or Auto Charge.
    {
        let mut b = open_field();
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::SUPERARMOR;
        let hp_before = b.objects.get(p0).hp;
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        let cannon = b.content.defs.chip_by_key("cannon").unwrap();
        assert!(b.hands[1].push_real_op(cannon, 40, 0, 0));
        let mut took_damage = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if b.objects.get(p0).hp < hp_before {
                took_damage = true;
                break;
            }
        }
        assert!(took_damage, "SuperArmor navi must take Cannon damage");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "Non-flinch hit must NOT stop L/R");
    }

    // 3. Paralysis and Drag also stop active L/R stance (BR4J 0x0801142A / 0x080114FE -> 0x08024D1E).
    for action in [NaviAction::Paralysis, NaviAction::Drag] {
        let mut b = stationary_target("megaman");
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        if action == NaviAction::Paralysis {
            b.collision.get_mut(c0).f1 |= f1::PARALYZED;
            b.collision.get_mut(c0).status_timers[timer::PARALYZE] = 30;
        }
        set_navi_action(&mut b, p0, action);
        b.objects.get_mut(p0).phase = 0;
        b.objects.get_mut(p0).phase_init = 0;
        step(&mut b, 0, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{action:?} must stop L/R");
    }

    // 4. L/R pressed DURING flinch recovery (after entry) does not activate during flinch,
    //    and activates on the first Idle tick after flinch ends (BR4J 0x0801140C clears 0x43F only).
    {
        let mut b = stationary_target("megaman");
        let p0 = b.player(0).unwrap();
        set_navi_action(&mut b, p0, NaviAction::Flinch);
        b.objects.get_mut(p0).phase = 0;
        b.objects.get_mut(p0).phase_init = 0;
        step(&mut b, 0, 0); // Flinch entry (runs interrupted)
        step(&mut b, keys::R, 0); // Press R during flinch recovery
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "R during flinch must not activate mid-flinch");
        for _ in 0..35 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "R pressed during flinch recovery activates on Idle");
    }
}

#[test]
fn auto_charge_respects_idle_charge_arm_and_d5bc_input_limits() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};
    use saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1;

    let is_attack = |b: &Battle, p: saito_battle::object::ObjectRef| {
        b.objects.get(p).actor.is_some_and(|id| {
            !matches!(
                b.actors.get(id).navi_action,
                NaviAction::Idle | NaviAction::Flinch | NaviAction::Paralysis | NaviAction::Drag | NaviAction::Engine(EngineAction::Move)
            )
        })
    };

    // 1. Even with Auto Charge ON, pressing R from neutral during a Battle Chip (D5BC)
    //    must NOT start Auto Charge.
    {
        let mut b = stationary_target("roll");
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        queue(&mut b, "cannon");
        for _ in 0..40 {
            step(&mut b, 0, 0);
            if is_attack(&b, p0) {
                break;
            }
        }
        assert!(is_attack(&b, p0));
        step(&mut b, keys::R, 0);
        for _ in 0..80 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "R during Cannon must not start Auto Charge");
    }

    let after_attack = |navi: &str, key| {
        let mut b = stationary_target(navi);
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        step(&mut b, key, 0);
        for _ in 0..200 {
            if is_attack(&b, p0) {
                break;
            }
            step(&mut b, 0, 0);
        }
        assert!(is_attack(&b, p0), "{navi} must fire");
        for _ in 0..160 {
            assert_eq!(b.actors.get(a0).charge_counter, 0, "{navi} must not charge mid-attack");
            step(&mut b, 0, 0);
            if !is_attack(&b, p0) {
                break;
            }
        }
        assert!(!is_attack(&b, p0), "{navi} attack must finish");
        b
    };

    // 2. D5EC preserves L/R, so the first Idle tick arms charge just like a buffered
    //    manual press. D5BC discards L/R and retains the 30-tick Auto Charge gap.
    for (navi, key, idle_ticks) in [
        ("roll", keys::R, 1),
        ("megaman", keys::R, 1),
        ("bass", keys::L, 1),
        ("protoman", keys::R, 30),
        ("iceman", keys::R, 30),
    ] {
        let mut b = after_attack(navi, key);
        let a0 = b.player_actor(0).unwrap();
        for tick in 1..=idle_ticks {
            step(&mut b, 0, 0);
            assert_eq!(b.actors.get(a0).charge_counter, 0, "{navi} charged early on tick {tick}");
            assert_eq!(b.actors.get(a0).charge_level, 0, "{navi} glowed early on tick {tick}");
        }
        step(&mut b, 0, 0);
        assert_eq!(b.actors.get(a0).charge_counter, 1, "{navi} must start charging on tick {}", idle_ticks + 1);
    }

    // 2b. Confirming a chip during cooldown or the next charge stops either continuation.
    for (navi, wait, charge) in [("iceman", 5, 0), ("iceman", 35, 5), ("roll", 5, 4)] {
        let mut b = after_attack(navi, keys::R);
        for _ in 0..wait {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.actors.get(b.player_actor(0).unwrap()).charge_counter, charge, "{navi} at tick {wait}");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        b.sides[0].gauge = 0x4000;
        step(&mut b, keys::A, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi} chip confirm must stop Auto Charge at tick {wait}");
        for _ in 0..80 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi} must stay stopped after chip use");
    }

    // 2c. A manual switch takes priority over either continuation.
    {
        let mut b = after_attack("bass", keys::L);
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "manual R switch activates immediately");
        step(&mut b, 0, 0);
        assert_eq!(b.actors.get(b.player_actor(0).unwrap()).charge_counter, 1);

        let mut b = after_attack("iceman", keys::R);
        b.sides[0].gauge = 0x4000;
        step(&mut b, keys::L, 0);
        assert!(is_attack(&b, b.player(0).unwrap()), "manual guard must start during the cooldown");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0);
    }

    // 2d. Disabling Auto Charge live must also stop continuations without a cooldown.
    for navi in ["roll", "iceman"] {
        let mut b = after_attack(navi, keys::R);
        b.setup.settings.effects &= !REAL_OP_AUTO_CHARGE_P1;
        step(&mut b, 0, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "{navi} must stop when disabled");
    }

    // Turning off Auto Charge mid-attack must leave a manual switch to the normal exit rules.
    for (navi, expected) in [("roll", 2), ("iceman", 0)] {
        let mut b = stationary_target(navi);
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        run_until_operator_action(&mut b, keys::R, 200);
        step(&mut b, keys::L, 0);
        b.setup.settings.effects &= !REAL_OP_AUTO_CHARGE_P1;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if !is_attack(&b, p0) {
                break;
            }
        }
        assert!(!is_attack(&b, p0));
        step(&mut b, 0, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, expected, "{navi} buffered L after disabling");
        assert!(!is_attack(&b, p0), "{navi} must not fire a discarded guard");
    }

    // 3. Pressing R during ProtoMan Sword (D5BC) while Auto Charge is ON sets REQ_CANCEL_R
    //    (0x20000, outside 0x603F), staying 1 mid-swing and cancelling cleanly on Idle.
    {
        let mut b = stationary_target("protoman");
        b.setup.settings.effects |= REAL_OP_AUTO_CHARGE_P1;
        let p0 = b.player(0).unwrap();
        step(&mut b, keys::R, 0);
        let mut started = false;
        for _ in 0..160 {
            step(&mut b, 0, 0);
            if is_attack(&b, p0) {
                started = true;
                break;
            }
        }
        assert!(started, "ProtoMan Sword must start");
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "cancel is deferred until Idle");
        for _ in 0..60 {
            step(&mut b, 0, 0);
            if !is_attack(&b, p0) {
                break;
            }
        }
        step(&mut b, 0, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "Auto Charge cancels on Idle after ProtoMan Sword");
    }

    // 4. BR4J 0x080B87B8 -> 0x080B87D0: pending R pressed on the same Idle tick as a queued
    //    reactive counter (ANTI_DAMAGE_TRIGGERED) is consumed into stance before the counter
    //    runs, so stance survives the counter's 0x0800D5BC exit.
    {
        use saito_battle::actor::request;
        let mut b = stationary_target("megaman");
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let antidmg = b.content.defs.chip_by_key("antidmg").unwrap();
        b.linked[0] = saito_battle::battle::LinkedRecord {
            chip: Some(antidmg),
            bonus: 0,
            damage: 100,
            owner: Some(p0),
            object: None,
        };
        b.actors.get_mut(a0).requests |= request::ANTI_DAMAGE_TRIGGERED;
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "REQ_R consumed before AntiDmg counter runs");
        for _ in 0..80 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "active stance survives AntiDmg counter");
    }

    // 5. BR4J 0x08024FF4: Blind/Confused (behaviour 7, 0x080B8864) preempts L/R stances
    //    (behaviours 2/10), suppressing stance pulse and stance firing while preserving
    //    `stance` so L/R resumes once Blind/Confused ends.
    {
        use saito_battle::collision::{f1, timer};
        let mut b = open_field();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        let c1 = b.objects.get(p1).collision.unwrap();
        b.collision.get_mut(c1).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c1).status_timers[timer::IMMOBILIZE] = 200;
        step(&mut b, keys::R, 0);
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1);
        // Apply Blind for 60 ticks: behaviour 7 suppresses R Charge Shot charging & blue stance pulse,
        // while keeping stance = 1 so R Charge resumes after Blind expires.
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 60;
        for _ in 0..40 {
            step(&mut b, 0, 0);
            assert_eq!(
                b.actors.get(b.player_actor(0).unwrap()).charge_counter,
                0,
                "Blind behaviour 7 must suppress R stance charge accumulation"
            );
            assert_eq!(b.look_for(p0, 0).color_shader, 0, "Blind behaviour 7 must suppress blue stance pulse");
        }
        assert_eq!(b.real_op_hud[0].unwrap().stance, 1, "Blind does not clear R stance");
    }
}

/// Start an open-field battle with `navi_name` on side 0 (all BusterUPs collected)
/// and a stationary MegaMan dummy on side 1, placed at `(p0_x, p0_y)` and `(p1_x, p1_y)`.
fn placed_operator_battle(navi_name: &str, p0_x: u8, p0_y: u8, p1_x: u8, p1_y: u8) -> Battle {
    use saito_battle::collision::{f1, timer};
    let mut b = operator_battle(navi_name);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    for (r, x, y) in [(p0, p0_x, p0_y), (p1, p1_x, p1_y)] {
        let (cx, cy) = saito_battle::kinds::player::panel_coordinates(x, y);
        let o = b.objects.get_mut(r);
        o.panel = saito_content_api::PanelPos { x, y };
        o.future_panel = o.panel;
        o.pos = saito_content_api::Vec3 { x: cx, y: cy, z: 0 };
        if let Some(c) = o.collision {
            b.collision.get_mut(c).panel = o.panel;
        }
    }
    let c1 = b.objects.get(p1).collision.unwrap();
    b.collision.get_mut(c1).f1 |= f1::IMMOBILIZED;
    b.collision.get_mut(c1).status_timers[timer::IMMOBILIZE] = 600;
    b
}

/// Trigger `action_key` (`keys::R` or `keys::L`) and step until the operator has
/// executed tick `t = 0` of its weapon action, returning `(start_tick, action_key)`.
fn run_until_operator_action(b: &mut Battle, key: u16, limit: usize) -> (usize, String) {
    use saito_battle::kinds::player::NaviAction;
    let a0 = b.player_actor(0).unwrap();
    for tick in 0..limit {
        step(b, if tick == 0 { key } else { 0 }, 0);
        if let NaviAction::Content(action_id) = b.actors.get(a0).navi_action {
            let name = b.content.defs.action(action_id).key.clone();
            if name.starts_with("operator/") {
                // `start_weapon` transitions `navi_action` during Idle; the next step runs `t = 0`.
                step(b, 0, 0);
                return (tick + 1, name);
            }
        }
    }
    panic!("operator action never started for key {key}");
}

#[test]
fn roll_arrow_matches_br4j_charge_anim_restart_speed_highlight_and_recovery() {
    use saito_battle::kinds::player::NaviAction;

    // 1. Charge time = 20 ticks (BR4J 0x08024228[1*3+2] = 0x14).
    let mut b = placed_operator_battle("roll", 2, 2, 5, 2);
    let a0 = b.player_actor(0).unwrap();
    step(&mut b, keys::R, 0);
    for tick in 1..20 {
        step(&mut b, 0, 0);
        assert_eq!(b.actors.get(a0).charge_counter, tick, "charge tick {tick}");
        assert!(b.actors.get(a0).charge_level < 2, "must not reach full before tick 20");
    }
    step(&mut b, 0, 0);
    assert_eq!(b.actors.get(a0).charge_counter, 20);
    assert_eq!(b.actors.get(a0).charge_level, 2, "Roll reaches full charge on tick 20");

    // 2. Trace Action 0x2D tick-by-tick (0..=45) once Roll starts shooting.
    let mut b = placed_operator_battle("roll", 2, 2, 5, 2);
    let p0 = b.player(0).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    let (_, action_name) = run_until_operator_action(&mut b, keys::R, 120);
    assert_eq!(action_name, "operator/arrow/action");

    // At t=0: anim=7, counter window=20.
    assert_eq!(b.objects.get(p0).anim, 7);
    assert_eq!(b.collision.get(c0).counter_timer, 20);

    let mut arrow_ref = None;
    let mut arrow_x_t10 = None;
    let mut arrow_x_t11 = None;
    let mut saw_anim_restart_t10 = false;
    let mut saw_idle_t16 = false;
    let mut exit_t = None;

    for t in 1..=50 {
        step(&mut b, 0, 0);
        let o0 = b.objects.get(p0);
        if t == 10 {
            assert_eq!(o0.anim, 7, "t=10 must hold/restart anim 7");
            saw_anim_restart_t10 = b.objects.sprite(p0).steps <= 1;
            // FlyingShot[6] spawns on t=10 at speed 4 px/tick with highlight=true.
            if let Some(r) = b.objects.in_order().find(|&r| b.local_kind_key(r) == "flying-shot") {
                arrow_ref = Some(r);
                arrow_x_t10 = Some(b.objects.get(r).pos.x);
            }
        } else if t == 11 {
            if let Some(r) = arrow_ref {
                if b.objects.is_allocated(r) {
                    arrow_x_t11 = Some(b.objects.get(r).pos.x);
                }
            }
        } else if t == 16 {
            saw_idle_t16 = o0.anim == 0;
        }
        if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
            break;
        }
    }
    assert!(saw_anim_restart_t10, "Roll must restart anim 7 on t=10 release");
    assert!(saw_idle_t16, "Roll must switch to idle anim 0 on t=16 (BR4J 0x080B8FC6)");
    assert_eq!(exit_t, Some(45), "Roll Action 0x2D must exit on t=45 (BR4J 0x080B8FD6)");
    assert_eq!(
        arrow_x_t11.unwrap() - arrow_x_t10.unwrap(),
        0x4_0000,
        "Roll Arrow must travel at FlyingShot[6] speed 4 px/tick, not RollSoul's 10 px/tick"
    );

    // 3. Roll Arrow (FlyingShot[6], range = 6) reaches all the way across the field (x=1 -> x=6).
    let mut b = placed_operator_battle("roll", 1, 2, 6, 2);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    b.collision.get_mut(c0).f1 |= saito_battle::collision::f1::IMMOBILIZED;
    b.collision.get_mut(c0).status_timers[saito_battle::collision::timer::IMMOBILIZE] = 200;
    let hp_before = b.objects.get(p1).hp;
    run_until_operator_action(&mut b, keys::R, 120);
    for _ in 0..80 {
        step(&mut b, 0, 0);
    }
    assert!(b.objects.get(p1).hp < hp_before, "Roll Arrow must reach across the full field (x=1 -> x=6)");
}

/// Start an open-field battle with `navi_name` on side 1 (facing left) and a
/// stationary dummy on side 0, placed at `(p0_x, p0_y)` and `(p1_x, p1_y)`.
fn placed_right_operator_battle(navi_name: &str, p0_x: u8, p0_y: u8, p1_x: u8, p1_y: u8) -> Battle {
    use saito_battle::collision::{f1, timer};
    let description = STARTER_FOLDER_TOML
        .replace("[right]\nnavi = \"megaman\"", &format!("[right]\nnavi = \"{navi_name}\""))
        .replace("[right]", "[right]\naction_l = \"shield\"")
        .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
    let mut b = start_battle(&description, 7);
    advance_to_fight(&mut b);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    for (r, x, y) in [(p0, p0_x, p0_y), (p1, p1_x, p1_y)] {
        let (cx, cy) = saito_battle::kinds::player::panel_coordinates(x, y);
        let o = b.objects.get_mut(r);
        o.panel = saito_content_api::PanelPos { x, y };
        o.future_panel = o.panel;
        o.pos = saito_content_api::Vec3 { x: cx, y: cy, z: 0 };
        if let Some(c) = o.collision {
            b.collision.get_mut(c).panel = o.panel;
        }
    }
    let c0 = b.objects.get(p0).collision.unwrap();
    b.collision.get_mut(c0).f1 |= f1::IMMOBILIZED;
    b.collision.get_mut(c0).status_timers[timer::IMMOBILIZE] = 600;
    b
}

#[test]
fn gutsman_machine_gun_and_hammer_match_br4j_anim_range_damage_and_warnings() {
    use saito_battle::kinds::player::NaviAction;

    // 1. Machine Gun (Action 0x46, Attack 0xB6): anim 7 restarts on each of 5 shots,
    //    counter window 20 opens at t=16, damage = (Attack+1)*2 = 10, exits with anim 0 at t=82.
    let mut b = placed_operator_battle("gutsman", 2, 2, 5, 2);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    let hp_before = b.objects.get(p1).hp;

    let (_, action_name) = run_until_operator_action(&mut b, keys::L, 60);
    assert_eq!(action_name, "operator/machine/action");
    assert_eq!(b.actors.get(a0).attack.damage, 10, "BR4J 0x08023A88: (Attack+1)*2 = 10");
    assert_eq!(b.collision.get(c0).counter_timer, 0, "counter window must NOT open at t=0");

    let mut restarted_ticks = Vec::new();
    let mut warned_ticks = Vec::new();
    let mut saw_machine_round = false;
    let mut counter_opened_at = None;
    let mut exit_t = None;

    for t in 1..=90 {
        step(&mut b, 0, 0);
        if b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/machine-round") {
            saw_machine_round = true;
        }
        if counter_opened_at.is_none() && b.collision.get(c0).counter_timer > 0 {
            counter_opened_at = Some((t, b.collision.get(c0).counter_timer));
        }
        if matches!(t, 17 | 28 | 39 | 50 | 61) {
            if b.objects.get(p0).anim == 7 && b.objects.sprite(p0).steps <= 1 {
                restarted_ticks.push(t);
            }
            let has_reg6 = b.objects.in_order().any(|r| {
                b.local_kind_key(r) == "operator/panel-warning" && b.objects.get(r).timer2 == 6
            });
            if has_reg6 {
                warned_ticks.push(t);
            }
        }
        if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
            assert_eq!(b.objects.get(p0).anim, 0, "GutsMan returns to anim 0 on exit");
            break;
        }
    }
    assert!(saw_machine_round, "Action 0x46 must spawn Attack 0xB6 (`operator/machine-round`)");
    assert_eq!(counter_opened_at, Some((16, 20)), "counter window 20 opens at t=16");
    assert_eq!(restarted_ticks, [17, 28, 39, 50, 61], "anim 7 must restart for all 5 shots");
    assert_eq!(warned_ticks, [17, 28, 39, 50, 61], "region-6 warning emitted on all 5 shots");
    assert_eq!(exit_t, Some(82), "Action 0x46 exits at t=82");
    assert_eq!(hp_before - b.objects.get(p1).hp, 50, "5 shots x 10 damage hits distance 3 (x=2 -> x=5)");

    // 2. Machine Gun range verification on BOTH sides (BR4J Attack 0xB6 limit=2 ->
    //    hits 1..=3 panels ahead, stops before 4 panels ahead).
    for (guts_x, enemy_x, should_hit) in [(3, 4, true), (2, 4, true), (2, 5, true), (1, 5, false)] {
        let mut b = placed_operator_battle("gutsman", guts_x, 2, enemy_x, 2);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= saito_battle::collision::f1::IMMOBILIZED;
        b.collision.get_mut(c0).status_timers[saito_battle::collision::timer::IMMOBILIZE] = 200;
        let hp0 = b.objects.get(p1).hp;
        run_until_operator_action(&mut b, keys::L, 60);
        for _ in 0..85 {
            step(&mut b, 0, 0);
        }
        let dealt = hp0 - b.objects.get(p1).hp;
        assert_eq!(dealt > 0, should_hit, "side-0 GutsMan at x={guts_x} shooting enemy at x={enemy_x} (dealt={dealt})");
    }
    for (enemy_x, guts_x, should_hit) in [(3, 4, true), (3, 5, true), (2, 5, true), (2, 6, false)] {
        let mut b = placed_right_operator_battle("gutsman", enemy_x, 2, guts_x, 2);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a1 = b.player_actor(1).unwrap();
        let c1 = b.objects.get(p1).collision.unwrap();
        b.collision.get_mut(c1).f1 |= saito_battle::collision::f1::IMMOBILIZED;
        b.collision.get_mut(c1).status_timers[saito_battle::collision::timer::IMMOBILIZE] = 200;
        let hp0 = b.objects.get(p0).hp;
        let mut started = false;
        for tick in 0..60 {
            step(&mut b, 0, if tick == 0 { keys::L } else { 0 });
            if let NaviAction::Content(id) = b.actors.get(a1).navi_action {
                if b.content.defs.action(id).key == "operator/machine/action" {
                    started = true;
                    break;
                }
            }
        }
        assert!(started, "side-1 GutsMan Machine Gun never started (guts_x={guts_x}, enemy_x={enemy_x})");
        for _ in 0..90 {
            step(&mut b, 0, 0);
        }
        let dealt = hp0 - b.objects.get(p0).hp;
        assert_eq!(dealt > 0, should_hit, "side-1 GutsMan at x={guts_x} shooting enemy at x={enemy_x} (dealt={dealt})");
    }

    // 3. Guts Hammer (Action 0x44): anim 0 at t=41, exits at t=71, falling rocks emit 64-tick AI warning.
    let mut b = placed_operator_battle("gutsman", 3, 2, 4, 2);
    let p0 = b.player(0).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let (_, action_name) = run_until_operator_action(&mut b, keys::R, 150);
    assert_eq!(action_name, "operator/hammer/action");
    let mut saw_idle_t41 = false;
    let mut saw_rock_warning = false;
    let mut exit_t = None;
    for t in 1..=80 {
        step(&mut b, 0, 0);
        if t == 41 {
            saw_idle_t41 = b.objects.get(p0).anim == 0;
        }
        if b.objects.in_order().any(|r| {
            b.local_kind_key(r) == "operator/panel-warning" && b.objects.get(r).timer >= 60
        }) {
            saw_rock_warning = true;
        }
        if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
        }
    }
    assert!(saw_idle_t41, "Guts Hammer switches to anim 0 at t=41 (BR4J 0x080B9A5E)");
    assert_eq!(exit_t, Some(71), "Guts Hammer exits at t=71 (BR4J 0x080B9A78)");
    assert!(saw_rock_warning, "Falling rock emits 64-tick AI warning (BR4J 0x08097F84)");
}

#[test]
fn metalman_blade_spawns_in_front_and_turns_cleanly_on_outer_rows() {
    // Place MetalMan on top row (2, 1) and an enemy on the return row (2, 3) to verify:
    // 1. Counter window 15 opens at t=34 (not t=0).
    // 2. Blade spawns at pos.x = owner.x + 26 px (panel_x = owner.panel_x + 1, in front of MetalMan).
    // 3. Blade reaches far column (x=6), turns down to row 3, and returns to hit (2, 3)!
    let mut b = placed_operator_battle("metalman", 2, 1, 2, 3);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    b.collision.get_mut(c0).f1 |= saito_battle::collision::f1::IMMOBILIZED;
    b.collision.get_mut(c0).status_timers[saito_battle::collision::timer::IMMOBILIZE] = 200;
    let hp_before = b.objects.get(p1).hp;
    let (_, action_name) = run_until_operator_action(&mut b, keys::R, 140);
    assert_eq!(action_name, "operator/blade/action");
    assert_eq!(b.collision.get(c0).counter_timer, 0, "counter window must NOT open at t=0");

    let owner_pos_x = b.objects.get(p0).pos.x;
    let owner_panel_x = b.objects.get(p0).panel.x;
    let mut counter_opened_at = None;
    let mut blade_trace: Vec<(i32, i32, u8, u8)> = Vec::new();

    for t in 1..=140 {
        step(&mut b, 0, 0);
        if counter_opened_at.is_none() && b.collision.get(c0).counter_timer > 0 {
            counter_opened_at = Some((t, b.collision.get(c0).counter_timer));
        }
        for r in b.objects.in_order() {
            if b.local_kind_key(r) == "operator/metal-blade" {
                let o = b.objects.get(r);
                let col_x = b.collision.get(o.collision.unwrap()).panel.x;
                blade_trace.push((o.pos.x, o.pos.y, col_x, o.panel.y));
            }
        }
    }
    assert_eq!(counter_opened_at, Some((34, 15)), "Metal Blade counter window 15 opens at t=34");
    assert!(blade_trace.len() > 20, "blade must stay active across its outer-row loop");
    // Tick 0 (init, BR4J 0x080A5C74..0x080A5C96): visual pos.x is +26 px in front,
    // while collision stays on MetalMan's original panel until Tick 1.
    assert_eq!(
        blade_trace[0].0,
        owner_pos_x + 0x1A_0000,
        "Metal Blade visual must spawn 26 px in front of MetalMan (BR4J 0x080A5C92)"
    );
    assert_eq!(
        blade_trace[0].2, owner_panel_x,
        "init registers collision on MetalMan's panel before the first update (BR4J 0x080A5C74)"
    );
    // Tick 1 (BR4J 0x080A5D0C + 0x080A5CDA): waypoint setup tick with 0 movement,
    // transferring collision onto owner.panel_x + 1.
    assert_eq!(blade_trace[1].0, blade_trace[0].0, "Tick 1 must hold position during waypoint-0 setup");
    assert_eq!(
        blade_trace[1].2,
        owner_panel_x + 1,
        "Tick 1 transfers collision onto panel ahead of MetalMan (BR4J 0x080A5CDA)"
    );
    assert_eq!(blade_trace[2].0, blade_trace[1].0 + 0x4_0000, "Tick 2 begins advancing at +4 px/tick");

    // Verify both outer-row corner turns include the 1-tick waypoint setup pause (BR4J 0x080A5DC8 -> 0x080A5D0C).
    let (far_x, top_y) = saito_battle::kinds::player::panel_coordinates(6, 1);
    let (_, bot_y) = saito_battle::kinds::player::panel_coordinates(6, 3);
    let turn1 = blade_trace.iter().position(|&(x, y, _, _)| x == far_x && y == top_y).expect("must snap to (6,1)");
    assert_eq!(blade_trace[turn1 + 1].0, far_x, "turn-1 setup tick holds X");
    assert_eq!(blade_trace[turn1 + 1].1, top_y, "turn-1 setup tick holds Y (BR4J 0x080A5DC8 -> 0x080A5D0C)");
    assert_eq!(blade_trace[turn1 + 2].1, top_y + 0x4_0000, "vertical leg resumes 1 tick after setup");

    let turn2 = blade_trace.iter().position(|&(x, y, _, _)| x == far_x && y == bot_y).expect("must snap to (6,3)");
    assert_eq!(blade_trace[turn2 + 1].0, far_x, "turn-2 setup tick holds X");
    assert_eq!(blade_trace[turn2 + 1].1, bot_y, "turn-2 setup tick holds Y");
    assert_eq!(blade_trace[turn2 + 2].0, far_x - 0x4_0000, "return leg resumes 1 tick after setup");
    assert!(b.objects.get(p1).hp < hp_before, "returning outer-row blade must hit target on row 3");

    // Side-1 symmetry check: MetalMan at (5, 1) facing left spawns blade at x - 26 px,
    // collision on panel 5 at Tick 0 and panel 4 at Tick 1, reaches x=1, turns to row 3, and hits (5, 3).
    let mut b = placed_right_operator_battle("metalman", 5, 3, 5, 1);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let a1 = b.player_actor(1).unwrap();
    let c1 = b.objects.get(p1).collision.unwrap();
    b.collision.get_mut(c1).f1 |= saito_battle::collision::f1::IMMOBILIZED;
    b.collision.get_mut(c1).status_timers[saito_battle::collision::timer::IMMOBILIZE] = 200;
    let hp_before = b.objects.get(p0).hp;
    let owner_pos_x = b.objects.get(p1).pos.x;
    let owner_panel_x = b.objects.get(p1).panel.x;
    let mut started = false;
    for tick in 0..140 {
        step(&mut b, 0, if tick == 0 { keys::R } else { 0 });
        if let saito_battle::kinds::player::NaviAction::Content(id) = b.actors.get(a1).navi_action {
            if b.content.defs.action(id).key == "operator/blade/action" {
                started = true;
                break;
            }
        }
    }
    assert!(started, "side-1 MetalMan blade never started");
    let mut s1_trace: Vec<(i32, u8)> = Vec::new();
    for _ in 0..150 {
        step(&mut b, 0, 0);
        for r in b.objects.in_order() {
            if b.local_kind_key(r) == "operator/metal-blade" {
                let o = b.objects.get(r);
                let col_x = b.collision.get(o.collision.unwrap()).panel.x;
                s1_trace.push((o.pos.x, col_x));
            }
        }
    }
    assert_eq!(s1_trace[0].0, owner_pos_x - 0x1A_0000, "side-1 Metal Blade visual spawns -26 px in front");
    assert_eq!(s1_trace[0].1, owner_panel_x, "side-1 init collision stays on owner panel");
    assert_eq!(s1_trace[1].1, owner_panel_x - 1, "side-1 Tick 1 collision moves to panel x-1");
    assert!(b.objects.get(p0).hp < hp_before, "side-1 returning outer-row blade hits target on row 3");
}

#[test]
fn starman_shining_star_inflicts_confusion_sparkles_warning_and_no_counter() {
    use saito_battle::{SoundCue, collision::f1, kinds::player::NaviAction};
    use saito_content_api::{AssetKind, keys::local};

    let mut b = placed_operator_battle("starman", 2, 2, 5, 2);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    let c1 = b.objects.get(p1).collision.unwrap();

    let (_, action_name) = run_until_operator_action(&mut b, keys::R, 140);
    assert_eq!(action_name, "operator/star/action");

    let mut saw_counter = false;
    let mut star_spawned_at = None;
    let mut exit_t = None;
    let mut saw_star_sfx = false;
    let mut saw_confusion_sfx = false;
    let mut saw_warning = false;
    let mut saw_star_sparkles = false;
    let mut saw_sparkle_vfx = false;
    let mut saw_burst_vfx = false;

    for t in 0..=80 {
        if t > 0 {
            step(&mut b, 0, 0);
        }
        if b.collision.get(c0).counter_timer > 0 {
            saw_counter = true;
        }
        if star_spawned_at.is_none()
            && b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/star")
        {
            star_spawned_at = Some(t);
        }
        if b.objects.in_order().any(|r| {
            b.local_kind_key(r) == "operator/panel-warning" && b.objects.get(r).timer >= 35
        }) {
            saw_warning = true;
        }
        if b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/star-sparkles") {
            saw_star_sparkles = true;
        }
        for r in b.objects.in_order() {
            if let Some(id) = b.objects.sprite(r).id {
                let name = local(b.content.assets.name(AssetKind::Sprite, id.0).unwrap());
                if name == "sparkle" {
                    saw_sparkle_vfx = true;
                } else if name == "burst" {
                    saw_burst_vfx = true;
                }
            }
        }
        for cue in b.sound_cues_for(0) {
            if let SoundCue::Effect(id) = cue {
                let name = local(b.content.assets.name(AssetKind::Sound, id.0).unwrap());
                if name == "falling-star" {
                    saw_star_sfx = true;
                } else if name == "confusion" {
                    saw_confusion_sfx = true;
                }
            }
        }
        if t > 0 && exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
            assert_eq!(b.objects.get(p0).anim, 0, "StarMan returns to anim 0 on exit");
        }
    }

    assert!(!saw_counter, "StarMan Action 0x8B has NO counter window in BR4J");
    assert_eq!(star_spawned_at, Some(4), "Attack 0xA5 launches on t=4 (BR4J 0x080BEE76)");
    assert_eq!(exit_t, Some(21), "Action 0x8B exits on t=21 (BR4J 0x080BEDB4)");
    assert!(saw_warning, "Attack 0xA5 emits 40-tick AI warning (BR4J 0x080A81BC)");
    assert!(saw_star_sfx, "Attack 0xA5 plays falling-star SFX (0x1CF)");
    assert!(saw_star_sparkles, "Attack 0xA5 spawns Effect 0x17 sparkle shower on landing");
    assert!(saw_sparkle_vfx, "Effect 0x17 emits 10-17 sparkle visuals");
    assert!(!saw_burst_vfx, "Attack 0xA5 must NOT spawn orange fire burst explosion");
    assert!(b.collision.get(c1).f1 & f1::CONFUSED != 0, "Shining Star must inflict Confusion (status_base 0x20)");
    assert!(saw_confusion_sfx, "Confusion hit must play confusion SFX");
}

#[test]
fn shadowman_shuriken_matches_br4j_timing_height_no_midair_puff_and_warning() {
    use saito_battle::kinds::player::NaviAction;
    use saito_content_api::{AssetKind, keys::local};

    let mut b = placed_operator_battle("shadowman", 2, 2, 5, 2);
    let p0 = b.player(0).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();

    let (_, action_name) = run_until_operator_action(&mut b, keys::R, 140);
    assert_eq!(action_name, "operator/shuriken/action");

    // t=0: vanish puff at z=32 (0x20_0000), ShadowMan lifted to z=160 (0xA0_0000), NO counter window.
    assert_eq!(b.objects.get(p0).pos.z, 0xA0_0000);
    assert_eq!(b.collision.get(c0).counter_timer, 0);
    let vanish_puff_z: Vec<i32> = b.objects.in_order().filter_map(|r| {
        let id = b.objects.sprite(r).id?;
        (local(b.content.assets.name(AssetKind::Sprite, id.0)?) == "small-puff").then_some(b.objects.get(r).pos.z)
    }).collect();
    assert_eq!(vanish_puff_z, [0x20_0000], "vanish puff must spawn at pos.z + 32 (BR4J 0x080BF0C8)");

    let mut saw_counter = false;
    let mut saw_shuriken_warning = false;
    let mut saw_midair_puff = false;
    let mut landed_at = None;
    let mut exit_t = None;

    for t in 1..=100 {
        step(&mut b, 0, 0);
        if b.collision.get(c0).counter_timer > 0 {
            saw_counter = true;
        }
        if t == 2 {
            assert_eq!(b.objects.get(p0).anim, 3);
            assert_eq!(b.objects.get(p0).pos.z, 0x30_0000);
        }
        if t == 6 {
            assert_eq!(b.objects.get(p0).anim, 16);
            assert!(b.objects.in_order().any(|r| b.local_kind_key(r) == "operator/shuriken"));
            saw_shuriken_warning = b.objects.in_order().any(|r| {
                b.local_kind_key(r) == "operator/panel-warning" && b.objects.get(r).timer >= 14
            });
        }
        // During dive (t=7..=22), BR4J param1=0 must NOT spawn a mid-air small-puff (0x080A0ADA).
        if (7..=22).contains(&t) {
            for r in b.objects.in_order() {
                if let Some(id) = b.objects.sprite(r).id {
                    if local(b.content.assets.name(AssetKind::Sprite, id.0).unwrap()) == "small-puff"
                        && b.objects.get(r).pos.z > 0x20_0000
                    {
                        saw_midair_puff = true;
                    }
                }
            }
        }
        if landed_at.is_none() && t > 6 && b.objects.get(p0).pos.z == 0 {
            landed_at = Some(t);
            assert_eq!(b.objects.get(p0).anim, 0);
        }
        if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
            break;
        }
    }
    assert!(!saw_counter, "ShadowMan Action 0x76 has NO counter window in BR4J");
    assert!(saw_shuriken_warning, "Attack 0x5C must emit 15-tick AI warning (BR4J 0x080A0AB4)");
    assert!(!saw_midair_puff, "ShadowMan param1=0 shuriken must NOT spawn a mid-air puff (BR4J 0x080A0ADA)");
    assert_eq!(landed_at, Some(43), "ShadowMan lands at t=43 (BR4J 0x080BF1CC)");
    assert_eq!(exit_t, Some(93), "ShadowMan Action 0x76 exits at t=93 (BR4J 0x080BF20A)");
}

#[test]
fn all_operator_weapon_actions_match_br4j_counter_windows_and_durations() {
    use saito_battle::{collision::{f1, timer}, kinds::player::NaviAction};

    // Exact BR4J (navi, button, expected_action_key, counter_window: Option<(open_tick, duration)>, exit_tick).
    // Counter timer decrements once on the tick it is opened, so observed timer = duration - 1.
    let specs: &[(&str, u16, &str, Option<(usize, u8)>, usize)] = &[
        ("roll",       keys::R, "operator/arrow/action",    Some((0,  20)), 45),
        ("gutsman",    keys::R, "operator/hammer/action",   Some((0,  20)), 71),
        ("gutsman",    keys::L, "operator/machine/action",  Some((16, 20)), 82),
        ("searchman",  keys::R, "operator/scope/action",    Some((8,  20)), 110),
        ("fireman",    keys::R, "operator/flame/action",    Some((0,  20)), 72),
        ("thunderman", keys::R, "operator/thunder/action",  Some((39, 10)), 150),
        ("numberman",  keys::R, "operator/dice/action",     Some((0,  20)), 51),
        ("metalman",   keys::R, "operator/blade/action",    Some((34, 15)), 94),
        ("metalman",   keys::L, "operator/fist/action",     Some((41, 10)), 109),
        ("junkman",    keys::R, "operator/press/action",    Some((55, 16)), 105),
        ("aquaman",    keys::R, "operator/aqua/action",     Some((0,  16)), 48),
        ("woodman",    keys::R, "operator/forest/action",   Some((68, 20)), 89),
        ("woodman",    keys::L, "operator/leaves/action",   Some((0,  20)), 56),
        ("starman",    keys::R, "operator/star/action",     None,           21),
        ("shadowman",  keys::R, "operator/shuriken/action", None,           93),
        ("knightman",  keys::L, "operator/ball/action",     Some((1,  16)), 92),
        ("knightman",  keys::R, "operator/spin/action",     Some((1,  16)), 59),
        ("napalmman",  keys::R, "operator/napalm/action",   Some((1,  16)), 54),
        ("napalmman",  keys::L, "operator/bomb/action",     None,           49),
        ("iceman",     keys::R, "operator/ice/action",      Some((0,  16)), 26),
        ("elecman",    keys::R, "operator/electric/action", Some((0,  16)), 21),
        ("plantman",   keys::R, "operator/plant/action",    Some((13, 16)), 56),
        ("bass",       keys::L, "operator/rapid/action",    Some((0,  20)), 84),
        ("bass",       keys::R, "operator/burst/action",    Some((29, 20)), 112),
    ];

    for &(navi, key, expected_action, expected_counter, expected_exit) in specs {
        let mut b = placed_operator_battle(navi, 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        // Immobilize the attacker only for non-jumping/non-dashing skills: WoodMan's forest
        // aborts if immobilized (BR4J 0x080BE4E6), and Bass's burst waits at t=21 until free (0x080C0DEC).
        if !matches!(expected_action, "operator/forest/action" | "operator/burst/action") {
            b.collision.get_mut(c0).f1 |= f1::IMMOBILIZED;
            b.collision.get_mut(c0).status_timers[timer::IMMOBILIZE] = 300;
        }
        // Keep the opponent alive and harmless so Bass Burst (lands on x=4, y=2) isn't blocked.
        if expected_action == "operator/burst/action" {
            let p1 = b.player(1).unwrap();
            let (cx, cy) = saito_battle::kinds::player::panel_coordinates(5, 2);
            b.objects.get_mut(p1).panel = saito_content_api::PanelPos { x: 5, y: 2 };
            b.objects.get_mut(p1).pos = saito_content_api::Vec3 { x: cx, y: cy, z: 0 };
        }
        let (_, action_name) = run_until_operator_action(&mut b, key, 260);
        assert_eq!(action_name, expected_action, "{navi} key={key}");

        let mut opened = None;
        if b.collision.get(c0).counter_timer > 0 {
            opened = Some((0usize, b.collision.get(c0).counter_timer));
        }
        let mut exit_t = None;
        for t in 1..=(expected_exit + 10) {
            step(&mut b, 0, 0);
            if opened.is_none() && b.collision.get(c0).counter_timer > 0 {
                opened = Some((t, b.collision.get(c0).counter_timer));
            }
            if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
                exit_t = Some(t);
                break;
            }
        }
        assert_eq!(opened, expected_counter, "{navi} ({expected_action}) counter window");
        assert_eq!(exit_t, Some(expected_exit), "{navi} ({expected_action}) exit tick");
    }
}

#[test]
fn bass_burst_waits_for_immobilization_before_dashing_and_recovers_after() {
    use saito_battle::{collision::{f1, timer}, kinds::player::NaviAction};

    let mut b = placed_operator_battle("bass", 2, 2, 5, 2);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    let hp_before = b.objects.get(p1).hp;

    let (_, action_name) = run_until_operator_action(&mut b, keys::R, 240);
    assert_eq!(action_name, "operator/burst/action");

    // Immobilize Bass at t=10 for 20 ticks (covers t=10..=29, holding dash at t=21 for 10 ticks).
    let mut counter_opened_at = None;
    let mut dashed_while_immobilized = false;
    let mut exit_t = None;
    for t in 1..=140 {
        if t == 10 {
            b.collision.get_mut(c0).f1 |= f1::IMMOBILIZED;
            b.collision.get_mut(c0).status_timers[timer::IMMOBILIZE] = 20;
        }
        step(&mut b, 0, 0);
        if b.collision.get(c0).f1 & f1::IMMOBILIZED != 0 && b.objects.get(p0).panel.x != 2 {
            dashed_while_immobilized = true;
        }
        if counter_opened_at.is_none() && b.collision.get(c0).counter_timer > 0 {
            counter_opened_at = Some((t, b.collision.get(c0).counter_timer));
        }
        if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
            break;
        }
    }
    assert!(!dashed_while_immobilized, "Bass Burst must not dash while immobilized (BR4J 0x080C0DEC)");
    let (open_t, dur) = counter_opened_at.expect("Bass Burst must resume and fire after immobilization ends");
    assert!(open_t > 29, "counter window must be delayed past t=29 while immobilized (got t={open_t})");
    assert_eq!(dur, 20);
    assert!(exit_t.unwrap() > 112, "exit must be delayed by the immobilization wait");
    assert!(b.objects.get(p1).hp < hp_before, "delayed Bass Burst must still complete and hit");
}

#[test]
fn thunderman_mid_volley_blindness_draws_random_targets_per_bolt() {
    use saito_battle::collision::{f1, timer};

    // Run two identical battles where ThunderMan starts his 3-bolt volley; in the second,
    // inflict Blind right after bolt 1 (t=40) without flinching.
    let run = |blind_after_bolt1: bool| -> (Vec<(u8, u8)>, u32) {
        let mut b = placed_operator_battle("thunderman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c0).status_timers[timer::IMMOBILIZE] = 300;
        let (_, action_name) = run_until_operator_action(&mut b, keys::R, 140);
        assert_eq!(action_name, "operator/thunder/action");

        let mut bolts = Vec::new();
        for t in 1..=105 {
            if blind_after_bolt1 && t == 40 {
                b.collision.get_mut(c0).f1 |= f1::BLIND;
                b.collision.get_mut(c0).status_timers[timer::BLIND] = 120;
            }
            step(&mut b, 0, 0);
            if matches!(t, 39 | 69 | 99) {
                // Capture newly spawned thunman/thunder bolt panel.
                let spawned = b.objects.in_order()
                    .filter(|&r| b.local_kind_key(r) == "thunman/thunder")
                    .last()
                    .map(|r| {
                        let o = b.objects.get(r);
                        (o.panel.x, o.panel.y)
                    })
                    .expect("bolt must spawn on t=39/69/99");
                bolts.push(spawned);
            }
        }
        (bolts, b.rng.state)
    };

    let (clear_bolts, clear_rng) = run(false);
    let (blind_bolts, blind_rng) = run(true);
    assert_eq!(clear_bolts, [(5, 2), (5, 2), (5, 2)], "unimpaired bolts all target enemy (5,2)");
    assert_eq!(blind_bolts[0], (5, 2), "bolt 1 before blindness still targets (5,2)");
    assert_ne!(blind_rng, clear_rng, "blind bolts 2 & 3 must consume 2 RNG draws each (BR4J 0x080BB812..0x080BB826)");
    assert!(
        blind_bolts[1..] != [(5, 2), (5, 2)],
        "blind bolts 2 & 3 must use random (1..=6, 1..=3) panels rather than tracking (5,2)"
    );
}

#[test]
fn metalman_fist_holds_moving_flag_throughout_action_and_captures_strike_column() {
    use saito_battle::{collision::f1, kinds::player::NaviAction};

    let mut b = placed_operator_battle("metalman", 3, 2, 4, 2);
    b.real_op_tactics[0].distance = 1;
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let c0 = b.objects.get(p0).collision.unwrap();
    let hp_before = b.objects.get(p1).hp;

    let (_, action_name) = run_until_operator_action(&mut b, keys::L, 200);
    assert_eq!(action_name, "operator/fist/action");
    assert_ne!(b.collision.get(c0).f1 & f1::MOVING, 0, "Metal Fist sets MOVING on t=0 (BR4J 0x080BD354)");

    let mut dropped_early = false;
    let mut exit_t = None;
    for t in 1..=115 {
        step(&mut b, 0, 0);
        if exit_t.is_none() && !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
            exit_t = Some(t);
            assert_eq!(b.collision.get(c0).f1 & f1::MOVING, 0, "Metal Fist clears MOVING on exit (BR4J 0x080BD4F2)");
            break;
        }
        if t < 109 && b.collision.get(c0).f1 & f1::MOVING == 0 {
            dropped_early = true;
        }
    }
    assert!(!dropped_early, "Metal Fist must hold MOVING through the entire action so gusts cannot displace him");
    assert_eq!(exit_t, Some(109));
    assert!(b.objects.get(p1).hp < hp_before, "Metal Fist must strike the captured panel (4,2)");
}

#[test]
fn s402_aquaman_and_operators_obey_tactics_distance_without_per_move_overrides() {
    use saito_battle::kinds::player::NaviAction;
    // BR4J `Controller3AttackAI` (0x08028254) always aims via `CannonAim` (0x08025528) using the
    // player's tactics distance (`op-state +0x0E`). None of the 21 Navis override distance per move.
    // Specifically: AquaMan must NOT force moving to dist=2 (the water ball landing distance).
    for &(navi, key, expected_action, dist, start_x, enemy_x) in &[
        ("aquaman", keys::R, "operator/aqua/action", 4u8, 1u8, 5u8),
        ("aquaman", keys::R, "operator/aqua/action", 3u8, 2u8, 5u8),
        ("gutsman", keys::R, "operator/hammer/action", 4u8, 1u8, 5u8),
        ("metalman", keys::L, "operator/fist/action", 4u8, 1u8, 5u8),
        ("knightman", keys::R, "operator/spin/action", 4u8, 1u8, 5u8),
        ("numberman", keys::R, "operator/dice/action", 1u8, 3u8, 4u8),
        ("iceman", keys::R, "operator/ice/action", 1u8, 3u8, 4u8),
    ] {
        let mut b = placed_operator_battle(navi, start_x, 2, enemy_x, 2);
        b.real_op_tactics[0].distance = dist;
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();

        let mut fired = false;
        for t in 0..260 {
            step(&mut b, if t == 0 { key } else { 0 }, 0);
            assert_eq!(
                b.objects.get(p0).panel,
                saito_content_api::PanelPos { x: start_x, y: 2 },
                "{navi} (tactics dist={dist}) must stay at CannonAim ({start_x}, 2) instead of overriding distance"
            );
            if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
                let action_key = b.content.defs.action(aid).key.as_str();
                assert_eq!(
                    action_key, expected_action,
                    "{navi} must enter {expected_action} directly instead of {action_key}"
                );
                fired = true;
                break;
            }
        }
        assert!(fired, "{navi} must release {expected_action} at tactics dist={dist}");
    }
}

#[test]
fn s402_protoman_charged_sword_uses_br4j_state_16_chip_use_positioning() {
    use saito_battle::kinds::player::NaviAction;
    use saito_content_api::PanelPos;

    // 1. Face-to-face (`dist = 1`): ProtoMan at (3,2) vs enemy at (4,2) already satisfies LongSwrd
    //    `two_in_row = { {1, 0}, {2, 0} }` and must slash directly from (3,2) without backing up to (2,2).
    {
        let mut b = placed_operator_battle("protoman", 3, 2, 4, 2);
        b.real_op_tactics[0].distance = 1;
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let hp_before = b.objects.get(p1).hp;

        let mut slashed = false;
        for t in 0..120 {
            step(&mut b, if t == 0 { keys::R } else { 0 }, 0);
            assert_eq!(
                b.objects.get(p0).panel,
                PanelPos { x: 3, y: 2 },
                "face-to-face ProtoMan must not back up to dist=2 before slashing"
            );
            if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
                assert_eq!(b.content.defs.action(aid).key, "longswrd/action");
                slashed = true;
                break;
            }
        }
        assert!(slashed, "ProtoMan must slash LongSwrd face-to-face");
        for _ in 0..20 {
            step(&mut b, 0, 0);
        }
        assert_eq!(hp_before - b.objects.get(p1).hp, 80, "ProtoMan LongSwrd deals (2+1)*20+20 = 80");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "stance clears after LongSwrd executes");
    }

    // 2. Reachable target (`(1,2)` vs `(5,2)` with tactics dist=4): after 40-tick charge at `(1,2)`,
    //    State 0x10 (`0x0802842C`) runs `DispatchChipUse(LongSwrd)` and warps directly in ONE move
    //    from `(1,2)` -> `(3,2)` (Manhattan distance 2, never stepping on `(2,2)`), keeping full charge
    //    until executing LongSwrd and hitting `(5,2)`.
    {
        let mut b = placed_operator_battle("protoman", 1, 2, 5, 2);
        b.real_op_tactics[0].distance = 4;
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let hp_before = b.objects.get(p1).hp;

        let mut visited: Vec<PanelPos> = vec![b.objects.get(p0).panel];
        let mut saw_full_charge_during_warp = false;
        let mut slashed_at = None;
        for t in 0..150 {
            step(&mut b, if t == 0 { keys::R } else { 0 }, 0);
            let cur = b.objects.get(p0).panel;
            if *visited.last().unwrap() != cur {
                visited.push(cur);
            }
            if matches!(
                b.actors.get(a0).navi_action,
                NaviAction::Engine(saito_battle::kinds::player::EngineAction::Move)
            ) && b.actors.get(a0).charge_level == 2
            {
                saw_full_charge_during_warp = true;
            }
            if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
                if b.content.defs.action(aid).key == "longswrd/action" {
                    slashed_at = Some(cur);
                    break;
                }
            }
        }
        assert_eq!(
            visited,
            vec![PanelPos { x: 1, y: 2 }, PanelPos { x: 3, y: 2 }],
            "ProtoMan must warp directly from (1,2) to (3,2) in one move without stepping onto (2,2)"
        );
        assert!(saw_full_charge_during_warp, "ProtoMan keeps full charge glow during State 16 warp");
        assert_eq!(slashed_at, Some(PanelPos { x: 3, y: 2 }));
        for _ in 0..20 {
            step(&mut b, 0, 0);
        }
        assert_eq!(hp_before - b.objects.get(p1).hp, 80);
    }

    // 3. Unreachable target (`(1,2)` vs `(6,2)` with tactics dist=5): no own panel (cols 1..=3) can
    //    reach col 6 with `two_in_row`, so State 0x10 wanders randomly across own area 5 times
    //    (using direct `random_own` moves, not 1-panel stepping) before slashing and clearing stance.
    {
        let mut b = placed_operator_battle("protoman", 1, 2, 6, 2);
        b.real_op_tactics[0].distance = 5;
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();

        let mut moves = 0usize;
        let mut saw_multi_tile_wander = false;
        let mut prev = b.objects.get(p0).panel;
        let mut slashed = false;
        for t in 0..260 {
            step(&mut b, if t == 0 { keys::R } else { 0 }, 0);
            let cur = b.objects.get(p0).panel;
            if cur != prev {
                let manhattan = cur.x.abs_diff(prev.x) + cur.y.abs_diff(prev.y);
                if manhattan > 1 {
                    saw_multi_tile_wander = true;
                }
                moves += 1;
                prev = cur;
            }
            if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
                if b.content.defs.action(aid).key == "longswrd/action" {
                    slashed = true;
                    break;
                }
            }
        }
        assert_eq!(moves, 5, "ProtoMan State 16 must wander exactly 5 times before forcing slash");
        assert!(saw_multi_tile_wander, "State 16 fallback wander uses random_own direct moves, not 1-panel steps");
        assert!(slashed, "ProtoMan must slash LongSwrd after 5 failed State 16 wanders");
        assert_eq!(b.real_op_hud[0].unwrap().stance, 0);
    }
}

#[test]
fn s402_plantman_releases_charge_when_cannon_aim_is_unreachable() {
    use saito_battle::{field::PanelType, kinds::player::NaviAction};

    // Place PlantMan at (1,2) vs enemy at (5,1) with tactics dist=3 -> CannonAim = (2,1).
    // Turn (2,1) into a hole so PlantMan can never stand on CannonAim. Even though PlantMan can
    // dodge vertically and step back toward (2,1), `attack_stuck` (`op-state +0x4F`) must NOT reset
    // on `StepTowardPanel` success (BR4J 0x08028320), so PlantMan must release Plant Vine after 6
    // failed step attempts instead of staying charged forever.
    let mut b = placed_operator_battle("plantman", 1, 2, 5, 1);
    b.real_op_tactics[0].distance = 3;
    b.field.panel_mut(2, 1).unwrap().kind = PanelType(0); // hole

    let p1 = b.player(1).unwrap();
    let a0 = b.player_actor(0).unwrap();
    let hp_before = b.objects.get(p1).hp;

    let mut fired = false;
    for t in 0..320 {
        step(&mut b, if t == 0 { keys::R } else { 0 }, 0);
        if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
            if b.content.defs.action(aid).key == "operator/plant/action" {
                fired = true;
                break;
            }
        }
    }
    assert!(fired, "PlantMan must release charged Plant Vine even when CannonAim (2,1) is a hole");
    for _ in 0..80 {
        step(&mut b, 0, 0);
    }
    assert!(b.objects.get(p1).hp < hp_before, "Plant Vine must still hit enemy at (5,1)");
    assert_eq!(b.real_op_hud[0].unwrap().stance, 0, "stance clears after releasing Plant Vine");
}

#[test]
fn s402_lr_activation_snaps_once_to_cannon_aim_matching_br4j_state_0c() {
    use saito_content_api::PanelPos;

    // BR4J `Controller3PadUpdate` sets `AIData +0x44 |= 0x8000` on R/L activation; State 0 consumes
    // it and transitions to State 0x0C (`0x080283FA`), snapping directly to `CannonAim` once if not
    // already there. Subsequent movement in stance uses 1-panel orthogonal steps.
    let mut b = placed_operator_battle("megaman", 1, 1, 5, 3);
    b.real_op_tactics[0].distance = 3; // CannonAim = (2, 3)
    let p0 = b.player(0).unwrap();

    step(&mut b, keys::R, 0);
    let mut first_dest = None;
    let start = b.objects.get(p0).panel;
    for _ in 0..20 {
        step(&mut b, 0, 0);
        let cur = b.objects.get(p0).panel;
        if cur != start {
            first_dest = Some(cur);
            break;
        }
    }
    assert_eq!(
        first_dest,
        Some(PanelPos { x: 2, y: 3 }),
        "pressing R while off CannonAim must snap directly to (2,3) in one move (BR4J 0x080283FA)"
    );
}

#[test]
fn s402_target_change_preserves_charge_and_committed_protoman_sword_fires_after_charge_clear() {
    use saito_battle::kinds::player::{EngineAction, NaviAction};

    // 1. Target-change yield (`0x080280AA`) must preserve accumulated charge rather than clearing it.
    {
        let desc = STARTER_FOLDER_TOML
            .replace("[left]\nnavi = \"megaman\"", "[left]\nnavi = \"protoman\"")
            .replace("[[round]]", "[[round]]\nstage = \"netbattle-25\"");
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let boulder = b
            .objects
            .in_order()
            .find(|&r| b.local_kind_key(r) == "boulder")
            .expect("netbattle-25 starts with boulders");
        b.real_op_tactics[0].target = Some(boulder);
        let a0 = b.player_actor(0).unwrap();

        step(&mut b, keys::R, 0);
        for _ in 0..25 {
            step(&mut b, 0, 0);
        }
        let charge_before = b.actors.get(a0).charge_counter;
        assert!(charge_before >= 15, "expected accumulated charge before target change (got {charge_before})");

        // Switch target mid-charge (simulating destroyed boulder fallback).
        b.real_op_tactics[0].target = None;
        step(&mut b, 0, 0);
        step(&mut b, 0, 0);
        let charge_after = b.actors.get(a0).charge_counter;
        assert!(
            charge_after >= charge_before,
            "target-change yield must pause rather than reset charge (before={charge_before}, after={charge_after})"
        );
    }

    // 2. ProtoMan State 16 Sub 8 (`0x0802848A`) must still execute LongSwrd if a reactive
    //    counter cleared charge during positioning without cancelling stance/phase 16.
    {
        let mut b = placed_operator_battle("protoman", 1, 2, 5, 2);
        b.real_op_tactics[0].distance = 4;
        let a0 = b.player_actor(0).unwrap();
        let mut cleared_mid_warp = false;
        let mut slashed = false;
        let mut slash_tick = None;
        for t in 0..100 {
            step(&mut b, if t == 0 { keys::R } else { 0 }, 0);
            if !cleared_mid_warp
                && matches!(b.actors.get(a0).navi_action, NaviAction::Engine(EngineAction::Move))
                && b.actors.get(a0).charge_level == 2
            {
                // Simulate reactive counter (`EndAction_Clear603F`) wiping charge mid-State-16.
                let actor = b.actors.get_mut(a0);
                actor.charge_counter = 0;
                actor.charge_source = 0;
                actor.charge_level = 0;
                cleared_mid_warp = true;
            }
            if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
                if b.content.defs.action(aid).key == "longswrd/action" {
                    slashed = true;
                    slash_tick = Some(t);
                    break;
                }
            }
        }
        assert!(cleared_mid_warp, "should have intercepted ProtoMan mid-State-16 warp");
        assert!(slashed, "committed ProtoMan State 16 sword must still slash without recharging");
        assert!(
            slash_tick.unwrap() < 75,
            "must execute immediately after arrival rather than recharging 40 ticks (tick={:?})",
            slash_tick
        );
    }
}

#[test]
fn real_op_chips_execute_instead_of_being_swallowed_while_sliding_on_ice_or_wind() {
    use saito_battle::{collision::f1, field::PanelType, kinds::player::NaviAction};

    // 1. Ice slide (`f1::SLIDING` active): BR4J `StartController3Chip` (0x080249B6) does not
    //    block on `f1::SLIDING`, so confirming a chip while sliding must execute it rather than
    //    silently popping and swallowing the chip from the hand.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        for x in 1..=3 {
            b.field.panel_mut(x, 2).unwrap().kind = PanelType(7); // Ice
        }
        // Hurt MegaMan so Recov10 visibly heals when executed.
        b.objects.get_mut(p0).hp = 500;
        // Start an active ice slide from (2,2) -> (3,2).
        b.collision.get_mut(c0).f1 |= f1::SLIDING;
        {
            let o0 = b.objects.get_mut(p0);
            o0.slide_state = 4;
            o0.slide_dx = 1;
            o0.slide_dy = 0;
            o0.slide_tiles = 1;
            o0.slide_timer = 4;
            o0.future_panel = saito_content_api::PanelPos { x: 3, y: 2 };
        }
        queue(&mut b, "recov10");

        let mut saw_recov_action = false;
        let mut fired_while_sliding = false;
        for _ in 0..30 {
            step(&mut b, 0, 0);
            if let NaviAction::Content(aid) = b.actors.get(a0).navi_action {
                if b.content.defs.action(aid).key.contains("recov") {
                    saw_recov_action = true;
                    if b.collision.get(c0).f1 & f1::SLIDING != 0 {
                        fired_while_sliding = true;
                    }
                    break;
                }
            }
        }
        assert!(saw_recov_action, "Recov10 queued during ice slide must execute, never be swallowed");
        assert!(fired_while_sliding, "BR4J StartController3Chip fires immediately even while SLIDING");
        for _ in 0..30 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.objects.get(p0).hp, 510, "Recov10 must heal 10 HP");
    }

    // 2. Live WindMan wind gusts pushing MegaMan (`f1::SLIDING` from gust): a chip confirmed
    //    while being pushed by WindMan's wind must still execute and heal instead of getting eaten.
    {
        let desc = STARTER_FOLDER_TOML
            .replace("[right]\nnavi = \"megaman\"", "[right]\nnavi = \"windman\"\naction_l = \"shield\"")
            .replace("[[round]]", "[[round]]\nstage = \"netbattle-1\"");
        let mut b = start_battle(&desc, 7);
        advance_to_fight(&mut b);
        let p0 = b.player(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.objects.get_mut(p0).hp = 500;
        b.real_op_tactics[0].distance = 1; // keep MegaMan forward so Fan gust pushes him left
        // Activate right-side WindMan's Fan (L) so gusts blow across side 0.
        step(&mut b, 0, keys::L);
        let mut saw_wind_slide = false;
        for _ in 0..180 {
            step(&mut b, 0, 0);
            if b.collision.get(c0).f1 & f1::SLIDING != 0 {
                saw_wind_slide = true;
                queue(&mut b, "recov10");
                break;
            }
        }
        assert!(saw_wind_slide, "WindMan's Fan gust should trigger SLIDING on side 0");
        for _ in 0..60 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.hands[0].remaining(), 0, "queued Recov10 should complete");
        assert!(b.objects.get(p0).hp >= 510, "Recov10 confirmed during WindMan gust must heal, not be swallowed (hp={})", b.objects.get(p0).hp);
    }
}

#[test]
fn blind_and_confused_wander_and_fire_buster_matching_br4j_behaviour_7() {
    use saito_battle::{
        collision::{f1, timer},
        kinds::player::{EngineAction, NaviAction},
    };

    // 1. Standing on CannonAim (distance 3: (2,2) vs stationary (5,2)) with NO L/R stance:
    //    Under BOTH Blind (0x2000) and Confused (0x8000), BR4J Behaviour 7 (0x080B8864)
    //    wanders via 0x08025908 (6:6:2:2 weighted orthogonal steps) and fires buster via
    //    0x080237BC (~25% after steps), gaining buster gauge and restoring source Rapid (0).
    for (label, flag, timer_idx) in [
        ("blind", f1::BLIND, timer::BLIND),
        ("confused", f1::CONFUSED, timer::CONFUSE),
    ] {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        // Pre-set rapid=4 (as if an L/R attack ran earlier) to verify 0x080237BC restores rapid=0.
        b.stats[0].rapid = 4;
        b.collision.get_mut(c0).f1 |= flag;
        b.collision.get_mut(c0).status_timers[timer_idx] = 360;

        let mut visited = std::collections::BTreeSet::new();
        visited.insert((b.objects.get(p0).panel.x, b.objects.get(p0).panel.y));
        let mut buster_shots = 0u32;
        let mut prev_buster = false;
        let mut restored_rapid_on_shot = false;
        let mut move_starts = 0u32;
        let mut prev_move = false;

        for _ in 0..320 {
            step(&mut b, 0, 0);
            visited.insert((b.objects.get(p0).panel.x, b.objects.get(p0).panel.y));
            let act = b.actors.get(a0).navi_action;
            let in_move = matches!(act, NaviAction::Engine(EngineAction::Move));
            if in_move && !prev_move {
                move_starts += 1;
            }
            prev_move = in_move;
            let in_buster = matches!(
                act,
                NaviAction::Content(id) if b.content.defs.action(id).key.ends_with("megaman/buster/shot")
            );
            if in_buster && !prev_buster {
                buster_shots += 1;
                if b.stats[0].rapid == 0 {
                    restored_rapid_on_shot = true;
                }
            }
            prev_buster = in_buster;
        }

        assert!(
            visited.len() >= 4 && move_starts >= 8,
            "{label}: Behaviour 7 must wander around instead of standing still on CannonAim (visited={visited:?}, moves={move_starts})"
        );
        assert!(
            buster_shots >= 2,
            "{label}: Behaviour 7 must fire buster shots (~25% after steps), got {buster_shots}"
        );
        assert!(
            restored_rapid_on_shot,
            "{label}: BR4J 0x080237BC must restore live Rapid from NaviStatsSource +6 (0)"
        );
    }

    // 2. MetalMan (NaviStats +0x23 == 9) fires his breaking buster (`0x08023CE8`, +0x100 gauge)
    //    when impaired, while MegaMan gains +0x200 gauge (`0x0802397C`).
    {
        let mut b = placed_operator_battle("metalman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::CONFUSED;
        b.collision.get_mut(c0).status_timers[timer::CONFUSE] = 360;
        let mut saw_metal_buster = false;
        for _ in 0..320 {
            step(&mut b, 0, 0);
            if let NaviAction::Content(id) = b.actors.get(a0).navi_action {
                if b.content.defs.action(id).key.ends_with("metalman/buster/shot") {
                    saw_metal_buster = true;
                    break;
                }
            }
        }
        assert!(saw_metal_buster, "MetalMan impaired buster must use breaking shot (BR4J 0x08023CE8)");
    }

    // 3. Blind/Confused + Immobilized (`f1::IMMOBILIZED`): `0x08025908` calls `0x0800B5C6` and
    //    returns (0, 0), so Behaviour 7 neither moves nor rolls/fires impaired buster.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::BLIND | f1::IMMOBILIZED;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 120;
        b.collision.get_mut(c0).status_timers[timer::IMMOBILIZE] = 120;
        for _ in 0..100 {
            step(&mut b, 0, 0);
            assert_eq!(
                (b.objects.get(p0).panel.x, b.objects.get(p0).panel.y),
                (2, 2),
                "Immobilized + Blind must not move"
            );
            assert!(
                !matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)),
                "Immobilized + Blind must not fire impaired buster when 0x08025908 returns 0"
            );
        }
    }

    // 4. L/R Buster (`RunController3Attack`, BR4J 0x080237F4) sets live Rapid = 4 before firing,
    //    whereas Blind/Confused buster (`0x080237BC`) restores Rapid = 0.
    {
        let mut b = open_field();
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c1 = b.objects.get(p1).collision.unwrap();
        b.collision.get_mut(c1).f1 |= f1::IMMOBILIZED;
        b.collision.get_mut(c1).status_timers[timer::IMMOBILIZE] = 400;
        assert_eq!(b.stats[0].rapid, 0);
        step(&mut b, keys::L, 0); // L = buster (default binding in open_field)
        let mut saw_lr_buster = false;
        for _ in 0..40 {
            step(&mut b, 0, 0);
            if let NaviAction::Content(id) = b.actors.get(a0).navi_action {
                if b.content.defs.action(id).key.ends_with("megaman/buster/shot") {
                    saw_lr_buster = true;
                    break;
                }
            }
        }
        assert!(saw_lr_buster, "L Buster should fire");
        assert_eq!(b.stats[0].rapid, 4, "L/R attack must set live Rapid to 4 (BR4J 0x080237F4)");
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 360;
        let mut restored = false;
        for _ in 0..320 {
            step(&mut b, 0, 0);
            if b.stats[0].rapid == 0 {
                restored = true;
                break;
            }
        }
        assert!(restored, "Impaired buster must restore Rapid to 0 (BR4J 0x080237BC)");
    }
}

#[test]
fn blind_and_confused_chip_use_warps_randomly_and_fires_blindly_matching_br4j_state_8() {
    use saito_battle::{
        collision::{f1, timer},
        kinds::player::{EngineAction, NaviAction},
    };

    // 1. Queueing a Battle Chip while Blind/Confused enters BR4J `op-state +0xA == 8` (0x080B8908):
    //    moves once to a random own panel (`ChipUseFallbackCell`), pauses `1..=7` idle ticks,
    //    and fires blindly without aiming at the opponent's row/reach.
    {
        let mut b = placed_operator_battle("megaman", 2, 3, 5, 3);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::CONFUSED;
        b.collision.get_mut(c0).status_timers[timer::CONFUSE] = 200;
        queue(&mut b, "cannon");

        let mut moved_before_fire = false;
        let mut fired_at = None;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            let act = b.actors.get(a0).navi_action;
            if matches!(act, NaviAction::Engine(EngineAction::Move)) {
                moved_before_fire = true;
            }
            if let NaviAction::Content(id) = act {
                if b.content.defs.action(id).key.contains("cannon") {
                    fired_at = Some((b.objects.get(p0).panel.x, b.objects.get(p0).panel.y));
                    break;
                }
            }
        }
        assert!(
            moved_before_fire,
            "Even when already aligned on enemy row (2,3 vs 5,3), +0xA==8 must move to a random own panel first (0x080B893E)"
        );
        let pos = fired_at.expect("Cannon queued while Confused must still execute");
        assert!(
            pos != (2, 3),
            "Cannon queued while Confused must fire from the random own panel (got {pos:?})"
        );
    }

    // 2. Even a `real_op_direct` chip (Recov10) goes through `+0xA == 8` (random own panel move +
    //    wait + fire) when queued under Blind/Confused, because 0x080B8864 never tests +0x16 bit 7.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.objects.get_mut(p0).hp = 500;
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 200;
        queue(&mut b, "recov10");

        let mut moved_before_recov = false;
        let mut fired_recov = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            let act = b.actors.get(a0).navi_action;
            if matches!(act, NaviAction::Engine(EngineAction::Move)) {
                moved_before_recov = true;
            }
            if let NaviAction::Content(id) = act {
                if b.content.defs.action(id).key.contains("recov") {
                    fired_recov = true;
                    break;
                }
            }
        }
        assert!(moved_before_recov, "real_op_direct chip queued under Blind must still run +0xA==8 random move");
        assert!(fired_recov, "Recov10 queued under Blind must execute after the random move");
        for _ in 0..30 {
            step(&mut b, 0, 0);
        }
        assert_eq!(b.objects.get(p0).hp, 510, "Recov10 must heal 10 HP");
    }

    // 3. Once `+0xA == 8` has been entered, expiring Blind mid-wait still finishes `+0xA == 8`
    //    and fires the queued chip cleanly.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 3);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 4;
        queue(&mut b, "cannon");
        let mut fired = false;
        for _ in 0..60 {
            step(&mut b, 0, 0);
            if let NaviAction::Content(id) = b.actors.get(a0).navi_action {
                if b.content.defs.action(id).key.contains("cannon") {
                    fired = true;
                    break;
                }
            }
        }
        assert!(fired, "In-flight +0xA==8 chip use must complete even after Blind wears off");
    }
}

#[test]
fn blind_and_confused_priority_preempts_pa_and_lr_but_yields_to_modes_and_marking() {
    use saito_battle::{
        collision::{f1, timer},
        kinds::player::{EngineAction, NaviAction},
    };

    // 1. BR4J 0x08024FF4: Blind/Confused (behaviour 7) preempts PA input mode (behaviour 9):
    //    `pa_mode` stays active (gold pulse keeps running via 0x0801113A), `pa_ticks` pauses
    //    while Blind/Confused runs, the Navi wanders/shoots under Behaviour 7, and PA timeout
    //    resumes only after Blind/Confused ends.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.sides[0].gauge = 0x2000;
        // Enter PA mode via SELECT.
        step(&mut b, keys::SELECT, 0);
        assert!(b.real_op_hud[0].unwrap().pa_mode, "SELECT must enter PA mode");

        // Apply Blind for 120 ticks without flinching.
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 120;

        let mut moved_while_blind_in_pa = false;
        let mut saw_gold_pulse = false;
        for _ in 0..115 {
            step(&mut b, 0, 0);
            assert!(
                b.real_op_hud[0].unwrap().pa_mode,
                "PA mode must remain active while Blind preempts behaviour 9"
            );
            if matches!(b.actors.get(a0).navi_action, NaviAction::Engine(EngineAction::Move)) {
                moved_while_blind_in_pa = true;
            }
            let shader = b.look_for(p0, 0).color_shader;
            if shader != 0 && (shader & 0x7C00) == 0 {
                saw_gold_pulse = true;
            }
        }
        assert!(
            moved_while_blind_in_pa,
            "Behaviour 7 must run (wandering) even while PA mode is active (BR4J 0x08024FF4)"
        );
        assert!(
            saw_gold_pulse,
            "BR4J 0x0801113A gold pulse still runs while op-state +0x50 != 0 during Blind"
        );

        // Let Blind expire, then step 160 ticks: PA started with 180 ticks and paused during the
        // ~120 Blind ticks, so 160 ticks later it must STILL be active (would have expired at tick
        // 180 if Blind hadn't paused behaviour 9!).
        for _ in 0..160 {
            step(&mut b, 0, 0);
        }
        assert!(
            b.real_op_hud[0].unwrap().pa_mode,
            "PA 180-tick timer must pause while Behaviour 7 preempts Behaviour 9"
        );
        // Step another 40 ticks -> PA timer now expires cleanly.
        for _ in 0..40 {
            step(&mut b, 0, 0);
        }
        assert!(
            !b.real_op_hud[0].unwrap().pa_mode,
            "PA mode must resume counting down and expire after Blind wears off"
        );
    }

    // 2. BR4J 0x08024FF4: Operated Modes (3..=6) preempt Blind/Confused (7), so CannonMode
    //    continues firing Cannon rather than switching to Behaviour 7 wandering/buster.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        queue(&mut b, "cannonmode");
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if b.hands[0].remaining() == 0 && matches!(b.actors.get(a0).navi_action, NaviAction::Idle) {
                break;
            }
        }
        b.collision.get_mut(c0).f1 |= f1::CONFUSED;
        b.collision.get_mut(c0).status_timers[timer::CONFUSE] = 120;
        let mut saw_cannon = false;
        let mut saw_buster = false;
        for _ in 0..90 {
            step(&mut b, 0, 0);
            if let NaviAction::Content(id) = b.actors.get(a0).navi_action {
                let k = &b.content.defs.action(id).key;
                if k.contains("cannon") {
                    saw_cannon = true;
                } else if k.contains("buster") {
                    saw_buster = true;
                }
            }
        }
        assert!(saw_cannon, "CannonMode (behaviour 3) must preempt Confused (behaviour 7)");
        assert!(!saw_buster, "CannonMode must not fall through to Behaviour 7 impaired buster");
    }

    // 3. BR4J 0x08024FF4: Marking (behaviour 0) preempts Blind/Confused (7), so Marking keeps
    //    advancing/aligning without firing impaired buster.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        queue(&mut b, "marking");
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if b.hands[0].remaining() == 0 && matches!(b.actors.get(a0).navi_action, NaviAction::Idle) {
                break;
            }
        }
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 120;
        for _ in 0..100 {
            step(&mut b, 0, 0);
            assert!(
                !matches!(b.actors.get(a0).navi_action, NaviAction::Content(id) if b.content.defs.action(id).key.contains("buster")),
                "Marking (behaviour 0) must preempt Blind (behaviour 7) and never fire impaired buster"
            );
        }
    }
}

#[test]
fn blind_and_confused_edge_cases_sword_pick_lr_wait_and_op_state_a() {
    use saito_battle::{
        collision::{f1, timer},
        field::PanelType,
        kinds::player::{EngineAction, NaviAction},
    };

    // 1. P1-1 regression: normal VarSwrd leaving `sword_pick == 4` (SonicBoom on seed 7)
    //    followed by NeoVari under Blind/Confused (`+0xA == 8`, skipping `DispatchChipUse`)
    //    must clamp out-of-range `sword_pick` safely to plain Sword instead of panicking.
    {
        let mut b = stationary_target("megaman");
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let hp_before = b.objects.get(p1).hp;
        queue(&mut b, "varswrd");
        for _ in 0..160 {
            step(&mut b, 0, 0);
            if b.hands[0].remaining() == 0 && matches!(b.actors.get(a0).navi_action, NaviAction::Idle) {
                break;
            }
        }
        // Verify VarSwrd actually executed SonicBoom (pick 4, 150 dmg on seed 7).
        assert_eq!(hp_before - b.objects.get(p1).hp, 150, "VarSwrd should select SonicBoom (pick 4)");
        let c0 = b.objects.get(p0).collision.unwrap();
        b.collision.get_mut(c0).f1 |= f1::CONFUSED;
        b.collision.get_mut(c0).status_timers[timer::CONFUSE] = 200;
        queue(&mut b, "neovari");
        let mut fired_neovari = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            if matches!(b.actors.get(a0).navi_action, NaviAction::Content(_)) {
                fired_neovari = true;
                break;
            }
        }
        assert!(
            fired_neovari,
            "NeoVari under Confused after VarSwrd pick 4 must clamp sword_pick safely instead of panicking"
        );
    }

    // 2. P1-2 regression: toggling R/L stance during Blind/Confused (`+0xA == 8` wait)
    //    must NOT zero the impaired wait timer or fire chips earlier.
    {
        let mut base = placed_operator_battle("megaman", 2, 2, 5, 2);
        let p0 = base.player(0).unwrap();
        let c0 = base.objects.get(p0).collision.unwrap();
        base.collision.get_mut(c0).f1 |= f1::BLIND;
        base.collision.get_mut(c0).status_timers[timer::BLIND] = 200;
        queue(&mut base, "cannon");

        let mut toggled = base.clone();
        let fire_tick = |b: &mut Battle, press_lr: bool| -> usize {
            let a0 = b.player_actor(0).unwrap();
            for t in 0..80 {
                let k = if press_lr && t % 2 == 1 {
                    if (t / 2) % 2 == 0 { keys::R } else { keys::L }
                } else {
                    0
                };
                step(b, k, 0);
                if let NaviAction::Content(id) = b.actors.get(a0).navi_action {
                    if b.content.defs.action(id).key.contains("cannon") {
                        return t;
                    }
                }
            }
            panic!("Cannon did not fire under Blind");
        };
        let t_base = fire_tick(&mut base, false);
        let t_toggled = fire_tick(&mut toggled, true);
        assert_eq!(
            t_toggled, t_base,
            "Toggling L/R during Blind +0xA==8 must not shorten impaired wait (base={t_base}, toggled={t_toggled})"
        );
    }

    // 3. P1-3a regression: ProtoMan State 16 (`place_busy == true`) interrupted by non-flinching
    //    Blind + confirming Recov10 must NOT treat ProtoMan's `place_busy` as normal `+0xA == 4`;
    //    Recov10 must route through Behaviour 7 -> `+0xA == 8` (random own-panel move before healing).
    {
        let mut b = placed_operator_battle("protoman", 1, 2, 4, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        b.objects.get_mut(p0).hp = 500;
        // Start R (charged Sword: 40 ticks charge) and wait until ProtoMan is fully charged
        // and enters State 16's cross-panel warp (`Move` action).
        step(&mut b, keys::R, 0);
        let mut in_state16_move = false;
        for _ in 0..120 {
            step(&mut b, 0, 0);
            if b.actors.get(a0).charge_counter >= 40
                && matches!(b.actors.get(a0).navi_action, NaviAction::Engine(EngineAction::Move))
            {
                in_state16_move = true;
                break;
            }
        }
        assert!(in_state16_move, "ProtoMan should enter State 16 warp after full charge");
        // Apply non-flinching Blind and queue Recov10 (`real_op_direct`) during the warp.
        b.collision.get_mut(c0).f1 |= f1::BLIND;
        b.collision.get_mut(c0).status_timers[timer::BLIND] = 200;
        queue(&mut b, "recov10");

        // Wait for the current State 16 move to finish, then verify a SECOND move (`+0xA == 8`
        // random own-panel move) occurs before Recov10 executes.
        let mut finished_first_move = false;
        let mut saw_second_move = false;
        let mut fired_recov = false;
        for _ in 0..80 {
            step(&mut b, 0, 0);
            let act = b.actors.get(a0).navi_action;
            if !finished_first_move {
                if !matches!(act, NaviAction::Engine(EngineAction::Move)) {
                    finished_first_move = true;
                }
            } else if matches!(act, NaviAction::Engine(EngineAction::Move)) {
                saw_second_move = true;
            } else if let NaviAction::Content(id) = act {
                if b.content.defs.action(id).key.contains("recov") {
                    fired_recov = true;
                    break;
                }
            }
        }
        assert!(
            saw_second_move && fired_recov,
            "Recov10 queued during ProtoMan State 16 under Blind must route through +0xA==8 random move (second_move={saw_second_move}, recov={fired_recov})"
        );
    }

    // 4. P1-3b regression: after normal Sword positioning fails 5 retries (`place_busy == false`,
    //    `normal_chip_active == true`, force-fire pending on next idle tick), applying Blind on
    //    the 5th fallback move must still force-fire Sword immediately (`+0xA == 4`), not divert
    //    to `+0xA == 8` for a 6th move.
    {
        let mut b = placed_operator_battle("megaman", 2, 2, 6, 2);
        let p0 = b.player(0).unwrap();
        let a0 = b.player_actor(0).unwrap();
        let c0 = b.objects.get(p0).collision.unwrap();
        // Surround MegaMan with holes on column 3 so Sword can never reach (6, 2).
        for y in 1..=3 {
            b.field.panel_mut(3, y).unwrap().kind = PanelType(3); // Hole
        }
        queue(&mut b, "sword");
        let mut move_starts = 0u32;
        let mut prev_move = false;
        for _ in 0..160 {
            step(&mut b, 0, 0);
            let in_move = matches!(b.actors.get(a0).navi_action, NaviAction::Engine(EngineAction::Move));
            if in_move && !prev_move {
                move_starts += 1;
                if move_starts == 5 {
                    // During the 5th fallback wander move (`place_retries == 5`, `place_busy == false`),
                    // apply non-flinching Blind: on returning to Idle, `+0xA == 4` must force-fire!
                    b.collision.get_mut(c0).f1 |= f1::BLIND;
                    b.collision.get_mut(c0).status_timers[timer::BLIND] = 200;
                    break;
                }
            }
            prev_move = in_move;
        }
        assert_eq!(move_starts, 5, "Sword positioning should perform 5 fallback wander moves");
        let mut extra_move_started = false;
        let mut prev_move_after = true;
        let mut fired_sword = false;
        for _ in 0..40 {
            step(&mut b, 0, 0);
            let act = b.actors.get(a0).navi_action;
            let in_move = matches!(act, NaviAction::Engine(EngineAction::Move));
            if in_move && !prev_move_after {
                extra_move_started = true;
            }
            prev_move_after = in_move;
            if let NaviAction::Content(id) = act {
                if b.content.defs.action(id).key.contains("sword") {
                    fired_sword = true;
                    break;
                }
            }
        }
        assert!(fired_sword, "Force-fire pending in +0xA==4 must execute Sword");
        assert!(
            !extra_move_started,
            "Post-5th-retry force-fire in +0xA==4 must not be diverted into a 6th move (+0xA==8) by Blind"
        );
    }
}
