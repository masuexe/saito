//! Exercise Navi summons from a Custom pick, including the dimmed interval.
use super::chips::{advance, deal};
use super::*;
use saito_battle::collision::{f1, timer};

fn version(name: &str, tier: usize) -> String {
    if tier == 1 {
        name.to_string()
    } else {
        format!("{name}{tier}")
    }
}

fn summon(b: &mut Battle, side: usize, sprite: &str, frames: usize) -> usize {
    let user = b.player(side as u8).unwrap();
    let mut shown = 0;
    let mut hidden = false;
    for t in 0..frames {
        fight_tick_on_side(b, side, if t == 0 { keys::A } else { 0 });
        if let Some(&o) = visible_sprites(b, sprite).first() {
            assert!(b.is_dimmed(), "{sprite} visible without dim");
            assert_eq!(b.objects.sprite(o).look.hflip, side == 0, "{sprite} {side}");
            hidden |= !b.visible_to(user, side as u8);
            shown += 1;
        }
        if shown > 0 && !b.is_dimmed() {
            break;
        }
    }
    assert!(hidden && shown > 0, "{sprite} never replaced caller");
    assert!(!b.is_dimmed(), "{sprite} stuck in dim");
    assert!(b.visible_to(user, side as u8));
    assert!(visible_sprites(b, sprite).is_empty());
    advance(b, side, 0, 3);
    shown
}

#[test]
fn elemental_navis_hit_once_and_fireman_only_burns_the_casting_row() {
    for side in 0..2 {
        for (family, powers) in [
            ("woodman", [60, 80, 100]),
            ("fireman", [100, 120, 150]),
            ("elecman", [90, 120, 150]),
            ("iceman", [60, 80, 100]),
        ] {
            for (i, damage) in powers.into_iter().enumerate() {
                let chip = version(family, i + 1);
                let mut b = deal(&chip, side);
                let victim = b.player(1 - side as u8).unwrap();
                if family != "fireman" || i == 1 {
                    advance(&mut b, 1 - side, keys::UP, 20);
                }
                let gap = [4, 3][side];
                b.set_panel_type(gap, 1, b.content.rules().panels.roles.broken);
                let visible = summon(&mut b, side, family, 560);
                let hit = family != "fireman" || i != 1;
                assert_eq!(
                    b.objects.get(victim).hp,
                    if hit { 1000 - damage } else { 1000 },
                    "{chip} {side}"
                );
                let col = b.objects.get(victim).collision.unwrap();
                assert_eq!(
                    b.collision.get(col).f1 & f1::FROZEN != 0,
                    family == "iceman",
                    "{chip}"
                );
                assert_eq!(
                    visible,
                    match family {
                        "woodman" => 331,
                        "fireman" => 277,
                        "elecman" => 176,
                        _ => 248,
                    }
                );
                assert_eq!(
                    b.field.panel(gap, 1).unwrap().kind,
                    b.content.rules().panels.roles.broken
                );
            }
        }
    }
}

#[test]
fn ice_lock_counts_each_new_button_after_the_transition_and_releases_the_player() {
    for side in 0..2 {
        let mut b = deal("iceman", side);
        let victim = b.player(1 - side as u8).unwrap();
        let c = b.objects.get(victim).collision.unwrap();
        summon(&mut b, side, "iceman", 500);
        let remaining = |b: &Battle| b.collision.get(c).status_timers[timer::FREEZE];
        assert!(remaining(&b) > 590, "left {}", remaining(&b));
        advance(&mut b, side, 0, 14);
        let mut idle = b.clone();
        advance(&mut idle, side, 0, 2);
        advance(&mut b, 1 - side, keys::A | keys::B | keys::UP, 2);
        assert_eq!(remaining(&idle) - remaining(&b), 30);
        let rest = remaining(&idle) as usize;
        advance(&mut idle, side, 0, rest + 10);
        assert_eq!(idle.collision.get(c).f1 & f1::FROZEN, 0);
        for _ in 0..19 {
            advance(&mut b, 1 - side, keys::A | keys::B | keys::UP, 2);
        }
        advance(&mut b, side, 0, 30);
        assert_eq!(b.collision.get(c).f1 & f1::FROZEN, 0);
        assert!(b.visible_to(victim, 1 - side as u8));
        assert!(visible_sprites(&b, "ice-spike").is_empty());
        advance(&mut b, 1 - side, keys::DOWN, 18);
        assert_eq!(b.objects.get(victim).panel.y, 3);
    }
}
