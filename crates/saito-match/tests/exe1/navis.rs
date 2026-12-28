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
                        "fireman" => 234,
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

#[test]
fn numberman_explodes_for_the_displayed_roll_and_replays_the_rng() {
    for side in 0..2 {
        for tier in 1..=3 {
            let mut b = deal(&version("numbrman", tier), side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, keys::DOWN, 20);
            advance(&mut b, side, keys::A, 140);
            assert!(b.is_dimmed());
            let snap = b.save_state();
            let mut face = None;
            let mut drawn = 0;
            let mut columns = Vec::new();
            for t in 0..460 {
                fight_tick(&mut b, 0);
                for die in visible_sprites(&b, "die") {
                    let n = b.objects.sprite(die).anim;
                    if (1..=6).contains(&n) {
                        assert_eq!(b.objects.get(die).panel.x, [4, 3][side]);
                        assert_eq!(*face.get_or_insert(n), n);
                        drawn += 1;
                    }
                }
                if let Some(&o) = visible_sprites(&b, "deletion").first() {
                    let x = b.objects.get(o).panel.x;
                    if columns.last().is_none_or(|&(old, _)| old != x) {
                        columns.push((x, t));
                    }
                }
            }
            assert!(!b.is_dimmed());
            assert_eq!(drawn, 90);
            let face = face.unwrap();
            assert_eq!(
                1000 - b.objects.get(victim).hp,
                10 * tier as u16 * u16::from(face)
            );
            assert_eq!(columns.len(), 3, "waves {columns:?}");
            assert!(columns.windows(2).all(|w| w[1].1 - w[0].1 == 16));
            let digest = b.digest();
            b.load_state(&snap);
            advance(&mut b, side, 0, 460);
            assert_eq!(b.digest(), digest);
        }
    }
}

#[test]
fn stoneman_sums_three_volleys_after_shattering_and_skips_holes() {
    for side in 0..2 {
        for tier in 1..=3 {
            let mut b = deal(&version("stoneman", tier), side);
            let victim = b.player(1 - side as u8).unwrap();
            let locked = b.objects.get(victim).panel;
            let mut only = b.clone();
            for x in if side == 0 { 4..=6 } else { 1..=3 } {
                for y in 1..=3 {
                    if (x, y) != (locked.x, locked.y) {
                        only.set_panel_type(x, y, only.content.rules().panels.roles.broken);
                    }
                }
            }
            summon(&mut only, side, "stoneman", 960);
            assert_eq!(only.objects.get(victim).hp, 700);
            advance(&mut b, side, keys::A, 220);
            let snap = b.save_state();
            let mut hits = 0;
            let mut volleys = Vec::new();
            let mut last = 0;
            for t in 0..730 {
                fight_tick(&mut b, 0);
                let mut rocks = visible_sprites(&b, "boulder");
                rocks.retain(|&r| b.objects.sprite(r).anim == 0);
                if !rocks.is_empty() && last == 0 {
                    assert_eq!(rocks.len(), 2 + tier);
                    if rocks.iter().any(|&r| b.objects.get(r).panel == locked) {
                        hits += 1;
                    }
                    volleys.push(t);
                }
                if rocks.is_empty() && last > 0 {
                    assert_eq!(t - volleys.last().unwrap(), 29);
                }
                last = rocks.len();
                if volleys.len() < 3 {
                    assert_eq!(b.objects.get(victim).hp, 1000);
                }
            }
            assert_eq!(volleys.len(), 3);
            assert!(volleys.windows(2).all(|w| w[1] - w[0] == 161));
            assert_eq!(b.objects.get(victim).hp, 1000 - 100 * hits);
            let digest = b.digest();
            b.load_state(&snap);
            advance(&mut b, side, 0, 730);
            assert_eq!(b.digest(), digest);
        }
    }
}

#[test]
fn skullman_tracks_an_off_row_target_and_restores_the_caster() {
    for side in 0..2 {
        for (tier, power) in [150, 180, 210].into_iter().enumerate() {
            let mut b = deal(&version("skullman", tier + 1), side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, keys::UP, 15);
            let shown = summon(&mut b, side, "skullman", 560);
            assert_eq!(shown, 328);
            assert_eq!(b.objects.get(victim).hp, 1000 - power);
            assert!(visible_sprites(&b, "skull").is_empty());
        }
    }
}

#[test]
fn protoman_slashes_all_three_rows_and_warps_back_from_the_adjacent_column() {
    for side in 0..2 {
        for (i, damage) in [140, 160, 180].into_iter().enumerate() {
            let chip = version("protoman", i + 1);
            let mut b = deal(&chip, side);
            let target = b.player(1 - side as u8).unwrap();
            super::chips::approach(&mut b);
            advance(&mut b, side, keys::DOWN, 20);
            advance(&mut b, 1 - side, [keys::UP, 0, keys::DOWN][i], 20);
            let mut swing = false;
            for t in 0..380 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if let Some(&o) = visible_sprites(&b, "protoman").first()
                    && b.objects.sprite(o).anim == 3
                {
                    assert_eq!(b.objects.get(o).panel.y, 2);
                    assert_eq!(b.objects.get(o).panel.x, [3, 4][side]);
                    swing = true;
                }
            }
            assert!(swing);
            assert!(!b.is_dimmed());
            assert_eq!(b.objects.get(target).hp, 1000 - damage);
        }
    }
}

#[test]
fn colorman_leaves_the_center_open_and_towers_cross_holes() {
    for side in 0..2 {
        for (i, damage) in [90, 110, 130].into_iter().enumerate() {
            let mut b = deal(&version("colorman", i + 1), side);
            let victim = b.player(1 - side as u8).unwrap();
            let broken = b.content.rules().panels.roles.broken;
            let mut gap = b.clone();
            // Break ColorMan's own edge column and intervening panels on both tower lanes.
            let edge = [1, 6][side];
            for y in 1..=3 {
                gap.set_panel_type(edge, y, broken);
            }
            for x in [[3, 4][side], [4, 3][side]] {
                gap.set_panel_type(x, 1, broken);
                gap.set_panel_type(x, 3, broken);
            }
            let mut top = gap.clone();
            advance(&mut top, 1 - side, keys::UP, 14);
            summon(&mut top, side, "colorman", 560);
            assert_eq!(top.objects.get(victim).hp, 1000 - damage);
            advance(&mut gap, 1 - side, keys::DOWN, 14);
            summon(&mut gap, side, "colorman", 560);
            assert_eq!(gap.objects.get(victim).hp, 1000 - damage);
            let mut mid = b.clone();
            summon(&mut mid, side, "colorman", 560);
            assert_eq!(mid.objects.get(victim).hp, 1000);
            advance(&mut b, 1 - side, keys::UP, 14);
            summon(&mut b, side, "colorman", 560);
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
            assert!(visible_sprites(&b, "color-ball").is_empty());
        }
    }
}

#[test]
fn sharkman_sinks_individual_fins_on_holes_and_crosses_cracks_at_tier_speed() {
    for side in 0..2 {
        let mut durations = Vec::new();
        for (i, damage) in [90, 110, 130].into_iter().enumerate() {
            let mut b = deal(&version("sharkman", i + 1), side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, keys::UP, 20);
            for x in [2, 4] {
                let mut blocked = b.clone();
                blocked.set_panel_type(
                    if side == 0 { x } else { 7 - x },
                    1,
                    b.content.rules().panels.roles.broken,
                );
                summon(&mut blocked, side, "sharkman", 340);
                assert_eq!(blocked.objects.get(victim).hp, 1000);
            }
            b.set_panel_type([4, 3][side], 1, b.content.rules().panels.roles.cracked);
            durations.push(summon(&mut b, side, "sharkman", 340));
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
        }
        assert!(durations.windows(2).all(|w| w[0] > w[1]), "{durations:?}");
    }
}

#[test]
fn pharoman_uses_the_caster_column_and_sweeps_over_gaps() {
    for side in 0..2 {
        for (i, damage) in [100, 120, 140].into_iter().enumerate() {
            let mut b = deal(&version("pharoman", i + 1), side);
            let victim = b.player(1 - side as u8).unwrap();
            let origin = [2, 5][side];
            let gap = b.content.rules().panels.roles.broken;
            b.set_panel_type([4, 3][side], 2, gap);
            for y in [1, 3].into_iter().take(i) {
                b.set_panel_type(origin, y, gap);
            }
            let mut drops = Vec::new();
            let mut beams = 0;
            for t in 0..740 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if played(&b, "gutsman-smash") {
                    drops.push(t);
                }
                beams += usize::from(played(&b, "pharo-beam"));
            }
            assert_eq!(drops.len(), 3 - i, "{drops:?}");
            assert!(drops.windows(2).all(|w| w[1] - w[0] == 60));
            assert_eq!(beams, drops.len());
            assert_eq!(
                b.objects.get(victim).hp,
                1000 - damage,
                "side={side}, tier={i}"
            );
            assert!(!b.is_dimmed());
            assert!(visible_sprites(&b, "pharo-coffin").is_empty());
        }
        let mut b = deal("pharoman", side);
        let victim = b.player(1 - side as u8).unwrap();
        advance(&mut b, 1 - side, keys::UP, 20);
        b.set_panel_type([2, 5][side], 1, b.content.rules().panels.roles.broken);
        summon(&mut b, side, "pharoman", 740);
        assert_eq!(b.objects.get(victim).hp, 1000);
    }
}

#[test]
fn shadoman_queues_three_staggered_stars_for_one_post_dim_intake() {
    for side in 0..2 {
        for (i, damage) in [80, 90, 100].into_iter().enumerate() {
            let chip = version("shadoman", i + 1);
            let mut b = deal(&chip, side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, keys::DOWN, 20);
            let mut stars = Vec::new();
            let mut copies = 0;
            for t in 0..320 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if b.is_dimmed() {
                    assert_eq!(b.objects.get(victim).hp, 1000);
                }
                copies = copies.max(visible_sprites(&b, "shadoman").len());
                if played(&b, "shuriken") {
                    stars.push(t);
                }
            }
            assert_eq!(copies, 3);
            assert_eq!(stars.len(), 3);
            assert!(stars.windows(2).all(|w| w[1] - w[0] == 10));
            assert_eq!(b.objects.get(victim).hp, 1000 - 3 * damage);
            assert!(!b.is_dimmed());
            assert!(visible_sprites(&b, "shuriken").is_empty());
            let mut barrier = shield_fight(1 - side, "barrier");
            let protected = barrier.player(1 - side as u8).unwrap();
            play_chip(&mut barrier, side, &chip, 320);
            assert_eq!(barrier.objects.get(protected).hp, 1000);
            let mut armored = shield_fight(1 - side, "ironbody");
            let victim = armored.player(1 - side as u8).unwrap();
            play_chip(&mut armored, side, &chip, 320);
            assert_eq!(armored.objects.get(victim).hp, 1000 - [30, 34, 38][i]);
        }
    }
}

#[test]
fn magicman_checks_only_the_casting_row_without_a_jackpot_in_link_battles() {
    for side in 0..2 {
        for (i, damage) in [100, 120, 140].into_iter().enumerate() {
            let mut b = deal(&version("magicman", i + 1), side);
            let victim = b.player(1 - side as u8).unwrap();
            b.set_panel_type([4, 3][side], 2, b.content.rules().panels.roles.broken);
            let mut miss = b.clone();
            advance(&mut miss, 1 - side, keys::DOWN, 20);
            assert_eq!(summon(&mut miss, side, "magicman", 420), 148);
            assert_eq!(miss.objects.get(victim).hp, 1000);
            let mut circles = Vec::new();
            for t in 0..420 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                for circle in visible_sprites(&b, "magic-circle") {
                    let x = b.objects.get(circle).pos.x;
                    if !circles.iter().any(|&(v, _)| v == x) {
                        circles.push((x, t));
                    }
                }
            }
            assert_eq!(circles.len(), 3, "circles {circles:?}");
            assert!(circles.windows(2).all(|w| w[1].1 - w[0].1 == 14));
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
            assert!(!b.is_dimmed());
        }
    }
}

#[test]
fn bombman_throws_three_columns_and_needs_enemy_floor_for_every_arm() {
    for side in 0..2 {
        for (i, damage) in [120, 140, 160].into_iter().enumerate() {
            let mut b = deal(&version("bombman", i + 1), side);
            let victim = b.player(1 - side as u8).unwrap();
            let landing = [5, 2][side];
            let gap = b.content.rules().panels.roles.broken;
            let mut direct = b.clone();
            assert_eq!(summon(&mut direct, side, "bombman", 480), 224);
            assert_eq!(direct.objects.get(victim).hp, 1000 - damage);
            advance(&mut b, 1 - side, keys::UP, 20);
            assert_eq!(b.objects.get(victim).panel.y, 1);
            let mut hole = b.clone();
            hole.set_panel_type(landing, 2, gap);
            assert_eq!(summon(&mut hole, side, "bombman", 480), 164);
            assert_eq!(hole.objects.get(victim).hp, 1000);
            let mut stolen = b.clone();
            stolen.set_panel_alliance(landing, 2, side as u8);
            assert_eq!(summon(&mut stolen, side, "bombman", 480), 224);
            assert_eq!(stolen.objects.get(victim).hp, 1000);
            let mut diagonal = b.clone();
            advance(&mut diagonal, 1 - side, keys::RIGHT, 20);
            summon(&mut diagonal, side, "bombman", 480);
            assert_eq!(diagonal.objects.get(victim).hp, 1000);
            let mut blasts = Vec::new();
            let mut launched = None;
            for t in 0..480 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if played(&b, "bombman-throw") {
                    launched = Some(t)
                }
                for o in visible_sprites(&b, "bombman-blast") {
                    let shot = b.objects.get(o);
                    if shot.timer == 1 {
                        blasts.push((shot.panel.x, shot.panel.y, t));
                    }
                }
            }
            assert_eq!(blasts.len(), 5, "{blasts:?}");
            assert_eq!(blasts[0], (landing, 2, launched.unwrap() + 115));
            assert!(blasts[1..].iter().all(|&(_, _, t)| t - blasts[0].2 == 7));
            assert_eq!(b.objects.get(victim).hp, 1000 - damage);
        }
    }
}

#[test]
fn bass_marks_fifteen_single_row_waves_then_hits_once_across_holes() {
    for side in 0..2 {
        for button in [keys::UP, 0, keys::DOWN] {
            let mut b = deal("bass", side);
            let victim = b.player(1 - side as u8).unwrap();
            advance(&mut b, 1 - side, button, 20);
            b.set_panel_type(
                [4, 3][side],
                b.objects.get(victim).panel.y,
                b.content.rules().panels.roles.broken,
            );
            advance(&mut b, side, keys::A, 160);
            let snap = b.save_state();
            let mut waves = Vec::new();
            let mut rows = 0;
            for t in 0..460 {
                fight_tick(&mut b, 0);
                if b.is_dimmed() {
                    assert_eq!(b.objects.get(victim).hp, 1000);
                }
                for shot in visible_sprites(&b, "bass-shot") {
                    let o = b.objects.get(shot);
                    if o.timer == 1 && b.objects.sprite(shot).anim == 1 {
                        assert_eq!(o.panel.x, [3, 4][side]);
                        rows |= 1 << o.panel.y;
                        waves.push(t);
                    }
                }
            }
            assert_eq!(waves.len(), 15, "waves {waves:?}");
            assert_eq!(rows, 0b1110);
            for (i, w) in waves.windows(2).enumerate() {
                assert_eq!(w[1] - w[0], [12, 16, 8][i % 3]);
            }
            assert_eq!(b.objects.get(victim).hp, 800);
            assert!(!b.is_dimmed());
            assert!(visible_sprites(&b, "bass-shot").is_empty());
            let digest = b.digest();
            b.load_state(&snap);
            advance(&mut b, side, 0, 460);
            assert_eq!(b.digest(), digest);
        }
    }
}

#[test]
fn numberman_prefers_empty_ground_but_stays_on_the_first_occupied_column() {
    for side in 0..2 {
        let mut base = deal("numbrman", side);
        advance(&mut base, 1 - side, keys::RIGHT, 20);
        let target = base.player(1 - side as u8).unwrap();
        let front = [4, 3][side];
        assert_eq!(base.objects.get(target).panel.x, front);
        base.set_panel_type(front, 1, base.content.rules().panels.roles.broken);
        for row in [3, 2] {
            let mut b = base.clone();
            if row == 2 {
                b.set_panel_type(front, 3, b.content.rules().panels.roles.broken);
            }
            advance(&mut b, side, keys::A, 200);
            let die = visible_sprites(&b, "die")[0];
            let p = b.objects.get(die).panel;
            assert_eq!((p.x, p.y), (front, row));
            advance(&mut b, side, 0, 460);
            assert!(b.objects.get(target).hp < 1000);
        }
    }
}

#[test]
fn exe1_dimming_navis_spare_obstacles_and_sharkman_stops_on_cubes() {
    // Waterworks-comp: P0 at (2,2), P1 at (5,2), 500 HP steel cubes at (3,2) and (4,2).
    for (chip, expected_p1_hp) in [
        ("fireman", 900),
        ("woodman", 940),
        ("iceman", 940),
        ("gutsman", 960),
        ("sharkman", 1000),
    ] {
        let mut b = retail_fight("waterworks-comp");
        let p1 = b.player(1).unwrap();
        play_chip(&mut b, 0, chip, 600);
        assert_eq!(
            rocks(&b),
            [(3, 2, 500), (4, 2, 500)],
            "EXE1 {chip} must not damage steel cubes"
        );
        assert_eq!(
            b.objects.get(p1).hp,
            expected_p1_hp,
            "EXE1 {chip} enemy HP mismatch"
        );
    }

    // Comp: 500 HP steel cubes at (4,1) and (3,3) on ColorMan's fire/aqua tower rows.
    let mut b = retail_fight("comp");
    play_chip(&mut b, 0, "colorman", 600);
    assert_eq!(
        rocks(&b),
        [(3, 2, 1), (4, 2, 1), (4, 1, 500), (3, 3, 500)],
        "EXE1 colorman must not damage arena rocks"
    );
}

#[test]
fn exe1_earth_steel_and_rockcube_shatter_with_distinct_debris_palettes() {
    let capture_debris_palette = |b: &mut Battle, max_ticks: usize| -> Option<u8> {
        for _ in 0..max_ticks {
            fight_tick(b, 0);
            for r in visible_sprites(b, "rock") {
                let anim = b.objects.sprite(r).anim;
                if anim == 2 || anim == 3 {
                    return Some(b.objects.sprite(r).look.palette);
                }
            }
        }
        None
    };

    // 1. Earth block (1 HP) -> palette 3 (Eff17 entry 4).
    let mut earth = retail_fight("comp");
    fight_tick_on_side(&mut earth, 0, keys::B);
    assert_eq!(
        capture_debris_palette(&mut earth, 30),
        Some(3),
        "earth block must shatter with palette 3"
    );

    // 2. Steel block (500 HP) -> palette 4 (Eff17 entry 5) on timeout/break.
    let mut steel = retail_fight("waterworks-comp");
    let cube = visible_sprites(&steel, "rock")[0];
    steel.objects.get_mut(cube).timer = 2;
    assert_eq!(
        capture_debris_palette(&mut steel, 10),
        Some(4),
        "steel block must shatter with palette 4"
    );

    // 3. RockCube (200 HP) -> palette 0 (Eff17 entry 1).
    let mut rc = shield_fight(0, "rockcube");
    let cube = visible_sprites(&rc, "rock")[0];
    rc.objects.get_mut(cube).timer = 2;
    assert_eq!(
        capture_debris_palette(&mut rc, 10),
        Some(0),
        "RockCube must shatter with palette 0"
    );
}
