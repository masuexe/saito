//! Shared EXE1 and OSS timing checks, run in each pack's battle harness.
use super::*;

#[test]
fn mine_repeats_one_permutation_and_stays_hidden_after_the_last_flash() {
    for side in 0..2 {
        for chip in ["mine1", "mine2", "mine3"] {
            let mut b = field_battle(chip, side);
            let mut flashes = vec![];
            for t in 0..275 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                for r in visible_sprites(&b, "mine") {
                    let p = b.objects.get(r).panel;
                    flashes.push((t, (p.x, p.y)));
                }
            }
            assert_eq!(flashes.len(), 30, "{chip} side {side}");
            let mut first = std::collections::HashSet::new();
            for (i, &(t, tile)) in flashes.iter().enumerate() {
                assert_eq!(t, flashes[0].0 + i / 2 * 4 + i % 2);
                assert_eq!(tile, flashes[i / 2 % 8 * 2].1);
                if i < 16 && i % 2 == 0 {
                    assert!(first.insert(tile));
                }
            }
        }
    }
}

#[test]
fn relay_keeps_transmitting_while_the_drone_descends_and_patrols() {
    for side in 0..2 {
        for (chip, speed) in [("remobit1", 0x4ccc), ("remobit2", 0x8000), ("remobit3", 0xb333)] {
            let mut b = field_battle(chip, side);
            let mut heights = vec![];
            let mut ys = vec![];
            let mut first_bolt = None;
            for t in 0..360 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                let parts = visible_sprites(&b, "remobit");
                for &r in &parts {
                    let o = b.objects.get(r);
                    match b.objects.sprite(r).anim {
                        0 => {
                            assert!(parts.iter().any(|&s| b.objects.sprite(s).anim == 5));
                            heights.push(o.pos.z);
                            ys.push(o.pos.y);
                        }
                        1 if first_bolt.is_none() => first_bolt = Some(heights.len()),
                        _ => {}
                    }
                }
            }
            assert_eq!(heights[..41], (0..=40).rev().map(|z| z << 16).collect::<Vec<_>>());
            assert_eq!(first_bolt, Some(72));
            let start = if chip == "remobit1" { 104 } else { 103 };
            assert_eq!(ys[start - 1], ys[0]);
            assert_eq!(ys[start] - ys[0], speed, "{chip} side {side}");
        }
    }
}

#[test]
fn anubis_drains_on_the_rom_counter_phase_only_on_live_ticks() {
    let mut b = field_battle("anubis", 0);
    let victim = b.player(1).unwrap();
    let hp = b.objects.get(victim).hp;
    let mut drains = vec![];
    for t in 0..280 {
        fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        if b.objects.get(victim).hp < hp - drains.len() as u16 {
            let idol = visible_sprites(&b, "anubis")[0];
            drains.push(b.objects.get(idol).timer);
        }
    }
    assert_eq!(&drains[..4], &DRAIN_TICKS);
}

#[test]
fn time_bombs_prefer_the_open_row_of_the_first_solid_enemy_column() {
    for side in 0..2 {
        for chip in ["timebom1", "timebom2", "timebom3"] {
            let mut b = field_battle(chip, side);
            let front = [4, 3][side];
            let next = [5, 2][side];
            for y in 1..=3 {
                b.set_panel_type(front, y, b.content.rules().panels.roles.broken);
            }
            // Opposing navi occupies row 2, leaving only row 1.
            b.set_panel_type(next, 3, b.content.rules().panels.roles.broken);
            for t in 0..200 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
            }
            let bomb = visible_sprites(&b, "time-bomb")[0];
            let p = b.objects.get(bomb).panel;
            assert_eq!((p.x, p.y), (next, 1));
        }
    }
}

#[test]
fn time_bomb_uses_the_upper_31_bits_for_the_row() {
    for seed in [0, 1, 2, 3] {
        let mut b = field_battle("timebom1", 0);
        b.rng.state = seed;
        for t in 0..200 {
            fight_tick_on_side(&mut b, 0, if t == 0 { keys::A } else { 0 });
        }
        let bomb = visible_sprites(&b, "time-bomb")[0];
        let roll = (seed.rotate_left(1).wrapping_add(1) ^ 0x873c_a9e5) >> 1;
        assert_eq!(b.objects.get(bomb).panel.y, 3 - (roll % 3) as u8, "seed {seed}");
    }
}
