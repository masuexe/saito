//! Real Custom picks and mirrored inputs on an empty arena.
use super::*;

pub(super) fn deal(chip: &str, side: usize) -> Battle {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    start_fight_with_chip_on_side(&c, &base, &base, chip, side)
}

pub(super) fn advance(b: &mut Battle, side: usize, button: u16, frames: usize) {
    for t in 0..frames {
        fight_tick_on_side(b, side, if t == 0 { button } else { 0 });
    }
}

pub(super) fn approach(b: &mut Battle) {
    for t in 0..22 {
        let input = PlayerTick {
            held: if t < 4 { keys::RIGHT } else { 0 },
            ..Default::default()
        };
        b.tick(&[input.clone(), input], TickEvents::default());
    }
}

#[test]
fn swords_and_impacts_hit_from_either_side() {
    for (chip, power, close, push) in [
        ("ftrsword", 100, false, false),
        ("kngtswrd", 150, false, false),
        ("heroswrd", 200, false, false),
        ("howitzer", 150, false, false),
        ("gaia1", 100, false, false),
        ("gaia2", 130, false, false),
        ("gaia3", 160, false, false),
        ("hammer", 100, true, false),
        ("gutspnch", 60, true, true),
        ("icepunch", 80, true, true),
        ("muramasa", 641, true, false),
    ] {
        for side in 0..2 {
            let mut b = deal(chip, side);
            let user = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            if close {
                approach(&mut b);
            }
            b.objects.get_mut(user).hp = 359;
            let x = b.objects.get(target).panel.x;
            advance(&mut b, side, keys::A, 140);
            let victim = b.objects.get(target);
            assert_eq!(victim.hp, 1000 - power, "{chip} side {side}");
            let expected = if push { [5, 2][side] } else { x };
            assert_eq!(victim.panel.x, expected, "{chip} side {side}");
            assert_eq!(
                b.field.panel(x, 2).unwrap().kind,
                b.content.rules().panels.roles.normal
            );
        }
    }
}

#[test]
fn elemental_waves_and_wind_count_hits_and_obey_their_range() {
    for side in 0..2 {
        for (chip, damage) in [("wave", 80), ("redwave", 100), ("bigwave", 160)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, keys::UP, 15);
            advance(&mut b, side, keys::A, 130);
            assert_eq!(
                b.objects.get(victim).hp,
                1000 - damage,
                "{chip} side {side}"
            );
        }
        for (chip, _interval, _count) in [("typhoon", 25, 3), ("huricane", 12, 5), ("cyclone", 8, 8)]
        {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, side, keys::RIGHT, 15);
            let mut hits = Vec::new();
            for t in 0..110 {
                let before = b.objects.get(victim).hp;
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if before != b.objects.get(victim).hp {
                    hits.push(t);
                }
            }
            // Wind vortexes grant 78f mercy frames on hit (hit_mod = 2), so a player takes 1 hit
            // across the 60f vortex lifetime.
            assert_eq!(hits.len(), 1, "{chip} side {side}: {hits:?}");
            assert_eq!(b.objects.get(victim).hp, 1000 - 30);
        }
    }
}

#[test]
fn an_empty_impact_panel_breaks_only_for_howitzer() {
    for (chip, x) in [("howitzer", 5), ("hammer", 3), ("gaia2", 3)] {
        let mut b = deal(chip, 0);
        advance(&mut b, 1, keys::UP, 15);
        advance(&mut b, 0, keys::A, 130);
        let roles = &b.content.rules().panels.roles;
        let expected = if chip == "howitzer" {
            roles.broken
        } else {
            roles.normal
        };
        assert_eq!(b.field.panel(x, 2).unwrap().kind, expected, "{chip}");
    }
}

#[test]
fn dash_returns_across_holes_and_bodyburn_stays_in_a_cross() {
    for side in 0..2 {
        let mut b = deal("dash", side);
        let user = b.player(side as u8).unwrap();
        let victim = b.player(1 - side as u8).unwrap();
        let origin = b.objects.get(user).pos;
        b.set_panel_type(3, 2, b.content.rules().panels.roles.broken);
        advance(&mut b, side, keys::A, 90);
        assert_eq!(b.objects.get(victim).hp, 950);
        assert_eq!(b.objects.get(user).pos, origin);
        for close in [false, true] {
            let mut b = deal("bodyburn", side);
            if close {
                approach(&mut b);
            }
            let user = b.player(side as u8).unwrap();
            let victim = b.player(1 - side as u8).unwrap();
            let origin = b.objects.get(user).pos;
            advance(&mut b, side, keys::A, 21);
            let pillars = visible_sprites(&b, "fire-tower");
            assert_eq!(pillars.len(), 5);
            for r in pillars {
                let p = b.objects.get(r).panel;
                let center = b.objects.get(user).panel;
                assert!(p.x.abs_diff(center.x) + p.y.abs_diff(center.y) <= 1);
            }
            assert_eq!(b.objects.get(user).pos, origin);
            advance(&mut b, side, 0, 80);
            assert!(visible_sprites(&b, "fire-tower").is_empty());
            assert_eq!(b.objects.get(victim).hp, if close { 900 } else { 1000 });
        }
    }
}

#[test]
fn electric_orbs_apply_drain_once_per_completed_step_then_expire() {
    for side in 0..2 {
        for (chip, damage) in [
            ("thunder1", 90),
            ("thunder2", 120),
            ("thunder3", 150),
            ("ringzap1", 100),
            ("ringzap2", 100),
            ("ringzap3", 100),
        ] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            if chip.starts_with("ring") {
                approach(&mut b);
            } else {
                // Act00_Chip25_Thunder passes r4 = 0 so player Thunder balls travel straight
                // along the casting row for tier + 1 panels; bring target in range for Thunder1 (2 panels).
                advance(&mut b, side, keys::RIGHT, 16);
                advance(&mut b, 1 - side, keys::RIGHT, 16);
            }
            advance(&mut b, side, keys::A, 200);
            assert_eq!(
                b.objects.get(victim).hp,
                1000 - damage,
                "{chip} side {side}"
            );
            assert_eq!(visible_sprites(&b, "drain").len(), 1, "{chip} side {side}");
            advance(&mut b, 1 - side, keys::DOWN, 24);
            assert_eq!(b.objects.get(victim).hp, 990 - damage, "{chip} side {side}");
            // Step-drain triggers flinch + mercy; let flinch recover before the second step.
            advance(&mut b, 1 - side, 0, 30);
            advance(&mut b, 1 - side, keys::UP, 24);
            assert_eq!(b.objects.get(victim).hp, 980 - damage, "{chip} side {side}");
            advance(&mut b, side, 0, 515);
            assert!(visible_sprites(&b, "drain").is_empty());
            advance(&mut b, 1 - side, keys::DOWN, 24);
            assert_eq!(b.objects.get(victim).hp, 980 - damage, "{chip} side {side}");
        }
    }
}

#[test]
fn ringzap_swings_for_one_two_or_three_turns_when_it_misses() {
    for (chip, duration) in [("ringzap1", 45), ("ringzap2", 85), ("ringzap3", 125)] {
        let mut b = deal(chip, 0);
        let mut count = 0;
        for t in 0..150 {
            fight_tick(&mut b, if t == 0 { keys::A } else { 0 });
            count += visible_sprites(&b, "quake-capsule").len();
        }
        assert_eq!(count, duration, "{chip}");
        assert_eq!(b.objects.get(b.player(1).unwrap()).hp, 1000);
    }
}

#[test]
fn panel_out_and_geddon_obey_range_and_occupancy() {
    for side in 0..2 {
        for (chip, wide) in [("x-panel1", false), ("x-panel3", true)] {
            for close in [false, true] {
                let mut b = deal(chip, side);
                if close {
                    approach(&mut b);
                }
                let victim = b.player(1 - side as u8).unwrap();
                advance(&mut b, side, keys::A, 60);
                assert_eq!(
                    b.objects.get(victim).hp,
                    if close { 990 } else { 1000 },
                    "{chip}"
                );
                let x = if close { [4, 3][side] } else { [3, 4][side] };
                for y in 1..=3 {
                    let broken = if y == 2 { !close } else { wide };
                    let roles = &b.content.rules().panels.roles;
                    let expected = if broken { roles.broken } else { roles.normal };
                    assert_eq!(
                        b.field.panel(x, y).unwrap().kind,
                        expected,
                        "{chip} {x} {y}"
                    );
                }
            }
        }
        for chip in ["geddon1", "geddon2"] {
            let mut b = deal(chip, side);
            b.set_panel_type(1, 2, b.content.rules().panels.roles.cracked);
            b.set_panel_type(6, 3, b.content.rules().panels.roles.broken);
            advance(&mut b, side, keys::A, 350);
            assert!(!b.is_dimmed());
            let roles = &b.content.rules().panels.roles;
            for y in 1..=3 {
                for x in 1..=6 {
                    let expected = if (x, y) == (6, 3) {
                        roles.broken
                    } else if chip == "geddon1" {
                        roles.cracked
                    } else if y == 2 && (x == 2 || x == 5) {
                        roles.normal
                    } else {
                        roles.broken
                    };
                    assert_eq!(
                        b.field.panel(x, y).unwrap().kind,
                        expected,
                        "{chip} {x} {y}"
                    );
                }
            }
        }
    }
}

#[test]
fn geddon2_skips_reserved_panels_without_hanging() {
    use saito_battle::field::pflags;

    for caster in 0..2 {
        let mover = 1 - caster;
        let mut b = deal("geddon2", caster);
        let mover_ref = b.player(mover as u8).unwrap();
        let start = b.objects.get(mover_ref).panel;
        let reserved = (start.x, start.y - 1);

        let mut inputs = [PlayerTick::default(), PlayerTick::default()];
        inputs[mover].held = keys::UP;
        inputs[caster].held = keys::A;
        b.tick(&inputs, TickEvents::default());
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
        assert!(saw_dim && finished, "EXE1 Geddon2 (caster {caster}) must finish dimming cleanly");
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
}

#[test]
fn buster_overrides_repeat_on_press_without_using_the_hand() {
    use saito_battle::collision::f1;
    for side in 0..2 {
        for (chip, damage) in [
            ("bstrbomb", 50),
            ("bstrswrd", 80),
            ("bstrpnch", 60),
            ("bstrgard", 0),
        ] {
            let mut b = shield_fight(side, chip);
            let user = b.player(side as u8).unwrap();
            let victim = b.player(1 - side as u8).unwrap();
            if chip == "bstrswrd" || chip == "bstrpnch" {
                approach(&mut b);
            }
            let c = b.content.clone();
            let cannon = ids::chip(&c, "exe1", "cannon").unwrap();
            chip_battle::inject_chip(&mut b, &c, side, cannon);
            for n in 1..=2 {
                for _ in 0..75 {
                    fight_tick_on_side(&mut b, side, keys::B);
                }
                if chip == "bstrgard" {
                    let coll = b.objects.get(user).collision.unwrap();
                    assert_ne!(b.collision.get(coll).f1 & f1::GUARD, 0);
                }
                advance(&mut b, side, 0, 60);
                assert_eq!(
                    b.objects.get(victim).hp,
                    1000 - damage * n,
                    "{chip} {side} use {n}"
                );
                assert_eq!(b.hands[side].ids[0], Some(cannon));
                if chip == "bstrpnch" {
                    advance(&mut b, 1 - side, keys::RIGHT, 20);
                }
            }
            play_chip(&mut b, side, "bstrbomb", 200);
            assert_eq!(b.objects.get(user).hp, 1000);
        }
    }
}

#[test]
fn interrupt_removes_only_the_other_sides_unspent_chips() {
    for side in 0..2 {
        let mut b = deal("interupt", side);
        let victim = b.player(1 - side as u8).unwrap();
        let cannon = ids::chip(&b.content, "exe1", "cannon").unwrap();
        b.hands[side].ids[1] = Some(cannon);
        for i in 0..5 {
            b.hands[1 - side].ids[i] = Some(cannon);
            b.hands[1 - side].damage[i] = 40;
        }
        b.objects.get_mut(victim).chips_held = 5;
        advance(&mut b, side, keys::A, 200);
        assert!(b.hands[1 - side].ids.iter().all(Option::is_none));
        assert!(b.hands[1 - side].damage.iter().all(|&d| d == 0));
        assert_eq!(b.objects.get(victim).chips_held, 0);
        assert_eq!(b.hands[side].ids[1], Some(cannon));
    }
}

#[test]
fn iron_body_rounds_up_prevents_flinch_and_grants_invis_on_expiry() {
    use saito_battle::collision::{f1, timer};
    for side in 0..2 {
        let mut b = shield_fight(side, "ironbody");
        let user = b.player(side as u8).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        assert_ne!(b.collision.get(coll).f1 & f1::IRON_BODY, 0);
        assert_eq!(b.objects.sprite(user).look.palette, 3 + side as u8 * 4);
        play_chip(&mut b, 1 - side, "minibomb", 1);
        for _ in 0..120 {
            fight_tick(&mut b, 0);
            assert_eq!(b.collision.get(coll).f1 & f1::FLINCHING, 0);
        }
        assert_eq!(b.objects.get(user).hp, 993);
        for _ in 0..1800 {
            fight_tick(&mut b, 0);
            if b.collision.get(coll).f1 & f1::IRON_BODY == 0 {
                break;
            }
        }
        assert_eq!(b.collision.get(coll).f1 & f1::IRON_BODY, 0);
        assert_ne!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
        assert!((59..=60).contains(&b.collision.get(coll).status_timers[timer::FLASH]));
        advance(&mut b, side, 0, 65);
        assert_eq!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
    }
}

#[test]
fn stealth_states_clear_on_custom_and_only_popup_returns_after_attacking() {
    use saito_battle::collision::f1;
    for side in 0..2 {
        for (chip, flag) in [("dropdown", f1::INVISIBLE), ("popup", f1::INVISIBLE)] {
            let mut b = shield_fight(side, chip);
            let user = b.player(side as u8).unwrap();
            let coll = b.objects.get(user).collision.unwrap();
            play_chip(&mut b, 1 - side, "cannon", 100);
            assert_eq!(b.objects.get(user).hp, 1000, "{chip}");
            assert_ne!(b.collision.get(coll).f1 & flag, 0);
            let mut custom = b.clone();
            open_next_custom_turn(&mut custom);
            assert_eq!(custom.collision.get(coll).f1 & flag, 0);
            play_chip(&mut b, side, "cannon", 9);
            assert_eq!(b.collision.get(coll).f1 & flag, 0, "{chip} firing");
            advance(&mut b, side, 0, 80);
            assert_eq!(b.collision.get(coll).f1 & flag != 0, chip == "popup");
            play_chip(&mut b, 1 - side, "cannon", 100);
            assert_eq!(
                b.objects.get(user).hp,
                if chip == "popup" { 1000 } else { 960 }
            );
        }
    }
}

#[test]
fn iron_shield_reflects_a_blocked_shot_then_releases_guard() {
    use saito_battle::collision::f1;
    for side in 0..2 {
        let mut b = deal("ironshld", side);
        let user = b.player(side as u8).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        for t in 0..70 {
            let mut input = [PlayerTick::default(), PlayerTick::default()];
            input[side].held = keys::A;
            input[1 - side].held = if t == 20 { keys::B } else { 0 };
            b.tick(&input, TickEvents::default());
        }
        assert_eq!(b.objects.get(user).hp, 1000);
        assert_eq!(b.objects.get(b.player(1 - side as u8).unwrap()).hp, 900);
        assert_eq!(b.collision.get(coll).f1 & f1::GUARD, 0);
    }
}

#[test]
fn buster_install_clears_on_custom_can_be_replaced_and_ironbody_locks_movement() {
    let c = exe1();
    let builds = Builds::of(&c, "exe1").unwrap();
    let base = builds.new_build(&c, "").unwrap();
    for armor in ["normal", "heat", "aqua", "wood"] {
        let mut source = base.clone();
        builds.take_preset(&c, &mut source, "armor", armor).unwrap();
        let mut b = start_fight_with_chip(&c, &source, &base, "bstrbomb");
        let user = b.player(0).unwrap();
        let enemy = b.player(1).unwrap();
        advance(&mut b, 0, keys::A, 180);
        // Works within the same turn before Custom.
        advance(&mut b, 0, keys::B, 130);
        assert_eq!(b.objects.get(enemy).hp, 950, "before Custom in {armor}");
        // Act00_TurnReset clears Bstr* overrides when entering Custom.
        open_next_custom_turn(&mut b);
        confirm_into_fight(&mut b, &[]);
        advance(&mut b, 0, keys::B, 130);
        assert_eq!(b.objects.get(enemy).hp, 945, "after Custom reverts to Buster in {armor}");
        play_chip(&mut b, 0, "bstrswrd", 180);
        approach(&mut b);
        advance(&mut b, 0, keys::B, 120);
        assert_eq!(b.objects.get(enemy).hp, 865, "after replacing in {armor}");
        // Move back out to MiniBomb distance (3 panels) before activating IronBody,
        // because IronBody locks movement (Act00 0x08056B5C).
        advance(&mut b, 0, keys::LEFT, 16);
        advance(&mut b, 1, keys::LEFT, 16);
        let x_before = b.objects.get(user).panel.x;
        play_chip(&mut b, 0, "ironbody", 180);
        advance(&mut b, 0, keys::RIGHT, 16);
        assert_eq!(b.objects.get(user).panel.x, x_before, "IronBody blocks movement in {armor}");
        play_chip(&mut b, 1, "minibomb", 120);
        assert_eq!(
            b.objects.get(user).hp,
            if armor == "normal" { 993 } else { 996 },
            "{armor}"
        );
    }
}

pub(super) fn physical(b: &Battle, sprite: &str) -> Vec<saito_battle::object::ObjectRef> {
    visible_sprites(b, sprite)
        .into_iter()
        .filter(|&r| b.objects.get(r).collision.is_some())
        .collect()
}

#[test]
fn cubes_share_four_slots_with_mines_and_retire_the_oldest_first() {
    // Dim10_Cube: IceCube (sub=0) spawns 1 cube ahead; RockCube (sub=1) spawns up to 3 randomly.
    for side in 0..2 {
        let mut b = shield_fight(side, "icecube");
        let ice = physical(&b, "ice-cube");
        assert_eq!(ice.len(), 1);
        assert_eq!(b.objects.get(ice[0]).panel.x, [3, 4][side]);
        assert_eq!(b.objects.get(ice[0]).hp, 100);
        let snap = b.save_state();
        // Allow for the 16 extra ticks of the OSS chip name before sending the next input.
        play_chip(&mut b, side, "rockcube", 166);
        assert!(!b.is_dimmed());
        assert_eq!(physical(&b, "rock").len(), 3);
        assert_eq!(physical(&b, "ice-cube").len(), 1);
        play_chip(&mut b, 1 - side, "mine1", 246);
        assert!(physical(&b, "ice-cube").is_empty());
        assert_eq!(physical(&b, "rock").len(), 3);
        let hash = b.digest();
        b.load_state(&snap);
        play_chip(&mut b, side, "rockcube", 166);
        assert!(!b.is_dimmed());
        play_chip(&mut b, 1 - side, "mine1", 246);
        assert_eq!(b.digest(), hash);
    }
}

#[test]
fn ice_cube_stops_shots_and_slides_across_the_row_when_punched() {
    for side in 0..2 {
        let mut b = shield_fight(side, "icecube");
        let user = b.player(side as u8).unwrap();
        let victim = b.player(1 - side as u8).unwrap();
        play_chip(&mut b, 1 - side, "cannon", 100);
        assert_eq!(b.objects.get(user).hp, 1000);
        let ice = physical(&b, "ice-cube")[0];
        assert_eq!(b.objects.get(ice).hp, 60);
        play_chip(&mut b, side, "gutspnch", 80);
        assert_eq!(b.objects.get(victim).hp, 800);
        assert!(physical(&b, "ice-cube").is_empty());
    }
}

#[test]
fn mine_hides_and_fires_only_once_after_the_opponent_steps_on_it() {
    for side in 0..2 {
        for (chip, damage) in [("mine1", 160), ("mine2", 180), ("mine3", 200)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            for x in if side == 0 { 4..=6 } else { 1..=3 } {
                for y in 1..=3 {
                    if y != 2 || x == [6, 1][side] {
                        b.set_panel_type(x, y, b.content.rules().panels.roles.broken);
                    }
                }
            }
            advance(&mut b, side, keys::A, 256);
            assert!(!b.is_dimmed());
            assert!(visible_sprites(&b, "mine").is_empty());
            assert_eq!(b.objects.get(victim).hp, 1000);
            advance(&mut b, 1 - side, keys::RIGHT, 100);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage, "{chip} {side}");
            advance(&mut b, 1 - side, keys::LEFT, 24);
            advance(&mut b, 1 - side, keys::RIGHT, 24);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
        }
    }
}

#[test]
fn candles_heal_on_live_ticks_and_share_a_slot_with_the_same_sides_idol() {
    for side in 0..2 {
        for (chip, hp, period) in [("candle1", 20, 30), ("candle2", 50, 12), ("candle3", 10, 8)] {
            let mut b = deal(chip, side);
            let user = b.player(side as u8).unwrap();
            b.objects.get_mut(user).hp = 500;
            advance(&mut b, side, keys::A, 170);
            let candle = physical(&b, "candle")[0];
            assert_eq!(b.objects.get(candle).hp, hp);
            let t = b.objects.get(candle).timer;
            assert_eq!(b.objects.get(user).hp, 500 + (t / period) as u16);
            let start = b.objects.get(user).hp;
            advance(&mut b, side, 0, 120);
            assert_eq!(b.objects.get(user).hp, start + (120 / period) as u16);
            play_chip(&mut b, 1 - side, "candle3", 180);
            assert_eq!(physical(&b, "candle").len(), 2);
            play_chip(&mut b, side, "anubis", 230);
            assert_eq!(physical(&b, "candle").len(), 1);
            assert_eq!(physical(&b, "anubis").len(), 1);
            let other = b.player(1 - side as u8).unwrap();
            let start = b.objects.get(other).hp;
            advance(&mut b, side, 0, 80);
            assert_eq!(b.objects.get(other).hp, start - 40 + 10);
            play_chip(&mut b, side, "candle2", 170);
            assert!(physical(&b, "anubis").is_empty());
            assert_eq!(physical(&b, "candle").len(), 2);
        }
    }
}

#[test]
fn time_bomb_uses_a_190_tick_fuse_and_an_early_kill_cancels_the_wave() {
    for side in 0..2 {
        for (chip, damage) in [("timebom1", 80), ("timebom2", 120), ("timebom3", 160)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            let x = [4, 3][side];
            for y in [1, 3] {
                b.set_panel_type(x, y, b.content.rules().panels.roles.broken);
            }
            advance(&mut b, side, keys::A, 200);
            assert!(!b.is_dimmed());
            let bomb = physical(&b, "time-bomb")[0];
            let placed = b.objects.get(bomb);
            assert_eq!((placed.panel.x, placed.panel.y, placed.hp), (x, 2, 10));
            let mut disarmed = b.clone();
            play_chip(&mut disarmed, 1 - side, "cannon", 300);
            assert!(physical(&disarmed, "time-bomb").is_empty());
            assert_eq!(disarmed.objects.get(victim).hp, 1000);
            for _ in b.objects.get(bomb).timer..189 {
                fight_tick(&mut b, 0);
            }
            assert_eq!(physical(&b, "time-bomb").len(), 1);
            fight_tick(&mut b, 0);
            assert!(physical(&b, "time-bomb").is_empty());
            assert_eq!(b.objects.get(victim).hp, 1000);
            advance(&mut b, side, 0, 40);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
        }
    }
}

#[test]
fn remobit_patrols_from_the_back_and_stops_when_its_relay_is_destroyed() {
    for side in 0..2 {
        for (chip, damage) in [
            ("remobit1", 80),
            ("remobit2", 100),
            ("remobit3", 120),
        ] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            // Drone spawns at back-top corner (6, 1) (or (1, 1) for side 1) and strikes it first.
            let (x, y) = (if side == 0 { 6 } else { 1 }, 1);
            advance(&mut b, side, keys::A, 226);
            assert!(!b.is_dimmed());
            assert_eq!(physical(&b, "remobit").len(), 1);
            let mut killed = b.clone();
            play_chip(&mut killed, 1 - side, "cannon", 340);
            assert!(visible_sprites(&killed, "remobit").is_empty());
            assert_eq!(killed.objects.get(victim).hp, 1000);
            let mut empty = b.clone();
            advance(&mut empty, side, 0, 270);
            assert_eq!(
                empty.field.panel(x, y).unwrap().kind,
                b.content.rules().panels.roles.broken,
                "{chip} empty"
            );
            advance(&mut b, 1 - side, keys::UP, 16);
            advance(&mut b, 1 - side, keys::LEFT, 254);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage, "{chip} occupied");
            assert_eq!(
                b.field.panel(x, y).unwrap().kind,
                b.content.rules().panels.roles.normal
            );
        }
    }
}

#[test]
fn drain_steals_once_in_the_casting_row_then_returns_the_caller() {
    for side in 0..2 {
        for (chip, damage) in [("drain1", 50), ("drain2", 70), ("drain3", 90)] {
            for miss in [false, true] {
                let mut b = deal(chip, side);
                let user = b.player(side as u8).unwrap();
                let victim = b.player(1 - side as u8).unwrap();
                let x = b.objects.get(user).panel.x;
                b.objects.get_mut(user).hp = 650;
                if miss {
                    advance(&mut b, 1 - side, keys::DOWN, 15);
                }
                advance(&mut b, side, keys::A, 270);
                let damage = if miss { 0 } else { damage };
                assert_eq!(b.objects.get(user).hp, 650 + damage, "{chip}");
                assert_eq!(b.objects.get(victim).hp, 1000 - damage, "{chip}");
                assert_eq!(b.objects.get(user).panel.x, x);
                assert!(b.visible_to(user, side as u8));
                assert!(visible_sprites(&b, "mosquito").is_empty());
            }
        }
    }
}

#[test]
fn cloud_sweeps_the_locked_column_until_it_expires_or_is_replaced() {
    for side in 0..2 {
        for (chip, damage) in [("cloud", 30), ("cloudier", 50), ("cloudest", 100)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            // Atk24 clears run_while_dimmed on init, so cloud enters collision after dimming ends (~260 ticks).
            advance(&mut b, side, keys::A, 260);
            let cloud = physical(&b, "cloud")[0];
            assert_eq!(b.objects.get(cloud).panel.x, b.objects.get(victim).panel.x);
            let mut replaced = b.clone();
            play_chip(&mut replaced, side, "candle3", 190);
            assert!(visible_sprites(&replaced, "cloud").is_empty());
            assert_eq!(physical(&replaced, "candle").len(), 1);
            advance(&mut b, side, 0, 300);
            let lost = 1000 - b.objects.get(victim).hp;
            assert!(lost >= damage && lost % damage == 0, "{chip} dealt {lost}");
            assert!(visible_sprites(&b, "cloud").is_empty());
        }
    }
}

#[test]
fn snake_egg_hatches_on_free_ground_and_can_enter_the_victims_panel() {
    for side in 0..2 {
        for (chip, damage) in [("snakegg1", 130), ("snakegg2", 140), ("snakegg3", 150)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            for x in if side == 0 { 4..=6 } else { 1..=3 } {
                for y in 1..=3 {
                    if y != 2 || x == [6, 1][side] {
                        b.set_panel_type(x, y, b.content.rules().panels.roles.broken);
                    }
                }
            }
            let mut egg = false;
            let mut saw_fire = false;
            for i in 0..270 {
                fight_tick_on_side(&mut b, side, if i == 0 { keys::A } else { 0 });
                if let Some(&o) = visible_sprites(&b, "snake-egg").first() {
                    assert_eq!(b.objects.get(o).panel.x, [4, 3][side]);
                    egg = true;
                }
                saw_fire |= !visible_sprites(&b, "snake-fire").is_empty();
            }
            assert!(egg);
            assert_eq!(saw_fire, chip == "snakegg3");
            assert_eq!(b.objects.get(victim).hp, 1000 - damage, "{chip} {side}");
            // Wait for Snakegg3's 200f landing ground-fire puddle on (4, 2) to expire before stepping onto it.
            advance(&mut b, 1 - side, 0, 180);
            assert!(visible_sprites(&b, "snake-fire").is_empty());
            advance(&mut b, 1 - side, keys::RIGHT, 24);
            assert_eq!(b.objects.get(victim).panel.x, [4, 3][side]);
            let drain = if chip == "snakegg2" { 10 } else { 0 };
            assert_eq!(b.objects.get(victim).hp, 1000 - damage - drain);
            assert!(visible_sprites(&b, "snake").is_empty());
        }
    }
}

#[test]
fn dynamite_scans_its_entire_ray_and_an_early_kill_disarms_it() {
    for side in 0..2 {
        for (chip, damage) in [("dynamyt1", 100), ("dynamyt2", 120), ("dynamyt3", 150)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            if chip == "dynamyt3" {
                advance(&mut b, side, keys::RIGHT, 18);
            }
            advance(&mut b, side, keys::A, 265);
            if chip != "dynamyt1" {
                assert_eq!(physical(&b, "dynamite").len(), 1);
                assert_eq!(b.objects.get(victim).hp, 1000);
                let mut disarmed = b.clone();
                play_chip(&mut disarmed, 1 - side, "cannon", 110);
                assert!(visible_sprites(&disarmed, "dynamite").is_empty());
                assert_eq!(disarmed.objects.get(victim).hp, 1000);
                advance(&mut b, 1 - side, keys::UP, 20);
                assert_eq!(b.objects.get(victim).hp, 1000);
                advance(&mut b, 1 - side, keys::RIGHT, 85);
            }
            assert!(visible_sprites(&b, "dynamite").is_empty());
            assert_eq!(b.objects.get(victim).hp, 1000 - damage, "{chip} {side}");
        }
    }
}

#[test]
fn lockon_bursts_follow_the_cursor_one_shot_behind_and_end_with_the_turret() {
    for side in 0..2 {
        let mut times = Vec::new();
        for (chip, damage) in [("lockon1", 10), ("lockon2", 15), ("lockon3", 20)] {
            let mut b = deal(chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            for t in 0..420 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if !visible_sprites(&b, "machine-gun").is_empty() {
                    times.push(t);
                    break;
                }
            }
            assert_eq!(physical(&b, "turret").len(), 1);
            assert_eq!(visible_sprites(&b, "reticle").len(), 1);
            assert_eq!(b.objects.get(victim).hp, 1000);
            let mut dodge = b.clone();
            let mut replaced = b.clone();
            play_chip(&mut replaced, side, "dynamyt2", 270);
            for name in ["reticle", "turret", "machine-gun"] {
                assert!(visible_sprites(&replaced, name).is_empty(), "{name}");
            }
            assert_eq!(replaced.objects.get(victim).hp, 1000);
            assert_eq!(physical(&replaced, "dynamite").len(), 1);
            advance(&mut dodge, 1 - side, keys::UP, 16);
            assert_eq!(dodge.objects.get(victim).hp, 1000);
            advance(&mut dodge, 1 - side, 0, 110);
            // Lockon shots grant 78f mercy frames (hit_mod = 2), so over 10 shots (10f cadence)
            // a player takes 2 hits (shot 1 + shot 9, 80f apart).
            assert_eq!(
                dodge.objects.get(victim).hp,
                1000 - 2 * damage,
                "{chip} moved {side}"
            );
            let mut hits = Vec::new();
            for t in 0..128 {
                let before = b.objects.get(victim).hp;
                fight_tick(&mut b, 0);
                if b.objects.get(victim).hp != before {
                    hits.push(t);
                    assert_eq!(b.objects.get(victim).hp, before - damage);
                }
            }
            assert_eq!(hits.len(), 2, "{chip} {side} hits at {hits:?}");
            assert_eq!(hits[1] - hits[0], 80);
            play_chip(&mut b, 1 - side, "cannon", 320);
            assert!(visible_sprites(&b, "turret").is_empty());
            assert!(visible_sprites(&b, "reticle").is_empty());
            assert_eq!(b.objects.get(victim).hp, 1000 - 2 * damage);
        }
        assert_eq!(times.len(), 3);
        assert_eq!(times[0] - times[1], 3);
        assert_eq!(times[1] - times[2], 3);
    }
}

#[test]
fn ironbody_overrides_stealth_steal_heals_holes_and_gutsman_spares_obstacles() {
    use saito_battle::collision::f1;
    // 1. IronBody overrides active Invis/Dropdown/Popup cleanly.
    for stealth in ["invis1", "dropdown", "popup"] {
        let mut b = shield_fight(0, stealth);
        let user = b.player(0).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        assert_ne!(b.collision.get(coll).f1 & f1::INVISIBLE, 0, "{stealth} active");
        play_chip(&mut b, 0, "ironbody", 200);
        assert_eq!(b.collision.get(coll).f1 & f1::INVISIBLE, 0, "ironbody cleared {stealth}");
        assert_ne!(b.collision.get(coll).f1 & f1::IRON_BODY, 0, "ironbody active over {stealth}");
        assert_eq!(b.objects.sprite(user).look.palette, 3, "ironbody palette over {stealth}");
    }
    // 2. Steal restores broken/cracked panels to normal solid ground.
    {
        let mut b = deal("steal", 0);
        let roles = b.content.rules().panels.roles.clone();
        b.set_panel_type(4, 1, roles.broken);
        b.set_panel_type(4, 3, roles.cracked);
        advance(&mut b, 0, keys::A, 220);
        assert_eq!(b.field.panel(4, 1).unwrap().kind, roles.normal);
        assert_eq!(b.field.panel(4, 3).unwrap().kind, roles.normal);
    }
    // 3. GutsMan shockwave uses ColAttr[1] and does not damage obstacles.
    {
        let mut b = shield_fight(1, "icecube");
        let cube = physical(&b, "ice-cube")[0];
        assert_eq!(b.objects.get(cube).hp, 100);
        play_chip(&mut b, 0, "gutsman", 420);
        assert_eq!(b.objects.get(cube).hp, 100, "GutsMan must not damage obstacles");
    }
}

#[test]
fn s339_dropdown_buster_popup_mercy_silent_heals_and_metguard_breaking() {
    use saito_battle::collision::{f1, timer};
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();

    // 1. Dropdown clears on firing MegaBuster (not only on chip use).
    {
        let mut b = shield_fight(0, "dropdown");
        let user = b.player(0).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        assert_ne!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
        advance(&mut b, 0, keys::B, 10);
        assert_eq!(b.collision.get(coll).f1 & f1::INVISIBLE, 0, "Buster must clear Dropdown");
    }

    // 2. PopUp preserves remaining mercy invincibility when attacking after idling,
    //    and transitions seamlessly to 0xFFFF at flash == 1 without Appear SFX or invis drop.
    {
        let mut b = shield_fight(0, "popup");
        let user = b.player(0).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        b.collision.get_mut(coll).status_timers[timer::FLASH] = 40;
        advance(&mut b, 0, 0, 5);
        assert_eq!(
            b.collision.get(coll).status_timers[timer::FLASH],
            35,
            "PopUp idle must preserve remaining mercy ticks"
        );
        // Attacking while mercy remains must NOT cancel mercy flash.
        let mut attack_branch = b.clone();
        advance(&mut attack_branch, 0, keys::B, 3);
        assert!(
            attack_branch.collision.get(coll).status_timers[timer::FLASH] > 20,
            "Attacking under PopUp must preserve remaining mercy invincibility"
        );
        // Letting mercy count all the way down while idle promotes to 0xFFFF at tick 1 without Appear SFX or invis drop.
        let mut saw_appear = false;
        let mut dropped_invis = false;
        for _ in 0..40 {
            fight_tick_on_side(&mut b, 0, 0);
            saw_appear |= played(&b, "appear");
            dropped_invis |= b.collision.get(coll).f1 & f1::INVISIBLE == 0;
        }
        assert!(!saw_appear, "PopUp mercy expiry while idle must not play appear SFX");
        assert!(!dropped_invis, "PopUp mercy expiry while idle must not drop INVISIBLE");
        assert!(
            b.collision.get(coll).status_timers[timer::FLASH] > 0xFF00,
            "PopUp must promote to permanent 0xFFFF once mercy reaches 1"
        );
    }

    // 3. Candle1 heals silently (no sfx-recover / heal sparkle) and toggles anim 1 -> 0 at full HP.
    {
        let mut b = deal("candle1", 0);
        let user = b.player(0).unwrap();
        b.objects.get_mut(user).hp = 999;
        let mut saw_recover_sfx = false;
        let mut saw_heal_fx = false;
        let mut saw_anim1 = false;
        for i in 0..220 {
            fight_tick_on_side(&mut b, 0, if i == 0 { keys::A } else { 0 });
            saw_recover_sfx |= played(&b, "sfx-recover");
            saw_heal_fx |= !visible_sprites(&b, "heal").is_empty();
            if let Some(&candle) = physical(&b, "candle").first() {
                saw_anim1 |= b.objects.sprite(candle).anim == 1;
            }
        }
        assert_eq!(b.objects.get(user).hp, 1000);
        assert!(saw_anim1, "Candle must play anim 1 while healing");
        assert!(!saw_recover_sfx, "Candle must heal silently without sfx-recover");
        assert!(!saw_heal_fx, "Candle must heal silently without heal sparkle");
        let candle = physical(&b, "candle")[0];
        assert_eq!(b.objects.sprite(candle).anim, 0, "Candle returns to anim 0 at full HP");
    }

    // 4. Drain1 heals silently without sfx-recover or heal sparkle.
    {
        let mut b = deal("drain1", 0);
        let user = b.player(0).unwrap();
        b.objects.get_mut(user).hp = 600;
        let mut saw_recover_sfx = false;
        let mut saw_heal_fx = false;
        for i in 0..270 {
            fight_tick_on_side(&mut b, 0, if i == 0 { keys::A } else { 0 });
            saw_recover_sfx |= played(&b, "sfx-recover");
            saw_heal_fx |= !visible_sprites(&b, "heal").is_empty();
        }
        assert_eq!(b.objects.get(user).hp, 650);
        assert!(!saw_recover_sfx, "Drain must heal silently without sfx-recover");
        assert!(!saw_heal_fx, "Drain must heal silently without heal sparkle");
    }

    // 5. MetGuard blocks breaking attacks (Howitzer) with 0 damage.
    {
        let mut b = start_fight_with_chip_on_side(&c, &base, &base, "metguard", 0);
        let user = b.player(0).unwrap();
        let mut started = false;
        for _ in 0..10 {
            fight_tick_on_side(&mut b, 0, keys::A);
            if played(&b, "guard") {
                started = true;
                break;
            }
        }
        assert!(started);
        for _ in 0..8 {
            fight_tick_on_side(&mut b, 0, keys::A);
        }
        chip_battle::inject_chip(&mut b, &c, 1, ids::chip(&c, "exe1", "howitzer").unwrap());
        let mut saw_white = false;
        for t in 0..70 {
            let mut input = [PlayerTick::default(), PlayerTick::default()];
            input[0].held = keys::A;
            input[1].held = if t == 0 { keys::A } else { 0 };
            b.tick(&input, TickEvents::default());
            saw_white |= visible_sprites(&b, "metguard").iter().any(|&r| b.objects.sprite(r).look.white);
        }
        assert_eq!(b.objects.get(user).hp, 1000, "MetGuard must block Howitzer");
        assert!(saw_white, "MetGuard shield must flash white when blocking Howitzer");
    }
}
