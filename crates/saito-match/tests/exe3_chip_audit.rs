//! EXE3 regression scenarios and controls for docs/exe3-chip-audit.md.

#[path = "support/chip_battle.rs"]
mod chip_battle;

use chip_battle::{inject_chip, load_content, ready_battle};
use saito_battle::battle::{Battle, TickEvents};
use saito_battle::collision::{f1, timer};
use saito_battle::content::StatRole;
use saito_battle::input::{PlayerTick, keys::*};
use saito_content_api::{FieldValue, Registry};
use saito_match::ids;

fn fight() -> Battle {
    let mut b = ready_battle(&load_content("exe3"), "exe3");
    let p = b.player(0).unwrap();
    b.objects.get_mut(p).hp = 1200; // Allow recovery to be measured.
    assert_eq!((position(&b, 0), position(&b, 1)), ((2, 2), (5, 2)));
    b
}

fn position(b: &Battle, side: u8) -> (u8, u8) {
    let panel = b.objects.get(b.player(side).unwrap()).panel;
    (panel.x, panel.y)
}

fn tick(b: &mut Battle, side: u8, held: u16) {
    let mut input = [PlayerTick::default(); 2];
    input[side as usize].held = held;
    b.tick(&input, TickEvents::default());
    assert!(!b.is_stopped(), "{:?}", b.round_end());
}

fn walk(b: &mut Battle, side: u8, key: u16) {
    tick(b, side, key);
    for _ in 0..15 {
        tick(b, side, 0);
    }
}

fn equip(b: &mut Battle, side: u8, key: &str) {
    let c = b.content.clone();
    let chip = ids::chip(&c, "exe3", key).unwrap_or_else(|| panic!("missing {key}"));
    inject_chip(b, &c, side as usize, chip);
}

#[derive(Default)]
struct Trace {
    damage: u16,
    heal: i32,
    hits: Vec<(usize, u16)>,
    target_flash: u16,
    immobilize: u16,
    user_flash: u16,
    spawns: Vec<(usize, u8, u8)>,
}

fn trace(b: &mut Battle, key: &str, ticks: usize, buttons: &[u16], watch: Option<&str>) -> Trace {
    equip(b, 0, key);
    let user = b.player(0).unwrap();
    let target = b.player(1).unwrap();
    let start = b.objects.get(user).hp;
    let mut hp = b.objects.get(target).hp;
    let mut out = Trace::default();
    let mut previous = Vec::new();
    for t in 0..ticks {
        tick(b, 0, buttons.get(t).copied().unwrap_or(0));
        let after = b.objects.get(target).hp;
        if after < hp {
            out.hits.push((t, hp - after));
            out.damage += hp - after;
        }
        hp = after;
        for (r, peak) in [(user, &mut out.user_flash), (target, &mut out.target_flash)] {
            if let Some(id) = b.objects.get(r).collision {
                *peak = (*peak).max(b.collision.get(id).status_timers[timer::FLASH]);
            }
        }
        if let Some(id) = b.objects.get(target).collision {
            out.immobilize = out
                .immobilize
                .max(b.collision.get(id).status_timers[timer::IMMOBILIZE]);
        }
        if let Some(kind) = watch {
            let current: Vec<_> = b
                .objects
                .in_order()
                .filter(|&r| b.local_kind_key(r) == kind)
                .collect();
            for &r in &current {
                if !previous.contains(&r) {
                    let panel = b.objects.get(r).panel;
                    out.spawns.push((t, panel.x, panel.y));
                }
            }
            previous = current;
        }
    }
    out.heal = i32::from(b.objects.get(user).hp) - i32::from(start);
    assert_eq!(b.hands[0].remaining(), 0, "{key} unused");
    println!(
        "{key} damage={} user_hp_delta={} target_flash={} user_flash={} hits={:?} spawns={:?}",
        out.damage, out.heal, out.target_flash, out.user_flash, out.hits, out.spawns
    );
    out
}

fn play(b: &mut Battle, key: &str) -> Trace {
    trace(b, key, 800, &[A], None)
}

#[test]
fn punches_and_rockcube() {
    let base = fight();
    for (key, zeta, power, combo, command) in [
        (
            "gutpunch",
            "z-punch",
            80,
            80,
            &[DOWN, DOWN | RIGHT, RIGHT][..],
        ),
        (
            "gutstrgt",
            "z-strght",
            100,
            300,
            &[B, 0, B, DOWN, LEFT, RIGHT, B],
        ),
        (
            "gutimpct",
            "z-impact",
            160,
            560,
            &[LEFT, B, DOWN, B, DOWN, B],
        ),
    ] {
        let mut close = base.clone();
        walk(&mut close, 0, RIGHT);
        walk(&mut close, 1, RIGHT);
        let mut tap = close.clone();
        assert_eq!(play(&mut tap, key).damage, power);
        assert_eq!(position(&tap, 1), (5, 2));
        let mut held = vec![A; 5];
        for &k in command {
            held.extend([A | k; 3]);
        }
        let mut b = if key == "gutimpct" {
            close
        } else {
            base.clone()
        };
        assert_eq!(trace(&mut b, key, 170, &held, None).damage, combo);
        let mut b = base.clone();
        trace(&mut b, "rockcube", 220, &[A], None);
        let cube = b
            .objects
            .in_order()
            .find(|&r| b.local_kind_key(r) == "rockcube/rock")
            .unwrap();
        assert_eq!(b.objects.get(cube).hp, 200);
        for attack in [key, zeta] {
            let pushed = play(&mut b.clone(), attack);
            assert_eq!(pushed.damage, 200, "cube pushed by {attack}");
        }
    }
}

#[test]
fn needler_flash() {
    let base = fight();
    for (key, power) in [("needler1", 30), ("needler2", 40), ("needler3", 50)] {
        let t = play(&mut base.clone(), key);
        assert_eq!(t.hits[0].1, power);
        assert_eq!((t.target_flash, t.damage), (119, 2 * power), "{key}");
    }
}

const VIRUSES: [&str; 9] = [
    "mettaur", "bunny", "spikey", "swordy", "jelly", "mushy", "momogra", "killreye", "scuttlst",
];

#[test]
fn virus_feed_survives_peer_and_replay_encoding_and_drives_each_side() {
    use saito_battle::rules::Fact;
    use saito_content_api::Value;
    use saito_match::{Match, binary, build::Builds, check};

    let c = load_content("exe3");
    let builds = Builds::of(&c, "exe3").unwrap();
    let mut m = Match::empty(&c, "exe3").unwrap();
    m.seed = Some(42);
    let facts = |amounts: &[u8]| amounts.iter().map(|&n| Fact::Value(Value::Int(n.into()))).collect::<Vec<_>>();
    for (i, version) in ["white", "blue"].into_iter().enumerate() {
        let mut side = builds.new_build(&c, version).unwrap();
        let mut feed = [0; 38];
        feed[0] = if i == 0 { 100 } else { 0 };
        feed[3] = 100 - feed[0];
        feed[32] = if i == 0 { 25 } else { 65 };
        feed[37] = 100 - feed[32];
        side.set_fact(&c, "virus_feed", &facts(&feed)).unwrap();
        let bytes = binary::side_bytes(&c, &side);
        m.sides[i] = binary::read_side(&c, &bytes).unwrap();
        assert_eq!(m.sides[i], side);
        let errors = check::check_side(&c, "exe3", &m.rounds, &side);
        assert!(errors.is_empty(), "{errors:?}");
    }
    let bytes = binary::match_bytes(&c, &m).unwrap();
    let replay = binary::read_match(&c, &bytes).unwrap();
    assert_eq!(replay.sides, m.sides);
    let base = chip_battle::ready_match(&c, replay, None);
    assert_eq!(lock_virus(&base, "scuttlst", 5), 275);
    for (side, helmet, beam) in [(0, 140, 125), (1, 40, 165)] {
        for (key, power) in [("mettaur", helmet), ("scuttlst", beam)] {
            let mut b = base.clone();
            let target = b.player(side ^ 1).unwrap();
            let hp = b.objects.get(target).hp;
            equip(&mut b, side, key);
            tick(&mut b, side, A);
            let mut rollback = b.clone();
            for _ in 0..570 {
                tick(&mut b, side, 0);
                tick(&mut rollback, side, 0);
            }
            assert_eq!(b.digest(), rollback.digest());
            assert_eq!(hp - b.objects.get(target).hp, power, "side {side} {key}");
        }
    }
    // Each amount must be a multiple of five, each family at most 100.
    for (length, first, second) in [(37, 5, 0), (38, 12, 0), (38, 55, 50), (38, 255, 5)] {
        let mut bad = m.sides[0].clone();
        let mut feed = vec![0; length];
        feed[32] = first;
        feed[length - 1] = second;
        bad.set_fact(&c, "virus_feed", &facts(&feed)).unwrap();
        let errors = check::side_problems(&c, "exe3", &m.rounds, &bad);
        assert!(errors.iter().any(|e| e.field.as_deref() == Some("virus_feed")), "{errors:?}");
    }
}

#[test]
fn virus_timeout_uses_first_capture_from_the_versions_full_save() {
    let c = load_content("exe3");
    for (group, powers) in [
        ("white", [100, 100, 100, 145, 110, 110, 120, 100, 100]),
        ("blue", [120, 150, 100, 200, 110, 120, 160, 200, 100]),
    ] {
        let base = chip_battle::ready_battle_for_group(&c, "exe3", Some(group));
        for (key, power) in VIRUSES.into_iter().zip(powers) {
            let mut b = base.clone();
            if matches!(key, "mushy" | "momogra") {
                walk(&mut b, 1, RIGHT);
            }
            let t = play(&mut b, key);
            assert_eq!(t.damage, power, "{group} {key}");
            assert!(t.hits[0].0 >= 300 && !b.is_dimmed());
        }
    }
}

fn sprite_named(b: &Battle, r: saito_battle::object::ObjectRef, name: &str) -> bool {
    b.objects
        .sprite(r)
        .id
        .and_then(|spr| {
            b.content
                .assets
                .name(saito_content_api::AssetKind::Sprite, spr.0)
        })
        .map(ids::local)
        == Some(name)
}

fn selection_marker(b: &Battle) -> bool {
    b.objects
        .in_order()
        .any(|r| sprite_named(b, r, "virus-selection"))
}

#[test]
fn virus_entrances_finish_before_selection() {
    use saito_battle::object::flags::VISIBLE;
    let base = fight();
    for side in [0, 1] {
        for (key, ready, height) in [
            ("mettaur", 85, 30),
            ("bunny", 48, 30),
            ("spikey", 34, 30),
            ("swordy", 48, 46),
            ("jelly", 28, 50),
            ("mushy", 32, 40),
            ("momogra", 13, 30),
            ("killreye", 28, 50),
            ("scuttlst", 28, 50),
        ] {
            let mut b = base.clone();
            equip(&mut b, side, key);
            let mut elapsed: i32 = 0;
            for frame in 0..200 {
                tick(&mut b, side, if frame == 0 || elapsed == 7 { A } else { 0 });
                let Some(r) = b.objects.in_order().find(|&r| {
                    b.local_kind_key(r) == "viruses/virus-controller"
                        && b.objects.sprite(r).id.is_some()
                }) else {
                    continue;
                };
                let t = elapsed;
                let actor = b.objects.get(r);
                let marker = b
                    .objects
                    .in_order()
                    .find(|&o| sprite_named(&b, o, "virus-selection"));
                assert_eq!(marker.is_some(), t == ready, "{key} tick {t}");
                let hidden = matches!(key, "bunny" | "spikey") && t < 3;
                assert_eq!(actor.flags & VISIBLE == 0, hidden, "{key} tick {t}");
                if hidden {
                    let ring = b
                        .objects
                        .in_order()
                        .find(|&o| sprite_named(&b, o, "immobilized"))
                        .unwrap();
                    let fx = b.objects.get(ring);
                    let (anim, z) = if key == "bunny" { (5, 16) } else { (3, 32) };
                    assert_eq!((fx.anim, fx.pos.z), (anim, z << 16));
                }
                match key {
                    "mettaur" => {
                        assert_eq!(actor.anim, if t < 54 { 3 } else { 4 });
                        let n = (t - 4).max(0);
                        let z = (140 << 16) - n * (n + 1) * 0x2000;
                        if (39..49).contains(&t) {
                            assert!(matches!(actor.pos.z, 0 | 0x10000));
                        } else {
                            assert_eq!(actor.pos.z, z.max(0), "tick {t}");
                        }
                    }
                    "bunny" => assert_eq!(
                        actor.anim,
                        if t < 10 {
                            1
                        } else if t < 17 {
                            2
                        } else {
                            0
                        }
                    ),
                    "mushy" => assert_eq!(
                        actor.anim,
                        if t < 5 {
                            1
                        } else if t < 11 {
                            2
                        } else {
                            0
                        }
                    ),
                    "momogra" => assert_eq!(actor.anim, 2),
                    "spikey" => assert_eq!(actor.anim, 0),
                    _ => {
                        let look = b.objects.sprite(r).look;
                        assert_eq!(look.alpha, (t < 16).then_some(t as u8), "{key} tick {t}");
                        assert_eq!(look.mosaic.is_some(), key == "scuttlst" && t < 15);
                    }
                }
                elapsed += 1;
                if let Some(marker) = marker {
                    assert_eq!(b.objects.get(marker).pos.z, height << 16);
                    break;
                }
            }
            assert_eq!(elapsed, ready + 1, "{key} side {side}");
        }
    }
}

#[test]
fn blocked_helmet_and_mound_skip_the_entrance() {
    let mut base = fight();
    play(&mut base, "rockcube");
    for key in ["mettaur", "momogra"] {
        let mut b = base.clone();
        equip(&mut b, 0, key);
        let mut started = false;
        for t in 0..180 {
            tick(&mut b, 0, if t == 0 { A } else { 0 });
            started |= b.is_dimmed();
            assert!(!selection_marker(&b));
            assert!(!b.objects.in_order().any(|r| sprite_named(&b, r, key)
                && b.objects.get(r).flags & saito_battle::object::flags::VISIBLE != 0));
        }
        assert!(started && !b.is_dimmed());
    }
}

#[test]
fn scuttlst_attack_sprites_start_at_their_rom_offsets_on_both_sides() {
    let base = fight();
    for side in [0, 1] {
        let direction = if side == 0 { 1 } else { -1 };
        for (palette, sprite, offset) in [
            (4, "scuttlst-beam", 96),
            (0, "fire-pillar", 40),
            (1, "rockcube-obj", 40),
            (2, "lightning", 80),
            (3, "rope-vine", 80),
            (5, "scuttlst-beam", 96),
        ] {
            let mut b = base.clone();
            equip(&mut b, side, "scuttlst");
            tick(&mut b, side, A);
            let mut origin = None;
            let mut seen = false;
            for _ in 0..200 {
                let mut press = false;
                if origin.is_none() && selection_marker(&b) {
                    if let Some(r) = b.objects.in_order().find(|&r| {
                        b.local_kind_key(r) == "viruses/virus-controller"
                            && b.objects.sprite(r).look.palette == palette
                    }) {
                        origin = Some(b.objects.get(r).pos);
                        press = true;
                    }
                }
                tick(&mut b, side, if press { A } else { 0 });
                if let Some(r) = b.objects.in_order().find(|&r| sprite_named(&b, r, sprite)) {
                    let start = origin.expect("palette selected");
                    let pos = b.objects.get(r).pos;
                    assert_eq!(
                        (pos.x - start.x, pos.y - start.y, pos.z),
                        (direction * offset << 16, 0, 0),
                        "side {side} palette {palette} {sprite}"
                    );
                    if matches!(sprite, "scuttlst-beam" | "rockcube-obj") {
                        assert_eq!(b.objects.sprite(r).look.hflip, side == 0);
                    }
                    seen = true;
                    break;
                }
            }
            assert!(seen, "side {side} palette {palette} never showed {sprite}");
        }
    }
}

#[test]
fn virus_hud_omits_the_first_tiers_damage() {
    use saito_battle::content::ChipFlags;

    let b = fight();
    for key in VIRUSES {
        let chip = ids::chip(&b.content, "exe3", key).unwrap();
        let flags = b.content.chip(chip).flags;
        assert!(!flags.has(ChipFlags::HAS_DAMAGE), "{key} battle HUD");
        assert!(
            flags.has(ChipFlags::DAMAGE_SHOWN_VARIABLE),
            "{key} custom screen"
        );
    }
}

#[test]
fn swordy_blade_tracks_the_body_and_disappears_with_it() {
    let base = fight();
    for side in [0, 1] {
        let mut b = base.clone();
        equip(&mut b, side, "swordy");
        let mut palettes = [false; 4];
        let mut swung = false;
        for t in 0..620 {
            tick(&mut b, side, if t == 0 { A } else { 0 });
            let Some(blade) = b
                .objects
                .in_order()
                .find(|&r| sprite_named(&b, r, "swordy-blade"))
            else {
                continue;
            };
            if b.objects.get(blade).flags & saito_battle::object::flags::VISIBLE == 0 {
                continue;
            }
            let body = b
                .objects
                .in_order()
                .find(|&r| sprite_named(&b, r, "swordy"))
                .unwrap();
            let actor = b.objects.get(body);
            let look = b.objects.sprite(blade).look;
            assert_ne!(actor.flags & saito_battle::object::flags::VISIBLE, 0);
            assert_eq!(b.objects.get(blade).pos, actor.pos);
            assert_eq!(b.objects.get(blade).anim, actor.anim);
            assert_eq!(look.hflip, side == 0);
            assert_eq!(look.alpha, b.objects.sprite(body).look.alpha);
            assert_eq!(look.palette, b.objects.sprite(body).look.palette);
            palettes[look.palette as usize] = true;
            swung |= actor.anim == 2;
        }
        assert_eq!(palettes, [true; 4]);
        assert!(swung);
        assert!(
            !b.objects
                .in_order()
                .any(|r| sprite_named(&b, r, "swordy-blade"))
        );
    }
}

// Press A on a specific palette while the virus is cycling. Replaying from
// that frame must reproduce the same hit, including the weighted draws.
fn lock_virus(base: &Battle, key: &str, palette: u8) -> u16 {
    let mut b = base.clone();
    equip(&mut b, 0, key);
    for t in 0..400 {
        tick(&mut b, 0, if t == 0 { A } else { 0 });
        if selection_marker(&b)
            && b.objects.in_order().any(|r| {
                b.local_kind_key(r) == "viruses/virus-controller"
                    && b.objects.get(r).flags & saito_battle::object::flags::VISIBLE != 0
                    && b.objects.sprite(r).look.palette == palette
            })
        {
            let mut replay = b.clone();
            let target = b.player(1).unwrap();
            let mut hits = Vec::new();
            let vines = (key, palette) == ("scuttlst", 3);
            let mut vine_ticks = Vec::new();
            let mut active_ticks = 0;
            for t in 0..250 {
                let hp = b.objects.get(target).hp;
                let input = if t == 0 { A } else { 0 };
                tick(&mut b, 0, input);
                tick(&mut replay, 0, input);
                let left = b.objects.get(target).hp;
                if !b.is_dimmed() {
                    active_ticks += 1;
                }
                if left < hp {
                    hits.push(hp - left);
                    if vines && hits.len() > 1 {
                        assert!(!b.is_dimmed());
                        vine_ticks.push(active_ticks);
                    }
                }
                if vines && active_ticks == 125 {
                    break;
                }
            }
            assert!(
                !b.is_dimmed(),
                "{key} did not accept A on palette {palette}"
            );
            assert!(!selection_marker(&b));
            assert_eq!(b.digest(), replay.digest());
            if vines {
                assert_eq!(hits, [100, 30, 30], "vine damage ticks after dimming");
                assert_eq!(vine_ticks[1] - vine_ticks[0], 60);
            }
            return hits.first().copied().unwrap_or_default();
        }
    }
    panic!("{key} never showed palette {palette}")
}

#[test]
fn virus_confirm_takes_the_visible_tier() {
    let mut base = fight();
    walk(&mut base, 1, RIGHT);
    for (key, powers) in [
        ("mettaur", [100, 110, 130, 150]),
        ("bunny", [100, 110, 140, 200]),
        ("spikey", [100, 100, 120, 200]),
        ("swordy", [145, 145, 145, 145]),
        ("jelly", [110, 100, 100, 150]),
        ("mushy", [110, 110, 120, 120]),
        ("momogra", [120, 150, 180, 210]),
    ] {
        for (palette, power) in powers.into_iter().enumerate() {
            assert_eq!(
                lock_virus(&base, key, palette as u8),
                power,
                "{key} palette {palette}"
            );
        }
    }
    for (palette, power) in [100, 150, 200, 130, 100, 300].into_iter().enumerate() {
        let color = [4, 0, 1, 2, 3, 5][palette];
        assert_eq!(
            lock_virus(&base, "scuttlst", color),
            power,
            "scuttlst palette {color}"
        );
    }
    assert_eq!(lock_virus(&base, "killreye", 0), 100);
    assert_eq!(lock_virus(&base, "killreye", 9), 150);
}

#[test]
fn virus_tier_changes_reach_and_direction() {
    let base = fight();
    assert_eq!(
        lock_virus(&base, "swordy", 1),
        0,
        "wide slash is only one panel deep"
    );
    assert_eq!(lock_virus(&base, "swordy", 3), 145);
    for (key, palette, damage) in [("killreye", 3, 150), ("killreye", 6, 150)] {
        assert_eq!(
            lock_virus(&base, key, palette),
            0,
            "diagonal must miss the middle row"
        );
        let mut b = base.clone();
        walk(&mut b, 1, RIGHT);
        walk(&mut b, 1, if palette == 3 { UP } else { DOWN });
        assert_eq!(lock_virus(&b, key, palette), damage);
    }
    let mut b = base.clone();
    walk(&mut b, 1, UP);
    assert_eq!(
        lock_virus(&b, "scuttlst", 0),
        150,
        "the pillar tracks the next column"
    );
    assert_eq!(
        lock_virus(&b, "scuttlst", 1),
        0,
        "the ice block keeps its row"
    );
    assert_eq!(
        lock_virus(&b, "scuttlst", 2),
        130,
        "lightning seeks the target"
    );
}

#[test]
fn terrain_and_summons() {
    let base = fight();
    let panels = &base.content.rules().panels.roles;
    for kind in [panels.broken, panels.missing] {
        let mut b = base.clone();
        b.set_panel_type(3, 2, kind);
        walk(&mut b, 0, RIGHT);
        assert_eq!(position(&b, 0), (2, 2));
        trace(&mut b, "airshoes", 220, &[A], None);
        walk(&mut b, 0, RIGHT);
        assert_eq!(position(&b, 0), (3, 2));
    }
    let mut b = base.clone();
    walk(&mut b, 1, RIGHT);
    let drops = trace(&mut b, "shotmetr", 450, &[A], Some("meteor/meteor-fall")).spawns;
    assert_eq!(drops.len(), 9);
    for (i, &(t, x, y)) in drops.iter().enumerate() {
        assert_eq!((t - drops[0].0, x, y), (i * 21, 4, 1 + (i % 3) as u8));
    }
    let mut moving = [0; 161];
    moving[0] = A;
    moving[160] = LEFT;
    let retarget = trace(
        &mut base.clone(),
        "shotmetr",
        450,
        &moving,
        Some("meteor/meteor-fall"),
    );
    assert_eq!(retarget.spawns.first().unwrap().1, 4);
    assert_eq!(retarget.spawns.last().unwrap().1, 5);
    assert!(retarget.damage > 0);
    let mut b = base.clone();
    for y in 1..=3 {
        b.set_panel_type(4, y, panels.missing);
    }
    let mut holes = b.clone();
    equip(&mut b, 1, "airshoes");
    tick(&mut b, 1, A);
    for _ in 0..220 {
        tick(&mut b, 1, 0);
    }
    walk(&mut b, 1, RIGHT);
    assert_eq!(position(&b, 1), (4, 2));
    let hovering = trace(&mut b, "shotmetr", 450, &[A], Some("meteor/meteor-fall"));
    assert_eq!((hovering.spawns.len(), hovering.damage), (9, 200));
    let mut b = base.clone();
    assert_eq!(play(&mut b, "godstone").damage, 0);
    b.set_panel_type(3, 2, panels.missing);
    let stones = trace(&mut b, "godstone", 800, &[A], Some("mega/godstone-boulder"));
    assert!((9..=15).contains(&stones.spawns.len()));
    let mut b = base.clone();
    trace(&mut b, "rockcube", 220, &[A], None);
    assert_eq!(play(&mut b, "poltrgst").damage, 150);
    for b in [&mut base.clone(), &mut holes] {
        let t = trace(b, "momquake", 800, &[A], Some("navis/drillman-boulder"));
        assert!(
            (25..=26).contains(&t.immobilize),
            "immobilize {}",
            t.immobilize
        );
        let rocks = t.spawns;
        assert_eq!(rocks.len(), 20);
        for (first, second) in rocks.iter().zip(rocks.iter().skip(1)) {
            assert_eq!(second.0 - first.0, 25);
            assert_ne!((first.1, first.2), (second.1, second.2));
        }
    }
}

#[test]
fn navi_and_giga_chips() {
    let base = fight();
    for (key, damage, hp) in [
        ("roll", 60, 30),
        ("rollv2", 90, 50),
        ("rollv3", 120, 80),
        ("bigheart", 450, 300),
    ] {
        let t = play(&mut base.clone(), key);
        assert_eq!((t.damage, t.heal), (damage, hp));
    }
    for (key, power) in [
        ("beastman", 40),
        ("beastmnv2", 50),
        ("beastmnv3", 60),
        ("beastmnv4", 70),
        ("beastmnv5", 80),
    ] {
        let t = play(&mut base.clone(), key);
        assert_eq!((t.hits.len(), t.damage), (3, 3 * power), "{key}");
    }
    let mash = trace(
        &mut base.clone(),
        "beastman",
        400,
        &[A, B].repeat(170),
        None,
    );
    assert!(mash.hits.len() > 3);
    for (key, power) in [
        ("drillman", 70),
        ("drillmnv2", 90),
        ("drillmnv3", 110),
        ("drillmnv4", 130),
        ("drillmnv5", 150),
    ] {
        let t = play(&mut base.clone(), key);
        assert_eq!((t.hits.len(), t.damage), (2, 2 * power), "{key}");
    }
    assert_eq!(play(&mut base.clone(), "kingman").damage, 0);
    for (key, power) in [
        ("kingman", 140),
        ("kingmanv2", 170),
        ("kingmanv3", 200),
        ("kingmanv4", 240),
        ("kingmanv5", 280),
    ] {
        let mut b = base.clone();
        walk(&mut b, 1, LEFT);
        assert_eq!(position(&b, 1), (6, 2));
        assert_eq!(play(&mut b, key).damage, power, "{key}");
    }
    for key in ["bass", "navrcycl"] {
        assert_eq!(play(&mut base.clone(), key).damage, 0);
    }
    let mut b = base.clone();
    trace(&mut b, "hole", 510, &[A], None);
    assert_eq!(play(&mut b, "bass").damage, 360);
    let sigma = trace(
        &mut base.clone(),
        "alpharmsg",
        800,
        &[A],
        Some("giga/alpha-shot"),
    );
    assert_eq!(
        (sigma.spawns.len(), sigma.hits.len(), sigma.damage),
        (16, 8, 400)
    );
    assert_eq!(play(&mut base.clone(), "alpharmom").damage, 500);
    assert_eq!(play(&mut base.clone(), "bassgs").damage, 700);
    for (key, boosted) in [("roll", 150), ("beastman", 210), ("bigheart", 720)] {
        let mut b = base.clone();
        equip(&mut b, 1, key);
        b.hands[1].attack_bonus[0] = 30;
        let p = b.player(0).unwrap();
        let start = b.objects.get(p).hp;
        tick(&mut b, 1, A);
        for _ in 0..674 {
            tick(&mut b, 1, 0);
        }
        let original = start - b.objects.get(p).hp;
        assert_eq!(original, boosted);
        assert_eq!(
            play(&mut b, "navrcycl").damage,
            original,
            "recycle opponent's boosted {key}"
        );
    }
}

#[test]
fn zeta_countdown_belongs_to_the_user_and_expires() {
    let base = fight();
    for (i, key) in [
        "z-canon1", "z-canon2", "z-canon3", "z-punch", "z-strght", "z-impact", "z-varibl",
        "z-yoyo1", "z-yoyo2", "z-yoyo3", "z-step1", "z-step2",
    ]
    .into_iter()
    .enumerate()
    {
        let mut b = base.clone();
        let side = (i % 2) as u8;
        let pa = ids::chip(&b.content, "exe3", key).unwrap();
        equip(&mut b, side, key);
        for t in 0..310 {
            tick(&mut b, side, if t == 0 { A } else { 0 });
            let Some(FieldValue::U16(left)) = b.stat(side, StatRole::PaTicks) else {
                panic!("missing PA ticks")
            };
            if left == 0 && t < 5 {
                continue;
            }
            assert_eq!(
                b.stat(side ^ 1, StatRole::PaCountdown),
                Some(FieldValue::Ref(None))
            );
            assert_eq!(
                b.stat(side, StatRole::PaCountdown),
                Some(FieldValue::Ref(
                    (left > 0).then_some((Registry::Chip, pa.0))
                )),
                "{key} tick {t}"
            );
            if t == 5 {
                assert!((295..=300).contains(&left));
            }
            if t == 309 {
                assert_eq!(left, 0);
            }
        }
    }
}

#[test]
fn double_hero_fires_between_slashes_on_both_sides() {
    let base = fight();
    for (key, hits, interval, spark) in [
        ("deuxhero", 7, 20, "hit-sparks"),
        ("2xhero", 10, 10, "pink-flash"),
    ] {
        for side in [0, 1] {
            let mut b = base.clone();
            let user = b.player(side).unwrap();
            let target = b.player(side ^ 1).unwrap();
            let origin = b.objects.get(user).pos;
            let dx = if side == 0 { 10 << 16 } else { -10 << 16 };
            let mut hp = b.objects.get(target).hp;
            let mut impacts = Vec::new();
            let mut volleys = Vec::new();
            let mut charges = Vec::new();
            equip(&mut b, side, key);
            for t in 0..550 {
                tick(&mut b, side, if t == 0 { A } else { 0 });
                let after = b.objects.get(target).hp;
                if after != hp {
                    assert_eq!(hp - after, 70);
                    impacts.push(t);
                    hp = after;
                }
                let Some(gunner) = b
                    .objects
                    .in_order()
                    .find(|&r| b.local_kind_key(r) == "pa/2xhero-gunner")
                else {
                    continue;
                };
                assert!(!b.visible_to(user, side));
                let proto = b
                    .objects
                    .in_order()
                    .find(|&r| sprite_named(&b, r, "protoman"))
                    .unwrap();
                for (r, sign) in [(gunner, 1), (proto, -1)] {
                    assert!(b.visible_to(r, side));
                    let pos = b.objects.get(r).pos;
                    assert_eq!(
                        (pos.x - origin.x, pos.y - origin.y),
                        (sign * dx, sign * (8 << 16))
                    );
                }
                let glows: Vec<_> = b
                    .objects
                    .in_order()
                    .filter(|&r| sprite_named(&b, r, "charge-glow"))
                    .collect();
                if let Some(&glow) = glows.first() {
                    assert_eq!(glows.len(), 2);
                    let anim = b.objects.get(glow).anim;
                    assert!(glows.iter().all(|&r| b.objects.get(r).anim == anim));
                    if charges.last() != Some(&anim) {
                        charges.push(anim);
                    }
                }
                if b.objects.get(gunner).anim == 0x0c && b.objects.sprite(gunner).steps == 1 {
                    assert!(b.objects.in_order().any(|r| sprite_named(&b, r, spark)));
                    assert!(
                        b.objects
                            .in_order()
                            .any(|r| sprite_named(&b, r, "sword-slash"))
                    );
                    volleys.push(t);
                }
            }
            assert_eq!(charges, [0, 1, 2]);
            assert_eq!(impacts.len(), hits);
            assert!(impacts.windows(2).all(|p| p[1] - p[0] == 25));
            assert_eq!(
                volleys.len(),
                if hits == 7 { 7 } else { 22 },
                "{key} {volleys:?}"
            );
            assert!(volleys.windows(2).all(|p| p[1] - p[0] == interval));
            assert!(b.visible_to(user, side) && !b.is_dimmed());
        }
    }
}

#[test]
fn master_style_splits_then_scatters_the_finisher_across_the_field() {
    let mut b = fight();
    let user = b.player(0).unwrap();
    let origin = b.objects.get(user).pos;
    let mut split = false;
    let mut charge = Vec::new();
    let mut blasts = std::collections::BTreeMap::new();
    equip(&mut b, 0, "mstrstyl");
    for t in 0..680 {
        tick(&mut b, 0, if t == 0 { A } else { 0 });
        for r in b.objects.in_order() {
            let o = b.objects.get(r);
            if b.local_kind_key(r) == "pa/mstrstyl-orbit-clone" {
                assert_eq!(
                    b.objects.sprite(r).look.palette,
                    [6, 9, 3][o.anim as usize - 1]
                );
                if o.timer == 63 {
                    let (x, y) = ((o.pos.x - origin.x) >> 8, (o.pos.y - origin.y) >> 8);
                    assert!((3900 * 3900..=4000 * 4000).contains(&(x * x + y * y)));
                    split = true;
                }
            }
            if sprite_named(&b, r, "charge-glow") {
                assert_eq!((o.anim, o.pos), (2, origin));
                let actor = b
                    .objects
                    .in_order()
                    .find(|&p| b.local_kind_key(p) == "pa/mstrstyl-controller")
                    .unwrap();
                charge.push(b.objects.sprite(actor).look.palette);
            }
            if sprite_named(&b, r, "explosion") && o.anim == 1 {
                blasts.entry((o.pos.x, o.pos.y)).or_insert(t);
            }
        }
    }
    assert!(split);
    assert_eq!(&charge[..8], &[0, 0, 9, 6, 6, 6, 3, 0]);
    let mut ticks: Vec<_> = blasts.into_values().collect();
    ticks.sort_unstable();
    assert_eq!(ticks.len(), 18);
    assert!(ticks.windows(2).all(|p| p[1] - p[0] == 5));
    assert!(b.visible_to(user, 0) && !b.is_dimmed());
}

#[test]
fn zeta_and_multi_hit_pas() {
    let base = fight();
    for (key, power) in [("z-canon1", 40), ("z-canon2", 60), ("z-canon3", 80)] {
        let mut input = [0; 330];
        for t in [0, 150, 297, 325] {
            input[t] = A;
        }
        let t = trace(
            &mut base.clone(),
            key,
            370,
            &input,
            Some("zeta/z-canon-shot"),
        );
        assert_eq!(
            (t.user_flash, t.spawns.len(), t.hits.len(), t.damage),
            (300, 3, 9, 9 * power)
        );
    }
    for key in [
        "z-punch", "z-strght", "z-impact", "z-varibl", "z-yoyo1", "z-yoyo2", "z-yoyo3", "z-step1",
        "z-step2",
    ] {
        assert_eq!(play(&mut base.clone(), key).user_flash, 300, "{key}");
    }
    for (key, hits, power) in [
        ("deuxhero", 7, 70),
        ("2xhero", 10, 70),
        ("h-burst", 5, 100),
        ("timebom", 1, 500),
    ] {
        let t = play(&mut base.clone(), key);
        assert_eq!((t.hits.len(), t.damage), (hits, hits as u16 * power));
    }
    let master = trace(
        &mut base.clone(),
        "mstrstyl",
        700,
        &[A],
        Some("pa/mstrstyl-strike"),
    );
    assert_eq!(
        (master.damage, master.hits.len(), master.spawns.len()),
        (900, 9, 8)
    );
    for (i, &(t, x, y)) in master.spawns.iter().enumerate() {
        assert_eq!(
            (t - master.spawns[0].0, x, y),
            (30 * i, if i % 2 == 0 { 6 } else { 4 }, 2)
        );
    }
    assert_eq!(play(&mut base.clone(), "stepcros").damage, 260);
    let cross = play(&mut base.clone(), "evilcut");
    assert_eq!(cross.damage, 600);
    assert_eq!(cross.hits.last().unwrap().1, 300);
}

#[test]
fn invis_and_guard_interactions() {
    let base = fight();
    for (defense, wait, flag) in [("invis", 35, f1::INVISIBLE), ("guard", 5, f1::GUARD)] {
        for key in [
            "timebom",
            "timebomb",
            "h-burst",
            "deuxhero",
            "2xhero",
            "mstrstyl",
            "bassgs",
            "roll",
            "bigheart",
            "alpharmsg",
            "alpharmom",
            "poltrgst",
            "godstone",
        ] {
            if defense == "guard" && matches!(key, "timebom" | "timebomb" | "h-burst") {
                continue;
            }
            let mut b = base.clone();
            if matches!(key, "h-burst" | "poltrgst") {
                trace(&mut b, "rockcube", 220, &[A], None);
            }
            if key == "h-burst" {
                walk(&mut b, 1, RIGHT);
            }
            if key == "godstone" {
                b.set_panel_type(3, 2, base.content.rules().panels.roles.missing);
            }
            equip(&mut b, 1, defense);
            tick(&mut b, 1, A);
            for _ in 0..wait {
                tick(&mut b, 1, 0);
            }
            let id = b.objects.get(b.player(1).unwrap()).collision.unwrap();
            assert_ne!(b.collision.get(id).f1 & flag, 0, "{defense} inactive");
            println!("{defense} vs {key}");
            let t = play(&mut b, key);
            let expected = match key {
                "bassgs" => 700,
                "mstrstyl" => 100, // Only the finisher bypasses both defenses.
                "alpharmom" if defense == "guard" => 500,
                "godstone" if defense == "guard" => 450,
                _ => 0,
            };
            assert_eq!(t.damage, expected, "{defense} vs {key}");
        }
    }
}
