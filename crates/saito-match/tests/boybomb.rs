//! S-335. BoyBomb differs between EXE4 and EXE5 in both placement and pushing.
#[path = "support/chip_battle.rs"]
mod chip_battle;

use chip_battle::{inject_chip, load_content, ready_battle};
use saito_battle::battle::{Battle, TickEvents};
use saito_battle::input::{PlayerTick, keys};
use saito_battle::object::ObjectRef;
use saito_battle::rng::Rng;
use saito_match::ids;
use std::collections::BTreeSet;

fn tick(b: &mut Battle, side: u8, key: u16) {
    let mut inputs = [PlayerTick::default(); 2];
    inputs[side as usize].held = key;
    b.tick(&inputs, TickEvents::default());
    assert!(!b.is_stopped(), "{:?}", b.round_end());
}

fn use_chip(b: &mut Battle, game: &str, side: u8, key: &str) {
    let content = b.content.clone();
    inject_chip(
        b,
        &content,
        side as usize,
        ids::chip(&content, game, key).unwrap(),
    );
    tick(b, side, keys::A);
}

fn bomb(b: &Battle) -> Option<ObjectRef> {
    b.objects
        .in_order()
        .find(|&r| b.local_kind_key(r) == "boybomb/bomb")
}

fn summon(b: &mut Battle, game: &str, side: u8, key: &str) -> ObjectRef {
    use_chip(b, game, side, key);
    for _ in 0..300 {
        tick(b, side, 0);
        if !b.is_dimmed()
            && let Some(r) = bomb(b)
        {
            return r;
        }
    }
    panic!("{game} {key} never appeared")
}

#[test]
fn exe4_uses_a_random_front_row_while_exe5_places_directly_ahead() {
    for game in ["exe4", "exe5"] {
        let base = ready_battle(&load_content(game), game);
        for side in [0, 1] {
            let mut rows = BTreeSet::new();
            for seed in 1..=16 {
                let mut b = base.clone();
                b.rng = Rng::new(seed);
                let r = summon(&mut b, game, side, "boybomb1");
                let p = b.objects.get(r).panel;
                assert_eq!(p.x, 3 + side);
                rows.insert(p.y);
            }
            let expected = if game == "exe4" {
                BTreeSet::from([1, 2, 3])
            } else {
                BTreeSet::from([2])
            };
            assert_eq!(rows, expected, "{game} side {side}");
        }
    }
}

#[test]
fn exe4_selects_the_free_row_front_after_area_changes() {
    let base = ready_battle(&load_content("exe4"), "exe4");
    for side in [0, 1] {
        let mut b = base.clone();
        let front = 3 + side;
        // Extend the top row. The middle now ends under the user and the bottom ends in a hole.
        b.set_panel_alliance(7 - front, 1, side);
        b.set_panel_alliance(front, 2, side ^ 1);
        b.set_panel_type(front, 3, b.content.rules().panels.roles.missing);
        let r = summon(&mut b, "exe4", side, "boybomb2");
        let p = b.objects.get(r).panel;
        assert_eq!((p.x, p.y), (7 - front, 1));
    }
}

// Return the last live position and HP of the bomb, plus the damage to the opponent.
fn shoot(mut b: Battle, game: &str, side: u8, airshot: bool) -> (u8, u8, u16, u16) {
    let target = b.player(side ^ 1).unwrap();
    let initial = b.objects.get(target).hp;
    if airshot {
        use_chip(&mut b, game, side, "airshot");
    } else {
        tick(&mut b, side, keys::B);
    }
    let mut last = None;
    for _ in 0..120 {
        tick(&mut b, side, 0);
        if let Some(r) = bomb(&b) {
            let o = b.objects.get(r);
            last = Some((o.panel.x, o.panel.y, o.hp));
        }
    }
    assert!(bomb(&b).is_none(), "{game} bomb did not explode");
    let (x, y, hp) = last.expect("bomb disappeared before the hit");
    (x, y, hp, initial - b.objects.get(target).hp)
}

#[test]
fn only_exe5_pushes_on_an_ordinary_buster_hit() {
    for (game, damage, grounds) in [
        ("exe4", [220, 250, 280], &["normal", "pitfall"][..]),
        ("exe5", [130, 180, 230], &["normal"][..]),
    ] {
        let base = ready_battle(&load_content(game), game);
        let panels = &base.content.rules().panels;
        for side in [0, 1] {
            let front = 3 + side;
            let across = 7 - front;
            // Line up the bomb between the two navis so only a pushed blast reaches the opponent.
            let mut field = base.clone();
            for y in [1, 3] {
                field.set_panel_type(front, y, panels.roles.missing);
            }
            for &ground in grounds {
                field.set_panel_type(front, 2, panels.named(ground).unwrap());
                for (key, blast) in ["boybomb1", "boybomb2", "boybomb3"].into_iter().zip(damage) {
                    let mut b = field.clone();
                    let r = summon(&mut b, game, side, key);
                    let o = b.objects.get(r);
                    let case = format!("{game} side {side} {ground} {key}");
                    assert_eq!((o.panel.x, o.panel.y, o.hp), (front, 2, 150), "{case}");
                    let buster = if game == "exe4" {
                        (front, 2, 149, 0)
                    } else {
                        (across, 2, 149, blast)
                    };
                    assert_eq!(shoot(b.clone(), game, side, false), buster, "{case} buster");
                    assert_eq!(
                        shoot(b, game, side, true),
                        (across, 2, 130, blast),
                        "{case} AirShot"
                    );
                }
            }
        }
    }
}
