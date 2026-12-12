//! Real Custom picks and mirrored inputs on an empty arena.
use super::*;

fn deal(chip: &str, side: usize) -> Battle {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    start_fight_with_chip_on_side(&c, &base, &base, chip, side)
}

fn advance(b: &mut Battle, side: usize, button: u16, frames: usize) {
    for t in 0..frames {
        fight_tick_on_side(b, side, if t == 0 { button } else { 0 });
    }
}

fn approach(b: &mut Battle) {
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
        for (chip, interval, count) in [("typhoon", 25, 3), ("huricane", 12, 5), ("cyclone", 8, 8)]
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
            assert_eq!(hits.len(), count, "{chip} side {side}: {hits:?}");
            assert!(
                hits.windows(2).all(|pair| pair[1] - pair[0] == interval),
                "{chip} {hits:?}"
            );
            assert_eq!(b.objects.get(victim).hp, 1000 - count as u16 * 30);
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
                advance(&mut b, 1 - side, keys::UP, 20);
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
            advance(&mut b, 1 - side, keys::UP, 24);
            assert_eq!(b.objects.get(victim).hp, 980 - damage, "{chip} side {side}");
            advance(&mut b, side, 0, 545);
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
