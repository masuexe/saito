//! The last seven Program Advances, including all nine Navi variants.
use super::chips::advance;
use super::*;
use saito_battle::collision::{f1, timer};
use saito_battle::content::Recipe;
use std::collections::HashSet;

const STAMP: &[(&str, char)] = &[
    ("gaia1", 'C'),
    ("gaia2", 'C'),
    ("gaia3", 'C'),
    ("quake3", 'C'),
];
const PUNCH: &[(&str, char)] = &[("gutspnch", 'B'), ("icepunch", 'B'), ("dash", 'B')];
const RAIN: &[(&str, char)] = &[
    ("drain1", 'A'),
    ("drain2", 'A'),
    ("drain3", 'A'),
    ("wave", 'A'),
];
const STORM: &[(&str, char)] = &[
    ("typhoon", 'G'),
    ("huricane", 'G'),
    ("cyclone", 'G'),
    ("repair", 'G'),
];

#[test]
fn complete_recipe_table_has_distinct_ordered_inputs_and_all_36_results() {
    let c = exe1();
    let mut seen = HashSet::new();
    let mut advances = HashSet::new();
    let mut counts = [0; 6];
    for entry in c.program_advances() {
        let Recipe::CodedSequence(parts) = &entry.recipe else {
            panic!("all EXE1 codes must be explicit")
        };
        assert!(seen.insert(parts), "{parts:?}");
        advances.insert(entry.result);
        counts[parts.len()] += 1;
        assert!(!entry.operation_battle_only);
        for fc in parts {
            assert!(fc.code.0 < 26);
        }
    }
    assert_eq!(counts, [0, 0, 0, 41, 7, 34]);
    assert_eq!(advances.len(), 36);
}

#[test]
fn changing_the_selection_order_does_not_form_a_combo() {
    for recipe in [
        STAMP,
        PUNCH,
        RAIN,
        STORM,
        &[("barrier", 'R'), ("aquaaura", 'R'), ("roll", 'R')],
    ] {
        let mut swapped = recipe.to_vec();
        swapped.swap(0, 1);
        let b = fight_with_pa(swapped[0].0, &swapped);
        assert_eq!(b.hands[0].remaining() as usize, swapped.len());
    }
}

fn activate(b: &mut Battle, side: usize, expected: &str, limit: usize) {
    let user = b.player(side as u8).unwrap();
    let victim = b.player(1 - side as u8).unwrap();
    let hp = b.objects.get(victim).hp;
    let mut dimmed = false;
    let mut seen = false;
    for t in 0..limit {
        fight_tick_on_side(b, side, if t == 0 { keys::A } else { 0 });
        if b.is_dimmed() {
            dimmed = true;
            seen |= !visible_sprites(b, expected).is_empty();
            assert_eq!(b.objects.get(victim).hp, hp, "{expected} early intake");
        } else if dimmed {
            break;
        }
    }
    assert!(
        dimmed && seen && !b.is_dimmed(),
        "{expected} did not run or finish"
    );
    assert!(b.visible_to(user, side as u8));
    assert!(
        visible_sprites(b, expected).is_empty(),
        "{expected} still active"
    );
    advance(b, side, 0, 4);
    assert_eq!(b.hands[side].remaining(), 0);
}

#[test]
fn stamp_rain_and_storm_strike_off_row_and_only_rain_heals() {
    for side in 0..2 {
        for (name, recipe, damage, effect) in [
            ("hvystamp", STAMP, 400, "stamp-arm"),
            ("bloodsuk", RAIN, 200, "drain-rain"),
            ("storm", STORM, 200, "vortex"),
        ] {
            let mut b = fight_with_pa_on_side(name, recipe, side);
            let user = b.player(side as u8).unwrap();
            let victim = b.player(1 - side as u8).unwrap();
            b.objects.get_mut(user).hp = 450;
            advance(&mut b, 1 - side, keys::UP, 20);
            b.set_panel_type([4, 3][side], 1, b.content.rules().panels.roles.broken);
            activate(&mut b, side, effect, 460);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage, "{name} {side}");
            assert_eq!(
                b.objects.get(user).hp,
                if name == "bloodsuk" { 650 } else { 450 }
            );
        }
    }
}

#[test]
fn blood_suck_heals_on_actor_contact_even_if_damage_is_blocked() {
    for side in 0..2 {
        let mut base = fight_with_pa_on_side("bloodsuk", RAIN, side);
        let user = base.player(side as u8).unwrap();
        let victim = base.player(1 - side as u8).unwrap();
        base.objects.get_mut(user).hp = 400;
        for defense in ["barrier", "invis3"] {
            let mut b = base.clone();
            play_chip(&mut b, 1 - side, defense, 210);
            activate(&mut b, side, "drain-rain", 430);
            assert_eq!(b.objects.get(victim).hp, 1000, "{defense}");
            assert_eq!(b.objects.get(user).hp, 600, "{defense}");
        }

        // The three curtains only sweep forward. Put the opponent behind the user.
        let x = [1, 6][side];
        let collision = base.objects.get(victim).collision.unwrap();
        base.remove_collision(collision);
        let target = base.objects.get_mut(victim);
        target.panel.x = x;
        target.future_panel.x = x;
        saito_battle::kinds::common::set_coordinates_from_panels(&mut base, victim);
        base.update_collision_panels(victim);
        base.present_collision(collision);
        advance(&mut base, side, 0, 2);
        activate(&mut base, side, "drain-rain", 430);
        assert_eq!(base.objects.get(victim).hp, 1000);
        assert_eq!(base.objects.get(user).hp, 400);
    }
}

#[test]
fn big_straight_checks_the_adjacent_panel_and_reaches_the_back_row() {
    for side in 0..2 {
        let base = fight_with_pa_on_side("bgstrait", PUNCH, side);
        let victim = base.player(1 - side as u8).unwrap();
        for (key, damage) in [(keys::UP, 0), (keys::LEFT, 250), (keys::RIGHT, 250)] {
            let mut b = base.clone();
            advance(&mut b, 1 - side, key, 20);
            activate(&mut b, side, "punch", 340);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
        }
        let mut close = base.clone();
        super::chips::approach(&mut close);
        activate(&mut close, side, "punch", 340);
        assert_eq!(close.objects.get(victim).hp, 750);
    }
}

#[test]
fn guts_shoot_hits_the_casting_row_once_at_every_navi_tier() {
    for side in 0..2 {
        for navi in ["gutsman", "gutsman2", "gutsman3"] {
            let mut b = fight_with_pa_on_side(
                "gtsshoot",
                &[("metguard", 'G'), ("dash", 'G'), (navi, 'G')],
                side,
            );
            let target = b.player(1 - side as u8).unwrap();
            let mut miss = b.clone();
            advance(&mut miss, 1 - side, keys::DOWN, 20);
            activate(&mut miss, side, "gutsman", 430);
            assert_eq!(miss.objects.get(target).hp, 1000);
            activate(&mut b, side, "guts-toss", 430);
            assert_eq!(b.objects.get(target).hp, 500);
        }
    }
}

#[test]
fn life_saver_heals_then_grants_timed_invis_without_a_barrier() {
    for side in 0..2 {
        for navi in ["roll", "roll2", "roll3"] {
            let mut b = fight_with_pa_on_side(
                "lifesavr",
                &[("barrier", 'R'), ("aquaaura", 'R'), (navi, 'R')],
                side,
            );
            let user = b.player(side as u8).unwrap();
            b.objects.get_mut(user).hp = 45;
            let c = b.objects.get(user).collision.unwrap();
            activate(&mut b, side, "life-saver", 460);
            assert_eq!(b.objects.get(user).hp, 1000);
            assert_eq!(b.collision.get(c).barrier, 0);
            assert_ne!(b.collision.get(c).f1 & f1::INVISIBLE, 0);
            let ticks = b.collision.get(c).status_timers[timer::FLASH];
            assert!((1794..=1796).contains(&ticks), "timer {ticks}");
            play_chip(&mut b, side, "cannon", 45);
            assert_ne!(b.collision.get(c).f1 & f1::INVISIBLE, 0);
            advance(&mut b, side, 0, ticks as usize);
            assert_eq!(b.collision.get(c).f1 & f1::INVISIBLE, 0);
        }
    }
}

#[test]
fn double_hero_hits_once_after_both_barrages_and_replays_identically() {
    for side in 0..2 {
        for navi in ["protoman", "protoman2", "protoman3"] {
            let mut b = fight_with_pa_on_side(
                "2xhero",
                &[
                    ("ftrsword", 'B'),
                    ("kngtswrd", 'B'),
                    ("heroswrd", 'B'),
                    (navi, 'B'),
                ],
                side,
            );
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, keys::DOWN, 20);
            advance(&mut b, side, keys::A, 190);
            assert!(b.is_dimmed());
            let saved = b.save_state();
            let mut sounds = [0; 2];
            for _ in 0..420 {
                fight_tick(&mut b, 0);
                if b.is_dimmed() {
                    assert_eq!(b.objects.get(victim).hp, 1000);
                }
                sounds[0] += usize::from(played(&b, "buster"));
                sounds[1] += usize::from(played(&b, "sword"));
            }
            assert_eq!(sounds, [34, 9]);
            assert_eq!(b.objects.get(victim).hp, 600);
            assert!(!b.is_dimmed());
            assert!(visible_sprites(&b, "protoman").is_empty());
            let digest = b.digest();
            b.load_state(&saved);
            advance(&mut b, side, 0, 420);
            assert_eq!(b.digest(), digest);
        }
    }
}
