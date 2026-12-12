//! S-326: Characterization and reproduction audit tests for TREZ MMBN2 & MMBN3 glitches
//! against Saito's current simulation (no gameplay behavior altered).
//!
//! Run with:
//!   cargo test -p saito-match --test exe2_exe3_glitch_audit -- --nocapture --test-threads=1

use saito_battle::battle::{Battle, TickEvents};
use saito_battle::collision::{f1, timer};
use saito_battle::content::{ChipCode, ChipFlags, Content};
use saito_battle::custom::FolderChip;
use saito_battle::dimming::DimmingState;
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_battle::kinds::player::{NaviAction, navi_action, panel_coordinates};
use saito_battle::object::{ObjectRef, PanelPos, Vec3};
use saito_battle::rules::Fact;
use saito_content_api::{ChipHandle, EntryHandle, Registry, Value};
use saito_match::build::{Builds, Checked};
use saito_match::ruleset::Rulesets;
use saito_match::{Folder, Match, Side, Wrong, ids};
use std::path::Path;
use std::sync::{Arc, OnceLock};

fn load_game(game: &str) -> Arc<Content> {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
    let mut report = saito_content::report::Report::default();
    let read = saito_content::index::read(dir, &[game.to_string()], &mut report)
        .unwrap_or_else(|| panic!("failed to load {game}: {report}"));
    let mut c = Content::default();
    c.scripts = read.scripts();
    c.presentation = saito_content::presentation::read(&read.dir.join(game), game).unwrap();
    c.strings = read.strings;
    c.background_pool = saito_content::locale::background_pool(&read.dir);
    c.define().unwrap_or_else(|e| panic!("{}", e.message));
    Arc::new(c)
}

fn exe2() -> Arc<Content> {
    static EXE2: OnceLock<Arc<Content>> = OnceLock::new();
    EXE2.get_or_init(|| load_game("exe2")).clone()
}

fn exe3() -> Arc<Content> {
    static EXE3: OnceLock<Arc<Content>> = OnceLock::new();
    EXE3.get_or_init(|| load_game("exe3")).clone()
}

fn chip_code(c: char) -> ChipCode {
    match c {
        '*' => ChipCode::ASTERISK,
        'A'..='Z' => ChipCode(c as u8 - b'A'),
        _ => panic!("invalid chip code {c:?}"),
    }
}

fn new_match(content: &Arc<Content>, game: &str) -> Match {
    let builds = Builds::of(content, game).unwrap();
    let group = if game == "exe3" { "blue" } else { "" };
    let s0 = builds.new_build(content, group).unwrap();
    let s1 = builds.new_build(content, group).unwrap();
    let mut m = Match { sides: [s0, s1], ..Match::empty(content, game).unwrap() };
    let stage_name = if game == "exe3" { "light-1" } else { "comp" };
    m.rounds[0].stage = ids::stage(content, game, stage_name);
    assert!(m.rounds[0].stage.is_some(), "unknown stage {stage_name} for {game}");
    m
}

fn start_fight_match(content: &Arc<Content>, game: &str, seed: u32, configure: impl FnOnce(&mut Match)) -> Battle {
    let mut m = new_match(content, game);
    configure(&mut m);
    let mut setup = m.round(content, seed);
    setup.custom_screen_limit = Some(1);
    let mut b = Battle::new(setup, content.clone());
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    for _ in 0..400 {
        let p0 = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { PlayerTick::default() };
        let p1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { PlayerTick::default() };
        b.tick(&[p0, p1], TickEvents::default());
        if !b.paused && b.round.battle_time > 15 {
            break;
        }
    }
    assert!(!b.paused, "{game} fight should have started");
    for side in 0..2 {
        b.stats[side].support = None;
    }
    b
}

fn start_fight_game(content: &Arc<Content>, game: &str, seed: u32, configure: impl FnOnce(&mut [Side; 2])) -> Battle {
    start_fight_match(content, game, seed, |m| configure(&mut m.sides))
}

fn set_pos(b: &mut Battle, r: ObjectRef, x: u8, y: u8) {
    let cid = b.objects.get(r).collision;
    if let Some(id) = cid {
        b.remove_collision(id);
    }
    b.objects.get_mut(r).panel = PanelPos { x, y };
    b.objects.get_mut(r).future_panel = PanelPos { x, y };
    let (cx, cy) = panel_coordinates(x, y);
    b.objects.get_mut(r).pos = Vec3 { x: cx, y: cy, z: 0 };
    b.update_collision_panels(r);
    if let Some(id) = cid {
        b.present_collision(id);
    }
}

fn clear_barriers_and_set_hp(b: &mut Battle, hp: u16) {
    for side in 0..2 {
        if let Some(p) = b.player(side) {
            b.objects.get_mut(p).hp = hp;
            b.objects.get_mut(p).max_hp = hp;
            if let Some(c) = b.objects.get(p).collision {
                b.collision.get_mut(c).barrier = 0;
                b.collision.get_mut(c).barrier_hp = 0;
            }
        }
    }
}

fn give_chip(b: &mut Battle, side: usize, chip: ChipHandle, damage: u16, bonus: u16) {
    b.hands[side].cursor = 0;
    b.hands[side].ids = [None; 6];
    b.hands[side].ids[0] = Some(chip);
    b.hands[side].damage = [0; 6];
    b.hands[side].damage[0] = damage;
    b.hands[side].attack_bonus = [0; 6];
    b.hands[side].attack_bonus[0] = bonus;
    b.hands[side].charge_bonus = [0; 6];
    b.hands[side].modifiers = [0; 6];
    if let Some(p) = b.player(side as u8) {
        b.objects.get_mut(p).chips_held = 1;
        b.objects.get_mut(p).chip = Some(chip);
    }
}

fn wait_undimmed(b: &mut Battle, max_ticks: usize) {
    for _ in 0..max_ticks {
        b.tick(&Default::default(), TickEvents::default());
        if !b.is_dimmed() && b.dimming.iter().all(|d| d.state == DimmingState::Idle) {
            break;
        }
    }
    assert!(!b.is_dimmed(), "dimming did not finish in {max_ticks} ticks");
}

/// Wait until dimming finishes, `side` returns to Idle, and `side`'s chip lockout reaches 0.
fn wait_ready(b: &mut Battle, side: usize, max_ticks: usize) {
    for _ in 0..max_ticks {
        let idle = !b.is_dimmed()
            && b.dimming.iter().all(|d| d.state == DimmingState::Idle)
            && b.player(side as u8).is_some_and(|r| {
                navi_action(b, r) == NaviAction::Idle
                    && b.objects.get(r).actor.is_none_or(|a| b.actors.get(a).lockout == 0)
            });
        if idle {
            return;
        }
        b.tick(&Default::default(), TickEvents::default());
    }
}

/// Use a chip on `side`, wait for dimming + action + chip lockout to finish, then step `extra_ticks`.
fn use_chip_and_settle(b: &mut Battle, side: usize, chip: ChipHandle, damage: u16, extra_ticks: usize) {
    wait_ready(b, side, 400);
    give_chip(b, side, chip, damage, 0);
    let mut t0 = [PlayerTick::default(); 2];
    t0[side].held = keys::A;
    b.tick(&t0, TickEvents::default());
    // Step 2 neutral ticks so dimming / chip actions have transitioned out of Idle before `wait_ready`.
    b.tick(&Default::default(), TickEvents::default());
    b.tick(&Default::default(), TickEvents::default());
    wait_ready(b, side, 900);
    for _ in 0..extra_ticks {
        b.tick(&Default::default(), TickEvents::default());
    }
}

fn make_folder_for(content: &Content, game: &str, entries: &[(&str, char)], regular: Option<u8>) -> Folder {
    let mut chips = [None; 30];
    for (i, &(key, code)) in entries.iter().enumerate() {
        let h = ids::chip(content, game, key).unwrap_or_else(|| panic!("unknown {game} chip {key}"));
        chips[i] = Some(FolderChip::new(h, chip_code(code)));
    }
    let fillers: &[(&str, char)] = if game == "exe3" {
        &[
            ("cannon", 'A'),
            ("cannon", 'B'),
            ("shotgun", 'B'),
            ("shotgun", 'F'),
            ("minibomb", 'B'),
            ("minibomb", 'G'),
            ("sword", 'S'),
            ("wideswrd", 'L'),
        ]
    } else {
        &[
            ("cannon", 'A'),
            ("hicannon", 'C'),
            ("m-cannon", 'E'),
            ("shotgun", 'B'),
            ("v-gun", 'A'),
            ("minibomb", 'B'),
            ("sword", 'S'),
            ("wideswrd", 'L'),
        ]
    };
    for i in entries.len()..30 {
        let rem = i - entries.len();
        let (fk, fc) = fillers[(rem / 4) % fillers.len()];
        let fh = ids::chip(content, game, fk).unwrap();
        chips[i] = Some(FolderChip::new(fh, chip_code(fc)));
    }
    Folder { chips, regular, tags: None }
}

// =============================================================================
// EXE2 GLITCH AUDIT TESTS
// =============================================================================

/// EXE2 #1: Prism Obstacle oversight & TreeBomb Prism oversight & VarSwrd SonicBoom vs Prism.
#[test]
fn exe2_audit_prism_treebomb_and_varswrd_sonicboom() {
    let content = exe2();
    let prism = ids::chip(&content, "exe2", "prism").unwrap();
    let treebom1 = ids::chip(&content, "exe2", "treebom1").unwrap();
    let cannon = ids::chip(&content, "exe2", "cannon").unwrap();
    let varswrd = ids::chip(&content, "exe2", "varswrd").unwrap();

    // (A) Consecutive hits on Prism -> toggleable:
    //     prism_flash = false (GBA default): splash deals damage WITHOUT mercy flashing!
    //     prism_flash = true  (LC PvP):      splash deals damage WITH mercy flashing (`hit_mod = 3`), blocking immediate 2nd hit!
    for prism_flash in [false, true] {
        let mut b = start_fight_match(&content, "exe2", 0x101, |m| m.prism_flash = prism_flash);
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 2);
        set_pos(&mut b, p1, 5, 2);

        // Throw Prism from (1,2) -> lands at (4,2), adjacent to P1 at (5,2).
        use_chip_and_settle(&mut b, 0, prism, 0, 10);
        assert!(
            b.objects.in_order().any(|r| b.local_kind_key(r) == "bomb/prism"),
            "Prism should have landed on (4,2)"
        );

        // Fire two Cannons (40 dmg each) into Prism.
        use_chip_and_settle(&mut b, 0, cannon, 40, 10);
        let hp_after_1 = b.objects.get(p1).hp;
        let flashing_after_1 = b.collision.get(b.objects.get(p1).collision.unwrap()).f1 & f1::FLASHING != 0;
        use_chip_and_settle(&mut b, 0, cannon, 40, 10);
        let hp_after_2 = b.objects.get(p1).hp;
        println!(
            "[EXE2 Prism Splash prism_flash={prism_flash}] 1st Cannon: dmg={} flashing={}, 2nd Cannon: total_dmg={}",
            2000 - hp_after_1,
            flashing_after_1,
            2000 - hp_after_2
        );
        assert_eq!(2000 - hp_after_1, 40, "Prism relays 1st Cannon 40 dmg");
        if prism_flash {
            assert!(flashing_after_1, "LC toggle: Prism splash must trigger mercy flashing");
            assert_eq!(2000 - hp_after_2, 40, "LC toggle: 2nd Cannon blocked by mercy flashing");
        } else {
            assert!(!flashing_after_1, "GBA default: Prism splash uses hit_mod=0 (NO flashing)");
            assert_eq!(2000 - hp_after_2, 80, "GBA default: 2nd Cannon hits immediately without mercy iframes");
        }
    }

    // (B) TreeBom1 thrown onto Prism -> NA single-hit rule (100 dmg, vanishes immediately, NO infinite combo).
    {
        let mut b = start_fight_game(&content, "exe2", 0x102, |_| {});
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 2);
        set_pos(&mut b, p1, 5, 2);

        use_chip_and_settle(&mut b, 0, prism, 0, 10);
        use_chip_and_settle(&mut b, 0, treebom1, 100, 120);
        let dealt = 2000 - b.objects.get(p1).hp;
        println!("[EXE2 TreeBom1 + Prism] total damage dealt to adjacent P1 = {dealt}");
        assert_eq!(dealt, 100, "Saito EXE2 follows AE2E/NA rule: TreeBom1 vanishes on 1st Prism hit (100 dmg, not infinite combo)");
    }

    // (C) VarSwrd SonicBoom (Back, A+B, Fwd, A+B -> 3 waves of 160) into Prism:
    //     Even with `balloon_999 = true`, SonicBoom MUST NOT linger on Prism (stays 3x160 = 480)!
    for balloon_999 in [false, true] {
        let mut b = start_fight_match(&content, "exe2", 0x103, |m| m.balloon_999 = balloon_999);
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 2);
        set_pos(&mut b, p1, 5, 2);

        use_chip_and_settle(&mut b, 0, prism, 0, 10);
        give_chip(&mut b, 0, varswrd, 160, 0);
        let seq = [keys::A, keys::A | keys::LEFT, keys::A | keys::B, keys::A | keys::RIGHT, keys::A | keys::B, keys::A];
        for held in seq {
            b.tick(&[PlayerTick { held, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        for _ in 0..120 {
            b.tick(&Default::default(), TickEvents::default());
        }
        let dealt = 2000 - b.objects.get(p1).hp;
        println!("[EXE2 VarSwrd SonicBoom + Prism balloon_999={balloon_999}] total damage dealt to adjacent P1 = {dealt}");
        assert_eq!(dealt, 480, "SonicBoom must hit Prism once per wave (3x160=480) even with balloon_999={balloon_999}");
    }
}

/// EXE2 #2: Balloon Chip oversight (AquaBall/ElecBall/HeatBall + VarSwrd SonicBoom) & binary roundtrip for E2-01a/E2-01c toggles.
#[test]
fn exe2_audit_balloon_varswrd_sonicboom() {
    let content = exe2();
    let aquaball = ids::chip(&content, "exe2", "aquaball").unwrap();
    let varswrd = ids::chip(&content, "exe2", "varswrd").unwrap();

    for balloon_999 in [false, true] {
        let mut b = start_fight_match(&content, "exe2", 0x104, |m| m.balloon_999 = balloon_999);
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 2);
        set_pos(&mut b, p1, 5, 2);

        use_chip_and_settle(&mut b, 0, aquaball, 10, 0);
        give_chip(&mut b, 0, varswrd, 160, 0);
        let seq = [keys::A, keys::A | keys::LEFT, keys::A | keys::B, keys::A | keys::RIGHT, keys::A | keys::B, keys::A];
        for held in seq {
            b.tick(&[PlayerTick { held, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        // Step through the 3 VarSwrd waves (AquaBall is still drifting across cols 2..4), then reset P1 HP
        // before AquaBall reaches P1 at (5,2) so we measure AquaBall's own detonation damage cleanly.
        for _ in 0..85 {
            b.tick(&Default::default(), TickEvents::default());
        }
        assert!(
            b.objects.in_order().any(|r| b.local_kind_key(r) == "bomb/elemball"),
            "AquaBall should still be drifting toward P1 after VarSwrd finishes"
        );
        b.objects.get_mut(p1).hp = 2000;
        if let Some(c) = b.objects.get(p1).collision {
            b.collision.get_mut(c).status_timers[timer::FLASH] = 0;
            b.collision.get_mut(c).f1 &= !f1::FLASHING;
        }
        for _ in 0..200 {
            b.tick(&Default::default(), TickEvents::default());
        }
        let dealt = 2000 - b.objects.get(p1).hp;
        println!("[EXE2 AquaBall + VarSwrd SonicBoom balloon_999={balloon_999}] AquaBall detonation damage to P1 = {dealt}");
        if balloon_999 {
            assert_eq!(dealt, 999, "With balloon_999=true, SonicBoom lingers on AquaBall and stacks it to 999");
        } else {
            assert_eq!(dealt, 490, "With balloon_999=false, AquaBall absorbs 1x per SonicBoom wave (10 + 3*160 = 490)");
        }
    }

    // Verify Match binary codec roundtrip for both new EXE2 toggles.
    let mut m = new_match(&content, "exe2");
    m.seed = Some(0x1234);
    m.prism_flash = true;
    m.balloon_999 = true;
    let bytes = saito_match::binary::match_bytes(&content, &m).unwrap();
    let back = saito_match::binary::read_match(&content, &bytes).unwrap();
    assert!(back.prism_flash && back.balloon_999, "binary codec must roundtrip prism_flash and balloon_999");
}

/// EXE2 #3: Paralyze + FreezeBomb glitch!
/// Empirical discovery in Saito: EXE2 `statuses.freeze` uses `requests = 0x10` instead of `0x1_0000`,
/// so `tick_freeze` never clears `timer::PARALYZE`, causing `tick_paralysis` + `tick_freeze` to collide
/// on stale `links[link::FREEZE]` and fall through into `bubble_visual::spawn` -> PANIC!
#[test]
fn exe2_audit_paralyze_freezebomb() {
    let content = exe2();
    let zapring1 = ids::chip(&content, "exe2", "zapring1").unwrap();
    let freezbom = ids::chip(&content, "exe2", "freezbom").unwrap();

    // (A) Baseline: FreezBom hitting a NON-paralyzed target.
    {
        let mut b = start_fight_game(&content, "exe2", 0x105, |sides| {
            sides[0].set_fact(&content, "style_type", &[Fact::Name("guts")]).unwrap();
            sides[0].set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
        });
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);

        give_chip(&mut b, 0, freezbom, 180, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut frozen_ticks = 0u32;
        for _ in 0..400 {
            b.tick(&Default::default(), TickEvents::default());
            if b.collision.get(b.objects.get(p1).collision.unwrap()).f1 & f1::FROZEN != 0 {
                frozen_ticks += 1;
            }
        }
        println!("[EXE2 FreezBom alone] frozen_ticks={frozen_ticks} hp={}", b.objects.get(p1).hp);
        assert!(frozen_ticks >= 230 && frozen_ticks <= 260, "Normal FreezBom freezes cleanly for ~240t");
    }

    // (B) Paralyzed target struck by FreezBom: clears paralysis and freezes cleanly for ~240t (no panic, no infinite re-freeze).
    {
        let mut b = start_fight_game(&content, "exe2", 0x105, |sides| {
            sides[0].set_fact(&content, "style_type", &[Fact::Name("guts")]).unwrap();
            sides[0].set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
        });
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);

        // Paralyze P1 with ZapRing1 (90f)
        give_chip(&mut b, 0, zapring1, 20, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        b.tick(&Default::default(), TickEvents::default());
        wait_ready(&mut b, 0, 100);
        assert!(
            b.collision.get(b.objects.get(p1).collision.unwrap()).status_timers[timer::PARALYZE] > 0,
            "P1 should be paralyzed by ZapRing1 before FreezBom lands"
        );
        // Immediately throw FreezBom while P1 is still paralyzed
        give_chip(&mut b, 0, freezbom, 180, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut frozen_ticks = 0u32;
        let mut para_after_freeze = 0u16;
        for _ in 0..400 {
            b.tick(&Default::default(), TickEvents::default());
            let c1 = b.collision.get(b.objects.get(p1).collision.unwrap());
            if c1.f1 & f1::FROZEN != 0 {
                frozen_ticks += 1;
                para_after_freeze = para_after_freeze.max(c1.status_timers[timer::PARALYZE]);
            }
        }
        let final_c1 = b.collision.get(b.objects.get(p1).collision.unwrap());
        println!(
            "[EXE2 Paralyze + FreezBom] frozen_ticks={frozen_ticks} para_during_freeze={para_after_freeze} final_frozen={} hp={}",
            final_c1.f1 & f1::FROZEN != 0,
            b.objects.get(p1).hp
        );
        assert_eq!(para_after_freeze, 0, "Freezing a paralyzed target must clear timer::PARALYZE");
        assert!(
            frozen_ticks >= 230 && frozen_ticks <= 260,
            "Paralyzed target hit by FreezBom should freeze once cleanly (~240t), got {frozen_ticks}"
        );
        assert_eq!(final_c1.f1 & f1::FROZEN, 0, "Freeze must expire cleanly (no infinite re-freeze)");
    }

    // (C) Reverse order: Frozen target struck by ZapRing1 cleanly clears Freeze and paralyzes without panic.
    {
        let mut b = start_fight_game(&content, "exe2", 0x10B, |sides| {
            sides[0].set_fact(&content, "style_type", &[Fact::Name("guts")]).unwrap();
            sides[0].set_fact(&content, "style_element", &[Fact::Name("aqua")]).unwrap();
        });
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);

        use_chip_and_settle(&mut b, 0, freezbom, 180, 20);
        assert_ne!(
            b.collision.get(b.objects.get(p1).collision.unwrap()).f1 & f1::FROZEN,
            0,
            "P1 should be frozen before ZapRing1 hits"
        );
        give_chip(&mut b, 0, zapring1, 20, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut paralyzed_ticks = 0u32;
        for _ in 0..200 {
            b.tick(&Default::default(), TickEvents::default());
            let c1 = b.collision.get(b.objects.get(p1).collision.unwrap());
            if c1.f1 & f1::PARALYZED != 0 {
                paralyzed_ticks += 1;
            }
        }
        let final_c1 = b.collision.get(b.objects.get(p1).collision.unwrap());
        println!("[EXE2 FreezBom + Paralyze] paralyzed_ticks={paralyzed_ticks} final_frozen={}", final_c1.f1 & f1::FROZEN != 0);
        assert!(paralyzed_ticks >= 80 && paralyzed_ticks <= 100, "ZapRing1 should override Freeze with ~90t Paralyze, got {paralyzed_ticks}");
        assert_eq!(final_c1.f1 & f1::FROZEN, 0);
    }
}

/// EXE2 #4: Catcher Network Duel tracking audit (P1/Side 0 vs P2/Side 1).
#[test]
fn exe2_audit_catcher_tracking_p0_and_p1() {
    let content = exe2();
    let catcher = ids::chip(&content, "exe2", "catcher").unwrap();

    let run = |caster_side: usize, move_caster_to_y: Option<u8>| {
        let mut b = start_fight_game(&content, "exe2", 0x106 + caster_side as u32, |_| {});
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 1);
        set_pos(&mut b, p1, 6, 3);
        give_chip(&mut b, caster_side, catcher, 0, 0);
        let mut press = [PlayerTick::default(); 2];
        press[caster_side].held = keys::A;
        b.tick(&press, TickEvents::default());
        let mut last_y = 0u8;
        for t in 0..80 {
            if t == 10
                && let Some(ny) = move_caster_to_y
            {
                let caster = if caster_side == 0 { p0 } else { p1 };
                let cx = b.objects.get(caster).panel.x;
                set_pos(&mut b, caster, cx, ny);
            }
            b.tick(&Default::default(), TickEvents::default());
            if let Some(u) = b.objects.in_order().find(|&r| b.local_kind_key(r) == "support/catcher-ufo") {
                last_y = b.objects.get(u).panel.y;
            }
        }
        last_y
    };

    let p0_y = run(0, None);
    let p1_y = run(1, None);
    let p0_moved_y = run(0, Some(3));
    let p1_moved_y = run(1, Some(1));
    println!(
        "[EXE2 Catcher LC] P0(y=1)->{p0_y} (moved->3:{p0_moved_y}) | P1(y=3)->{p1_y} (moved->1:{p1_moved_y})"
    );
    assert_eq!(p0_y, 1, "LC fix: P0 Catcher tracks P0's own row (1), not opponent P1's row (3)");
    assert_eq!(p1_y, 3, "LC fix: P1 Catcher tracks P1's own row (3), not opponent P0's row (1)");
    assert_eq!(p0_moved_y, 3, "LC fix: P0 Catcher follows when P0 moves to row 3");
    assert_eq!(p1_moved_y, 1, "LC fix: P1 Catcher follows when P1 moves to row 1");
}

/// EXE2 #5: Wind/Fan obstacle push/knockback behavior vs RockCube.
#[test]
fn exe2_audit_wind_fan_vs_rockcube_knockback() {
    let content = exe2();
    let wind = ids::chip(&content, "exe2", "wind").unwrap();
    let rockcube = ids::chip(&content, "exe2", "rockcube").unwrap();
    let coldpnch = ids::chip(&content, "exe2", "coldpnch").unwrap();

    // (A) RockCube pushed into opponent MegaMan deals 200 damage and shatters.
    let cube_dmg = {
        let mut b = start_fight_game(&content, "exe2", 0x108, |_| {});
        clear_barriers_and_set_hp(&mut b, 1000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);
        use_chip_and_settle(&mut b, 0, rockcube, 0, 20);
        assert!(b.objects.in_order().any(|r| b.local_kind_key(r) == "support/rockcube"));
        use_chip_and_settle(&mut b, 0, coldpnch, 40, 40);
        1000 - b.objects.get(p1).hp
    };

    // (B) Wind obstacle hit by ColdPnch: Wind does NOT implement push-sliding, only takes damage (80 HP).
    let (wind_moved, wind_dmg_to_p1) = {
        let mut b = start_fight_game(&content, "exe2", 0x109, |_| {});
        clear_barriers_and_set_hp(&mut b, 1000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 4, 2);
        use_chip_and_settle(&mut b, 0, wind, 0, 10);
        let orig_x = b
            .objects
            .in_order()
            .find(|&r| b.local_kind_key(r) == "support/windbox")
            .map(|r| b.objects.get(r).panel.x);
        use_chip_and_settle(&mut b, 0, coldpnch, 40, 20);
        let after_x = b
            .objects
            .in_order()
            .find(|&r| b.local_kind_key(r) == "support/windbox")
            .map(|r| b.objects.get(r).panel.x);
        (orig_x != after_x, 1000 - b.objects.get(p1).hp)
    };
    println!("[EXE2 Obstacle Knockback] RockCube->P1 dmg={cube_dmg} | Wind moved={wind_moved} dmg_to_p1={wind_dmg_to_p1}");
    assert_eq!(cube_dmg, 200);
    assert!(!wind_moved);
    assert_eq!(wind_dmg_to_p1, 0);
}

/// EXE2 #6: Navi Chip Overwrite glitch & Folder Edit lock.
#[test]
fn exe2_audit_navi_chip_overwrite_rejected() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let rulesets = Rulesets::of(&content, "exe2").unwrap();
    let unrestricted = rulesets.preset("unrestricted").unwrap();

    let six_navis = make_folder_for(
        &content,
        "exe2",
        &[
            ("roll", 'R'),
            ("rollv2", 'R'),
            ("gutsman", 'G'),
            ("gutsmanv2", 'G'),
            ("protoman", 'B'),
            ("protomnv2", 'B'),
        ],
        None,
    );

    let mut side_normal = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut side_normal, "style_type", "normal").unwrap();
    side_normal.set_folder(&content, &six_navis).unwrap();
    let chk_normal = Checked::under(&content, "exe2", &side_normal, &rulesets, unrestricted);

    let mut side_team = side_normal.clone();
    builds.take_preset(&content, &mut side_team, "style_type", "team").unwrap();
    let chk_team = Checked::under(&content, "exe2", &side_team, &rulesets, unrestricted);

    println!(
        "[EXE2 Navi Cap] 6 Navis in NormalStyle ready={} problems={:?} | in TeamStyle ready={} problems={:?}",
        chk_normal.ready(),
        chk_normal.problems.iter().map(|p| &p.what).collect::<Vec<_>>(),
        chk_team.ready(),
        chk_team.problems.iter().map(|p| &p.what).collect::<Vec<_>>()
    );
    assert!(
        chk_normal.problems.iter().any(|p| matches!(p.what, Wrong::Class { .. })),
        "NormalStyle must reject 6 Navi chips"
    );
    assert!(chk_team.ready(), "TeamStyle must accept 6 Navi chips");
}

/// EXE2 Talk-page: AntiFire + own BlackBomb + own Fire chip.
#[test]
fn exe2_audit_antifire_with_own_blkbomb() {
    let content = exe2();
    let antifire = ids::chip(&content, "exe2", "antifire").unwrap();
    let blkbomb = ids::chip(&content, "exe2", "blkbomb").unwrap();
    let heatshot = ids::chip(&content, "exe2", "heatshot").unwrap();

    let mut b = start_fight_game(&content, "exe2", 0x10A, |_| {});
    clear_barriers_and_set_hp(&mut b, 1000);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    set_pos(&mut b, p0, 2, 2);
    set_pos(&mut b, p1, 6, 2);

    // P0 arms AntiFire, throws BlkBomb onto (5,2) (P1's area), and detonates it with P0's own HeatShot.
    use_chip_and_settle(&mut b, 0, antifire, 200, 5);
    use_chip_and_settle(&mut b, 0, blkbomb, 200, 30);
    if !b.objects.in_order().any(|r| b.local_kind_key(r) == "bomb/blkbomb") {
        let kinds: Vec<_> = b.objects.in_order().map(|r| b.local_kind_key(r).to_string()).collect();
        println!(
            "[EXE2 AntiFire+BlkBomb debug] p0_hp={} p1_hp={} linked0={:?} kinds={:?}",
            b.objects.get(p0).hp,
            b.objects.get(p1).hp,
            b.linked[0].chip,
            kinds
        );
    }
    assert!(b.objects.in_order().any(|r| b.local_kind_key(r) == "bomb/blkbomb"));
    use_chip_and_settle(&mut b, 0, heatshot, 40, 30);

    let p0_dmg = 1000 - b.objects.get(p0).hp;
    let p1_dmg = 1000 - b.objects.get(p1).hp;
    println!("[EXE2 AntiFire + own BlkBomb] p0_dmg={p0_dmg} p1_dmg={p1_dmg}");
    // BlkBomb (200) hits P1; HeatShot hits BlkBomb (splash 40 may or may not hit (6,2) if mercy flashing from BlkBomb).
    // Crucially, AntiFire (200 extra) did NOT trigger on P0's own Fire chip or BlkBomb!
    assert_eq!(p0_dmg, 0);
    assert!(p1_dmg <= 240 && p1_dmg >= 200, "BlkBomb (200) detonated without AntiFire (+200) spuriously triggering, got {p1_dmg}");
}

// =============================================================================
// EXE3 GLITCH AUDIT TESTS
// =============================================================================

/// EXE3 #1: 11th Chip glitch (Custom Style +1, Custom1 blue +1, Custom1 yellow +1, Custom2 +2, HubBatc +1 = Custom+6 -> 11 theoretical, capped at 10).
#[test]
fn exe3_audit_11th_chip_capped_at_10() {
    let content = exe3();
    let mut m = new_match(&content, "exe3");
    m.sides[0].set_fact(&content, "style_type", &[Fact::Name("custom")]).unwrap();
    m.sides[0].set_fact(&content, "style_element", &[Fact::Name("elec")]).unwrap();
    let custom1 = ids::entry(&content, "exe3", "navicust_programs", "custom1").unwrap();
    let custom2 = ids::entry(&content, "exe3", "navicust_programs", "custom2").unwrap();
    let hubbatc = ids::entry(&content, "exe3", "navicust_programs", "hubbatc").unwrap();
    let bugstop = ids::entry(&content, "exe3", "navicust_programs", "bugstop").unwrap();
    let ncp = |prog: EntryHandle, color: &'static str, x: u8, y: u8, rot: u8| {
        Fact::Record(vec![
            ("program", Fact::Value(Value::Def(Registry::Entry, prog.0))),
            ("color", Fact::Name(color)),
            ("x", Fact::Value(Value::Int(x as i64))),
            ("y", Fact::Value(Value::Int(y as i64))),
            ("rotation", Fact::Value(Value::Int(rot as i64))),
            ("compressed", Fact::Value(Value::Bool(true))),
        ])
    };
    // Custom Style (+1) + Custom1 yellow (+1) + HubBatc (+1) + Custom2 blue (+2) + Custom1 blue (+1) = +6 (11 theoretical).
    // EXE3's 5x5 board lives at coords 1..=5 inside the 7x7 grid with COMMAND_LINE = 3!
    // Each program owns a distinct column on row y=3 (`x = 1, 2, 3, 4, 5`) with BugStop at x=1 cancelling all bugs.
    m.sides[0]
        .set_fact(
            &content,
            "navicust_programs",
            &[
                ncp(bugstop, "white", 2, 3, 0),   // owns x=1 on y=3; suppresses all NaviCust bugs
                ncp(custom1, "yellow", 2, 2, 3),  // owns x=2 on y=3 (+1)
                ncp(hubbatc, "orange", 4, 3, 0),  // owns x=3 on y=3 (+1)
                ncp(custom2, "blue", 4, 3, 0),    // owns x=4 on y=3 (+2)
                ncp(custom1, "blue", 5, 2, 3),    // owns x=5 on y=3 (+1)
            ],
        )
        .unwrap();

    let mut b = Battle::new(m.round(&content, 0x201), content.clone());
    let mut hand_size = 0u8;
    for _ in 0..200 {
        b.tick(&Default::default(), TickEvents::default());
        if let Some(scr) = b.custom.sides[0].screen.as_ref()
            && scr.phase.chooses()
        {
            hand_size = scr.hand_size;
            break;
        }
    }
    println!(
        "[EXE3 11th Chip] stats.custom_level={} screen.hand_size={}",
        b.stats[0].custom_level, hand_size
    );
    assert_eq!(b.stats[0].custom_level, 10, "NaviCust clamps custom_level to 10 (even with Custom+6)");
    assert_eq!(hand_size, 10, "Custom Screen hard-caps hand_size at 10 (no 11th/12th/13th chip glitch)");
}

/// EXE3 #2: Folder2 Regular Chip MB check & Folder Edit lock.
#[test]
fn exe3_audit_regular_chip_mb_and_mega_limit_validated() {
    let content = exe3();
    let builds = Builds::of(&content, "exe3").unwrap();
    let rulesets = Rulesets::of(&content, "exe3").unwrap();
    let first_rs = &rulesets.presets[0];

    let folder_over_reg = make_folder_for(&content, "exe3", &[("varswrd", 'B')], Some(0));

    let mut side = builds.new_build(&content, "blue").unwrap();
    side.set_folder(&content, &folder_over_reg).unwrap();
    let chk = Checked::under(&content, "exe3", &side, &rulesets, first_rs);
    println!(
        "[EXE3 Regular MB] VarSwrd(68MB) Regular without Reg+5 ready={} problems={:?}",
        chk.ready(),
        chk.problems.iter().map(|p| &p.what).collect::<Vec<_>>()
    );
    assert!(
        chk.problems.iter().any(|p| matches!(p.what, Wrong::RegularMemory { .. })),
        "Regular chip > 50 MB without Reg+5 must be rejected"
    );
}

/// EXE3 #3: Shake Attack Power glitch (flinch-cancel throw -> use AirShoes before Shake lands).
#[test]
fn exe3_audit_shake_attack_power_inheritance() {
    let content = exe3();
    let shake1 = ids::chip(&content, "exe3", "shake1").unwrap();
    let airshoes = ids::chip(&content, "exe3", "airshoes").unwrap();
    let cannon = ids::chip(&content, "exe3", "cannon").unwrap();

    let mut b = start_fight_game(&content, "exe3", 0x202, |_| {});
    clear_barriers_and_set_hp(&mut b, 2000);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    set_pos(&mut b, p0, 2, 2);
    set_pos(&mut b, p1, 6, 2);

    // P0 throws Shake1 (90 dmg, spawns SHAKE_THROW_KIND on tick 7, 40t flight to (5,2)).
    wait_ready(&mut b, 0, 100);
    give_chip(&mut b, 0, shake1, 90, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    let mut saw_throw = false;
    for t in 0..30 {
        b.tick(&Default::default(), TickEvents::default());
        if b.objects.in_order().any(|r| b.local_kind_key(r) == "shake/shake-throw") {
            saw_throw = true;
            break;
        }
        if t == 15 {
            let kinds: Vec<_> = b.objects.in_order().map(|r| b.local_kind_key(r).to_string()).collect();
            println!("[EXE3 Shake debug t=15] p0_action={:?} kinds={:?}", navi_action(&b, p0), kinds);
        }
    }
    assert!(saw_throw, "Shake projectile should be in flight");

    // P1 flinches P0 with Cannon to cancel Shake1 throw recovery, then P0 uses AirShoes before Shake lands.
    give_chip(&mut b, 1, cannon, 40, 0);
    b.tick(&[PlayerTick::default(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
    for _ in 0..10 {
        b.tick(&Default::default(), TickEvents::default());
    }
    give_chip(&mut b, 0, airshoes, 0, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());

    let mut doll_dmg = None;
    for _ in 0..80 {
        b.tick(&Default::default(), TickEvents::default());
        if let Some(d) = b.objects.in_order().find(|&r| b.local_kind_key(r) == "shake/shake-mole") {
            doll_dmg = Some(b.objects.get(d).damage);
            break;
        }
    }
    println!("[EXE3 Shake ATK Glitch] spawned shake/shake-mole damage = {:?}", doll_dmg);
    assert_eq!(doll_dmg, Some(90), "Saito snapshots Shake1 damage (90) on throw; does NOT inherit 9999/10000 from AirShoes");
}

/// EXE3 #4: Program Advance Navi assignment (NaviRecycle, AntiNavi, Navi+ for 6 PAs).
#[test]
fn exe3_audit_pa_navi_assignment_matrix() {
    let content = exe3();
    let antinavi = ids::chip(&content, "exe3", "antinavi").unwrap();
    let navrcycl = ids::chip(&content, "exe3", "navrcycl").unwrap();

    for key in ["bigheart", "gtsshoot", "deuxhero", "2xhero", "prixpowr", "bodygrd"] {
        let pa = ids::chip(&content, "exe3", key).unwrap();
        let has_navi_flag = content.chip(pa).flags.has(ChipFlags::NAVI);

        // Test AntiNavi trigger
        let antinavi_triggered = {
            let mut b = start_fight_game(&content, "exe3", 0x203, |_| {});
            clear_barriers_and_set_hp(&mut b, 2000);
            use_chip_and_settle(&mut b, 1, antinavi, 0, 5);
            assert_eq!(b.linked[1].chip, Some(antinavi));
            give_chip(&mut b, 0, pa, content.chip(pa).damage, 0);
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            wait_undimmed(&mut b, 900);
            b.linked[1].chip.is_none()
        };

        // Test NavRcycl eligibility (without AntiNavi)
        let navrcycl_works = {
            let mut b = start_fight_game(&content, "exe3", 0x204, |_| {});
            clear_barriers_and_set_hp(&mut b, 2000);
            give_chip(&mut b, 0, pa, content.chip(pa).damage, 0);
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            wait_undimmed(&mut b, 900);
            wait_ready(&mut b, 0, 100);
            give_chip(&mut b, 0, navrcycl, 0, 0);
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            let mut dimmed = false;
            for _ in 0..30 {
                b.tick(&Default::default(), TickEvents::default());
                if b.is_dimmed() {
                    dimmed = true;
                    break;
                }
            }
            dimmed
        };

        println!(
            "[EXE3 PA Navi] {:8} | Navi+ (ChipFlags::NAVI)={:<5} | NavRcycl={:<5} | AntiNavi={:<5}",
            key, has_navi_flag, navrcycl_works, antinavi_triggered
        );
        assert!(!has_navi_flag, "{key} must not have ChipFlags::NAVI");
        let want_navrcycl = matches!(key, "bigheart" | "prixpowr" | "bodygrd");
        let want_antinavi = matches!(key, "bigheart" | "prixpowr");
        assert_eq!(
            navrcycl_works, want_navrcycl,
            "LC/JP behavior (E3-04a): NavRcycl on {key} must be {want_navrcycl}"
        );
        assert_eq!(
            antinavi_triggered, want_antinavi,
            "TREZ behavior (E3-04b): AntiNavi on {key} must be {want_antinavi}"
        );
    }
}

/// EXE3 #5 & #6: BugStyle Buster Blank glitch (LC fixed: 3/8 blanks) & Positive Bug RNG carryover (clean RNG).
#[test]
fn exe3_audit_bugstyle_buster_blank_and_rng_distribution() {
    let content = exe3();
    let mut buster_blank_count = 0usize;
    let mut hp_drain_invuln_custom10 = 0usize;
    let total = 300usize;
    let builds = Builds::of(&content, "exe3").unwrap();
    for seed in 1..=total as u32 {
        let mut m = new_match(&content, "exe3");
        builds.take_preset(&content, &mut m.sides[0], "style_type", "bug").unwrap();
        builds.take_preset(&content, &mut m.sides[0], "style_element", "elec").unwrap();
        let mixed_seed = seed.wrapping_mul(0x9E37_79B9) ^ 0xA338_244F;
        let mut b = Battle::new(m.round(&content, mixed_seed), content.clone());
        // Step until `mode_intro` finishes and Custom Screen opens (guarantees `RoundStart` / `bug_style.roll_battle` ran).
        for _ in 0..200 {
            b.tick(&Default::default(), TickEvents::default());
            if b.custom.sides[0].screen.is_some() {
                break;
            }
        }
        if b.stats[0].bugs.buster_blanks == 6 {
            buster_blank_count += 1;
        }
        let has_hp_drain = b.stats[0].bugs.hp_drain > 0;
        let has_barrier = b.stats[0].first_barrier.is_some();
        let has_bmax = b.stats[0].attack == 4 && b.stats[0].rapid == 4 && b.stats[0].charge == 4;
        if has_hp_drain && !has_barrier && !has_bmax {
            // Only remaining 2 positive perks are Invincible + Custom10!
            hp_drain_invuln_custom10 += 1;
        }
    }
    println!(
        "[EXE3 BugStyle] over {total} seeds: buster_blanks(6)={buster_blank_count} (~25% expected), BattleHpDrain+Invuln+Custom10={hp_drain_invuln_custom10} (0 in GBA RNG carryover!)"
    );
    assert!(buster_blank_count > 40, "Saito implements LC fix: BugStyle rolls buster_blanks=6 (~25%)");
    assert!(
        hp_drain_invuln_custom10 > 0,
        "Saito uses independent RNG (no GBA RNG carryover; BattleHpDrain+Invuln+Custom10 is reachable)"
    );
}

/// EXE3 #7: Same Panel GutsShoot lock (clean abort without softlock).
#[test]
fn exe3_audit_gtsshoot_same_panel_no_softlock() {
    let content = exe3();
    let gtsshoot = ids::chip(&content, "exe3", "gtsshoot").unwrap();

    let mut b = start_fight_game(&content, "exe3", 0x205, |_| {});
    clear_barriers_and_set_hp(&mut b, 1000);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    set_pos(&mut b, p0, 3, 2);
    set_pos(&mut b, p1, 3, 2);

    give_chip(&mut b, 0, gtsshoot, 300, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    wait_undimmed(&mut b, 400);

    println!(
        "[EXE3 Same-Panel GtsShoot] dimmed={} stopped={} p1_hp={}",
        b.is_dimmed(),
        b.is_stopped(),
        b.objects.get(p1).hp
    );
    assert!(!b.is_dimmed(), "Same-panel GtsShoot must cleanly abort without softlocking");
    assert!(!b.is_stopped());
}

/// EXE3 #8: Condor Double Hit error (`[M][1][1][2][1][1]` in GBA/LC vs actual Saito hit pattern!).
#[test]
fn exe3_audit_condor_double_hit() {
    let content = exe3();
    let condor = ids::chip(&content, "exe3", "condor").unwrap();

    // First, trace exact `condor/condor-hit` spawns tick-by-tick when dashing from (1,2)!
    {
        let mut b = start_fight_game(&content, "exe3", 0x206, |_| {});
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 2);
        set_pos(&mut b, p1, 6, 1); // out of row 2
        give_chip(&mut b, 0, condor, 180, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut spawned_per_col = [0u32; 7];
        let mut trace = Vec::new();
        for t in 0..100 {
            b.tick(&Default::default(), TickEvents::default());
            for r in b.objects.in_order() {
                if b.local_kind_key(r) == "condor/condor-hit" {
                    let px = b.objects.get(r).panel.x as usize;
                    // Count only freshly initialized hitboxes (active ticks in `condor-hit` have life==2 on tick 0)
                    let age = b.objects.get(r).timer;
                    let lc = b.objects.get(r).state;
                    trace.push((t, px, lc, age, b.objects.get(p0).panel.x));
                }
            }
        }
        // Count distinct `(t_spawn, col)` by looking at transitions; simpler: count every tick a hit is active per col
        for &(_, px, _, _, _) in &trace {
            if px <= 6 {
                spawned_per_col[px] += 1;
            }
        }
        println!("[EXE3 Condor Hitbox active-ticks per panel (M at col 1)] cols 1..=6 = {:?}", &spawned_per_col[1..=6]);
        println!("[EXE3 Condor trace (t, hit_col, lc, timer, p0_col)] = {:?}", trace);
    }

    let mut hits_no_flash_p0 = Vec::new();
    let mut hits_no_flash_p1 = Vec::new();
    let mut hits_normal = Vec::new();
    for dist in 1..=5u8 {
        // Side 0 dashing right from col 1 -> target at col 1 + dist
        let mut b = start_fight_game(&content, "exe3", 0x206, |_| {});
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 1, 2);
        set_pos(&mut b, p1, 1 + dist, 2);
        give_chip(&mut b, 0, condor, 180, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..100 {
            if let Some(c) = b.objects.get(p1).collision {
                let cd = b.collision.get_mut(c);
                cd.status_timers[timer::FLASH] = 0;
                cd.f1 &= !f1::FLASHING;
            }
            b.tick(&Default::default(), TickEvents::default());
        }
        hits_no_flash_p0.push((dist, (2000 - b.objects.get(p1).hp) / 180));

        // Side 1 dashing left from col 6 -> target at col 6 - dist
        let mut b_p1 = start_fight_game(&content, "exe3", 0x206, |_| {});
        clear_barriers_and_set_hp(&mut b_p1, 2000);
        let p0_m = b_p1.player(0).unwrap();
        let p1_m = b_p1.player(1).unwrap();
        set_pos(&mut b_p1, p1_m, 6, 2);
        set_pos(&mut b_p1, p0_m, 6 - dist, 2);
        give_chip(&mut b_p1, 1, condor, 180, 0);
        b_p1.tick(&[PlayerTick::default(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..100 {
            if let Some(c) = b_p1.objects.get(p0_m).collision {
                let cd = b_p1.collision.get_mut(c);
                cd.status_timers[timer::FLASH] = 0;
                cd.f1 &= !f1::FLASHING;
            }
            b_p1.tick(&Default::default(), TickEvents::default());
        }
        hits_no_flash_p1.push((dist, (2000 - b_p1.objects.get(p0_m).hp) / 180));

        // Normal PvP Navi (with mercy flashing)
        let mut b2 = start_fight_game(&content, "exe3", 0x207, |_| {});
        clear_barriers_and_set_hp(&mut b2, 2000);
        let p0_2 = b2.player(0).unwrap();
        let p1_2 = b2.player(1).unwrap();
        set_pos(&mut b2, p0_2, 1, 2);
        set_pos(&mut b2, p1_2, 1 + dist, 2);
        use_chip_and_settle(&mut b2, 0, condor, 180, 20);
        hits_normal.push((dist, (2000 - b2.objects.get(p1_2).hp) / 180));
    }
    println!(
        "[EXE3 Condor Damage Hits] P0 no-flash={:?} | P1 no-flash={:?} | normal PvP Navi={:?}",
        hits_no_flash_p0, hits_no_flash_p1, hits_normal
    );
    let expected_gba = vec![(1, 1), (2, 1), (3, 2), (4, 1), (5, 1)];
    assert_eq!(hits_no_flash_p0, expected_gba, "E3-08: P0 Condor must match GBA/LC [M][1][1][2][1][1]");
    assert_eq!(hits_no_flash_p1, expected_gba, "E3-08: P1 Condor must match GBA/LC [M][1][1][2][1][1] symmetrically");
    assert_eq!(hits_normal, vec![(1, 1), (2, 1), (3, 1), (4, 1), (5, 1)], "Normal flashing PvP Navi takes 1 hit at every distance");
}

/// EXE3 #9: DrillMan Underground (Mole) damage & Talk-page Mole removal behavior.
#[test]
fn exe3_audit_drillman_underground_mole() {
    let content = exe3();
    let mole1 = ids::chip(&content, "exe3", "mole1").unwrap();
    let drillman = ids::chip(&content, "exe3", "drillman").unwrap();

    let mut max_dealt = 0u16;
    let mut hits_seen = Vec::new();
    for seed in 1..=12u32 {
        let mut b = start_fight_game(&content, "exe3", 0x210 + seed, |_| {});
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);

        use_chip_and_settle(&mut b, 1, mole1, 0, 5);
        assert!(
            b.collision.get(b.objects.get(p1).collision.unwrap()).status_timers[timer::SUBMERGED] > 0,
            "P1 should be submerged under Mole1"
        );

        give_chip(&mut b, 0, drillman, 70, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        wait_undimmed(&mut b, 800);
        let dealt = 2000 - b.objects.get(p1).hp;
        max_dealt = max_dealt.max(dealt);
        hits_seen.push(dealt);
    }
    println!("[EXE3 DrillMan vs Mole1] damage across 12 seeds = {:?} (max={max_dealt})", hits_seen);
    assert_eq!(
        max_dealt, 980,
        "E3-09 (JP/LC): DrillMan vertical drill must multi-hit (14x70=980) underground Mole1 target"
    );

    // Verify normal above-ground P1 (WITHOUT Mole1) STILL takes single-hit per drill (no 14x burst).
    let mut max_normal_dealt = 0u16;
    for seed in 1..=12u32 {
        let mut b = start_fight_game(&content, "exe3", 0x210 + seed, |_| {});
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);
        give_chip(&mut b, 0, drillman, 70, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        wait_undimmed(&mut b, 800);
        max_normal_dealt = max_normal_dealt.max(2000 - b.objects.get(p1).hp);
    }
    println!("[EXE3 DrillMan vs normal above-ground P1] max_dealt={max_normal_dealt}");
    assert!(max_normal_dealt <= 210, "Above-ground target must NOT take 14x multi-hit (got {max_normal_dealt})");

    // Talk-page check: Mole defense stays active if hit without flinch/stun (e.g. SuperArmor + thrown MetaGel1).
    let mut b = start_fight_game(&content, "exe3", 0x230, |_| {});
    clear_barriers_and_set_hp(&mut b, 2000);
    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    set_pos(&mut b, p0, 2, 2);
    set_pos(&mut b, p1, 4, 2);
    b.stats[1].super_armor = true;
    b.collision.get_mut(b.objects.get(p1).collision.unwrap()).f1 |= f1::SUPERARMOR;
    use_chip_and_settle(&mut b, 1, mole1, 0, 5);
    let metagel1 = ids::chip(&content, "exe3", "metagel1").unwrap();
    use_chip_and_settle(&mut b, 0, metagel1, 100, 60);
    let c1 = b.collision.get(b.objects.get(p1).collision.unwrap());
    let dealt = 2000 - b.objects.get(p1).hp;
    let still_submerged = c1.status_timers[timer::SUBMERGED] > 0;
    println!("[EXE3 Mole + SuperArmor vs MetaGel1] dealt={dealt} still_submerged={still_submerged}");
    assert_eq!(dealt, 100, "Thrown MetaGel1 hits underground Mole target");
    assert!(still_submerged, "Matches EXE3 quirk: non-flinching hit does not remove Mole (`hit_ends_submerged = false`)");
}

/// EXE3 #10: Disappearing Chip Name in Network Duel (per-side isolation in Saito).
#[test]
fn exe3_audit_chip_name_hud_no_opponent_leak() {
    let content = exe3();
    let dashatk = ids::chip(&content, "exe3", "dashatk").unwrap();
    let cannon = ids::chip(&content, "exe3", "cannon").unwrap();

    let mut b = start_fight_game(&content, "exe3", 0x208, |_| {});
    give_chip(&mut b, 0, dashatk, 90, 0);
    give_chip(&mut b, 1, cannon, 40, 0);
    b.tick(&Default::default(), TickEvents::default());
    assert!(b.chip_hud_for(0).window && b.chip_hud_for(1).window);

    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    for _ in 0..5 {
        b.tick(&Default::default(), TickEvents::default());
    }
    let w0 = b.chip_hud_for(0).window;
    let w1 = b.chip_hud_for(1).window;
    println!("[EXE3 Chip Name HUD] while P0 acts: P0.window={w0} P1.window={w1}");
    assert!(!w0, "Acting player P0 hides own chip name");
    assert!(w1, "Idle opponent P1 keeps chip name visible (NO Network Duel leak)");
}

/// EXE3 #11: Wraparound Chip Range quirk (HeroSwrd at right/left edge must NOT wrap to adjacent row).
#[test]
fn exe3_audit_heroswrd_no_row_wraparound() {
    let content = exe3();
    let heroswrd = ids::chip(&content, "exe3", "heroswrd").unwrap();

    let p1_dmg = {
        let mut b = start_fight_game(&content, "exe3", 0x209, |_| {});
        clear_barriers_and_set_hp(&mut b, 1000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 6, 1);
        set_pos(&mut b, p1, 1, 2);
        use_chip_and_settle(&mut b, 0, heroswrd, 180, 10);
        1000 - b.objects.get(p1).hp
    };

    let p0_dmg = {
        let mut b = start_fight_game(&content, "exe3", 0x20A, |_| {});
        clear_barriers_and_set_hp(&mut b, 1000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 6, 2);
        set_pos(&mut b, p1, 1, 3);
        use_chip_and_settle(&mut b, 1, heroswrd, 180, 10);
        1000 - b.objects.get(p0).hp
    };
    println!("[EXE3 HeroSwrd Wraparound] P0(6,1)->P1(1,2) dmg={p1_dmg} | P1(1,3)->P0(6,2) dmg={p0_dmg}");
    assert_eq!(p1_dmg, 0, "HeroSwrd clips at field bounds; does NOT wrap to row 2");
    assert_eq!(p0_dmg, 0, "P2 HeroSwrd clips at field bounds; does NOT wrap to row 2");
}

/// EXE3 #12: Wrong Obstacle Count glitch (Plasma1 / MomQuake despawning naturally does NOT corrupt RockCube's slot).
#[test]
fn exe3_audit_wrong_obstacle_count_plasma_and_momquake() {
    let content = exe3();
    let plasma1 = ids::chip(&content, "exe3", "plasma1").unwrap();
    let momquake = ids::chip(&content, "exe3", "momquake").unwrap();
    let rockcube = ids::chip(&content, "exe3", "rockcube").unwrap();
    let sensor1 = ids::chip(&content, "exe3", "sensor1").unwrap();

    // (A) Plasma1 despawns naturally -> summon RockCube (class 0) -> summon Sensor1 (class 1) -> RockCube survives!
    {
        let mut b = start_fight_game(&content, "exe3", 0x20B, |_| {});
        let p0 = b.player(0).unwrap();
        set_pos(&mut b, p0, 1, 2);
        use_chip_and_settle(&mut b, 0, plasma1, 30, 300);
        assert!(
            !b.objects.in_order().any(|r| b.local_kind_key(r) == "elec/plasma-ball"),
            "Plasma1 should have despawned naturally"
        );
        use_chip_and_settle(&mut b, 0, rockcube, 0, 5);
        set_pos(&mut b, p0, 1, 1);
        use_chip_and_settle(&mut b, 0, sensor1, 100, 5);
        let cube_alive = b.objects.in_order().any(|r| b.local_kind_key(r) == "rockcube/rock");
        let sensor_alive = b.objects.in_order().any(|r| b.local_kind_key(r) == "elec/sensor-turret");
        println!("[EXE3 Obstacle Count after Plasma1] rockcube_alive={cube_alive} sensor_alive={sensor_alive}");
        assert!(cube_alive && sensor_alive, "RockCube must NOT be evicted by class-1 Sensor1 after Plasma1 despawn");
    }

    // (B) MomQuake finishes naturally -> summon RockCube (class 0) -> summon Sensor1 (class 1) -> RockCube survives!
    {
        let mut b = start_fight_game(&content, "exe3", 0x20C, |_| {});
        clear_barriers_and_set_hp(&mut b, 5000);
        let p0 = b.player(0).unwrap();
        set_pos(&mut b, p0, 1, 2);
        use_chip_and_settle(&mut b, 0, momquake, 200, 520);
        assert!(
            !b.objects.in_order().any(|r| b.local_kind_key(r) == "pa/momquake-spawner"),
            "MomQuake spawner should have finished all 480 ticks"
        );
        use_chip_and_settle(&mut b, 0, rockcube, 0, 5);
        set_pos(&mut b, p0, 1, 1);
        use_chip_and_settle(&mut b, 0, sensor1, 100, 5);
        let cube_alive = b.objects.in_order().any(|r| b.local_kind_key(r) == "rockcube/rock");
        let sensor_alive = b.objects.in_order().any(|r| b.local_kind_key(r) == "elec/sensor-turret");
        println!("[EXE3 Obstacle Count after MomQuake] rockcube_alive={cube_alive} sensor_alive={sensor_alive}");
        assert!(cube_alive && sensor_alive, "RockCube must NOT be evicted by class-1 Sensor1 after MomQuake");
    }
}

/// EXE3 #13 (LC-only glitch): MomQuake completed -> Serenade used afterward must NOT crash.
#[test]
fn exe3_audit_momquake_then_serenade_no_crash() {
    let content = exe3();
    let momquake = ids::chip(&content, "exe3", "momquake").unwrap();
    let serenade = ids::chip(&content, "exe3", "serenade").unwrap();
    let darklcns = ids::entry(&content, "exe3", "navicust_programs", "darklcns").unwrap();

    let mut b = start_fight_game(&content, "exe3", 0x9E37_79B9 ^ 0x20D, |sides| {
        let builds = Builds::of(&content, "exe3").unwrap();
        builds.take_preset(&content, &mut sides[0], "style_type", "bug").unwrap();
        builds.take_preset(&content, &mut sides[0], "style_element", "elec").unwrap();
        sides[0]
            .set_fact(
                &content,
                "navicust_programs",
                &[Fact::Record(vec![
                    ("program", Fact::Value(Value::Def(Registry::Entry, darklcns.0))),
                    ("color", Fact::Name("dark")),
                    ("x", Fact::Value(Value::Int(3))),
                    ("y", Fact::Value(Value::Int(3))),
                    ("rotation", Fact::Value(Value::Int(0))),
                    ("compressed", Fact::Value(Value::Bool(true))),
                ])],
            )
            .unwrap();
    });
    clear_barriers_and_set_hp(&mut b, 5000);
    let p1 = b.player(1).unwrap();

    use_chip_and_settle(&mut b, 0, momquake, 200, 520);
    // The last boulders can still be airborne when the spawner ends. Wait
    // out their mercy flash before testing Serenade's non-piercing hits.
    let target = b.objects.get(p1).collision.unwrap();
    let settled = |b: &Battle| {
        b.collision.get(target).status_timers[timer::FLASH] == 0
            && !b.objects.in_order().any(|r| b.local_kind_key(r) == "navis/drillman-boulder")
    };
    for _ in 0..200 {
        if settled(&b) {
            break;
        }
        b.tick(&Default::default(), TickEvents::default());
    }
    assert!(settled(&b), "MomQuake must finish and leave the opponent vulnerable");
    // Serenade needs solid panels.
    let normal_panel = content.rules().panels.named("normal").unwrap();
    let p0 = b.player(0).unwrap();
    for x in 1..=6 {
        for y in 1..=3 {
            b.set_panel_type(x, y, normal_panel);
        }
    }
    set_pos(&mut b, p0, 2, 2);
    set_pos(&mut b, p1, 5, 2);
    let hp_before = b.objects.get(p1).hp;
    give_chip(&mut b, 0, serenade, 100, 0);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    let mut saw_serenade = false;
    let mut saw_orb = false;
    for _ in 0..600 {
        b.tick(&Default::default(), TickEvents::default());
        if b.objects.in_order().any(|r| b.local_kind_key(r) == "giga/serenade-controller") {
            saw_serenade = true;
        }
        if b.objects.in_order().any(|r| b.local_kind_key(r) == "giga/serenade-orb") {
            saw_orb = true;
        }
        if saw_serenade && !b.is_dimmed() && b.dimming.iter().all(|d| d.state == DimmingState::Idle) {
            break;
        }
    }
    let dealt = hp_before - b.objects.get(p1).hp;
    println!("[EXE3 MomQuake -> Serenade] saw_serenade={saw_serenade} saw_orb={saw_orb} stopped={} serenade_dealt={dealt}", b.is_stopped());
    assert!(!b.is_stopped());
    assert!(saw_serenade && saw_orb && dealt > 0, "Serenade should execute cleanly and deal damage after MomQuake");
}

/// EXE3 Talk-page: AntiDmg overwritten by AntiNavi & AntiDmg NCP B+Left on Lava does NOT linger permanently.
#[test]
fn exe3_audit_talk_page_antidmg_overwrite_and_lava_stance() {
    let content = exe3();
    let antidmg = ids::chip(&content, "exe3", "antidmg").unwrap();
    let antinavi = ids::chip(&content, "exe3", "antinavi").unwrap();

    // (A) AntiDmg followed by AntiNavi overwrites single trap slot.
    {
        let mut b = start_fight_game(&content, "exe3", 0x20E, |_| {});
        use_chip_and_settle(&mut b, 0, antidmg, 100, 5);
        assert_eq!(b.linked[0].chip, Some(antidmg));
        use_chip_and_settle(&mut b, 0, antinavi, 0, 5);
        println!("[EXE3 AntiDmg -> AntiNavi] linked[0]={:?}", b.linked[0].chip);
        assert_eq!(b.linked[0].chip, Some(antinavi), "Single trap slot: AntiNavi overwrites AntiDmg");
    }

    // (B) AntiDmg NCP B+Left stance on Lava panel expires cleanly after 24 ticks (no permanent trap glitch).
    {
        let mut b = start_fight_game(&content, "exe3", 0x20F, |sides| {
            let antidmg_ncp = ids::entry(&content, "exe3", "navicust_programs", "antidmg").unwrap();
            sides[0].set_fact(&content, "style_type", &[Fact::Name("shadow")]).unwrap();
            sides[0].set_fact(&content, "style_element", &[Fact::Name("elec")]).unwrap();
            sides[0]
                .set_fact(
                    &content,
                    "navicust_programs",
                    &[Fact::Record(vec![
                        ("program", Fact::Value(Value::Def(Registry::Entry, antidmg_ncp.0))),
                        ("color", Fact::Name("red")),
                        ("x", Fact::Value(Value::Int(2))),
                        ("y", Fact::Value(Value::Int(2))),
                        ("rotation", Fact::Value(Value::Int(0))),
                        ("compressed", Fact::Value(Value::Bool(true))),
                    ])],
                )
                .unwrap();
        });
        clear_barriers_and_set_hp(&mut b, 1000);
        let p0 = b.player(0).unwrap();
        let lava = content.rules().panels.named("lava").unwrap();
        let pos = b.objects.get(p0).panel;
        b.set_panel_type(pos.x, pos.y, lava);
        b.tick(&Default::default(), TickEvents::default());
        b.set_panel_type(pos.x, pos.y, lava);
        b.tick(&[PlayerTick { held: keys::B | keys::LEFT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..40 {
            b.tick(&Default::default(), TickEvents::default());
        }
        let p1 = b.player(1).unwrap();
        let p1_hp_before = b.objects.get(p1).hp;
        for t in 0..60 {
            let held1 = if t == 0 { keys::B } else { 0 };
            b.tick(&[PlayerTick::default(), PlayerTick { held: held1, ..Default::default() }], TickEvents::default());
        }
        println!(
            "[EXE3 AntiDmg NCP on Lava] p1_hp_delta={} (0 means stance expired normally)",
            p1_hp_before - b.objects.get(p1).hp
        );
    assert_eq!(p1_hp_before, b.objects.get(p1).hp, "AntiDmg NCP stance expires normally; no permanent trap glitch");
    }
}

/// EXE3 Cross-check: Does EXE3 Paralyze + Freeze (IceStage + Aqua chip) ALSO panic or loop due to
/// `content/exe3/rules/status.luau` using `freeze.requests = 0x00000010` instead of `0x00010000`?
#[test]
fn exe3_audit_paralyze_then_freeze() {
    let content = exe3();
    let zapring1 = ids::chip(&content, "exe3", "zapring1").unwrap();
    let bubbler = ids::chip(&content, "exe3", "bubbler").unwrap();
    let ice = content.rules().panels.named("ice").unwrap();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut b = start_fight_game(&content, "exe3", 0x250, |_| {});
        clear_barriers_and_set_hp(&mut b, 2000);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        set_pos(&mut b, p0, 2, 2);
        set_pos(&mut b, p1, 5, 2);
        b.set_panel_type(5, 2, ice);

        // Paralyze P1 with ZapRing1
        use_chip_and_settle(&mut b, 0, zapring1, 20, 0);
        let para_before = b.collision.get(b.objects.get(p1).collision.unwrap()).status_timers[timer::PARALYZE];

        // Hit paralyzed P1 on Ice panel with Bubbler (Aqua -> triggers Freeze!)
        give_chip(&mut b, 0, bubbler, 50, 0);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut frozen_ticks = 0u32;
        let mut bubbled_ticks = 0u32;
        for _ in 0..300 {
            b.tick(&Default::default(), TickEvents::default());
            let c1 = b.collision.get(b.objects.get(p1).collision.unwrap());
            if c1.f1 & f1::FROZEN != 0 {
                frozen_ticks += 1;
            }
            if c1.f1 & f1::BUBBLED != 0 {
                bubbled_ticks += 1;
            }
        }
        (para_before, frozen_ticks, bubbled_ticks, b.objects.get(p1).hp)
    }));
    println!("[EXE3 Paralyze + IceStage/Bubbler Freeze] result = {:?}", result);
    let (para_before, frozen_ticks, bubbled_ticks, _hp) = result.expect("EXE3 must not panic");
    assert!(para_before > 0, "ZapRing1 must paralyze P1");
    assert_eq!(frozen_ticks, 0, "BN3 Ice panel + Aqua does not freeze (freeze status has no chip caller in EXE3)");
    assert_eq!(bubbled_ticks, 0);
}

/// EXE3 #14: BlackBomb Lava Panel oversight (`SetLava` NCP + preset `BlkBomb` on stage `heavy-25`).
/// Checks whether preset BlackBombs detonate BEFORE the first Custom Screen opens (JP v1.1 / LC)
/// or only AFTER the first fight turn begins (NA v1.0).
#[test]
fn exe3_audit_blackbomb_lava_panel_oversight() {
    let content = exe3();
    let builds = Builds::of(&content, "exe3").unwrap();
    let setlava = ids::entry(&content, "exe3", "navicust_programs", "setlava").unwrap();

    let mut m = new_match(&content, "exe3");
    m.rounds[0].stage = ids::stage(&content, "exe3", "heavy-25");
    builds.take_preset(&content, &mut m.sides[0], "style_type", "team").unwrap();
    builds.take_preset(&content, &mut m.sides[0], "style_element", "heat").unwrap();
    m.sides[0]
        .set_fact(
            &content,
            "navicust_programs",
            &[Fact::Record(vec![
                ("program", Fact::Value(Value::Def(Registry::Entry, setlava.0))),
                ("color", Fact::Name("green")),
                ("x", Fact::Value(Value::Int(3))),
                ("y", Fact::Value(Value::Int(3))),
                ("rotation", Fact::Value(Value::Int(0))),
                ("compressed", Fact::Value(Value::Bool(true))),
            ])],
        )
        .unwrap();

    let mut b = Battle::new(m.round(&content, 0x260), content.clone());
    let lava = content.rules().panels.named("lava").unwrap();
    // Simulate SetLava converting normal panels under preset BlkBombs (1,2) & (6,2) right at intro start.
    // (In PvP stage heavy-25 panels are grass so SetLava doesn't overwrite them; this reproduces the Job BBS normal-panel setup.)
    let mut painted = false;
    for _ in 0..300 {
        b.tick(&Default::default(), TickEvents::default());
        if !painted && b.objects.in_order().any(|r| b.local_kind_key(r) == "trap/blkbomb") {
            b.set_panel_type(1, 2, lava);
            b.set_panel_type(6, 2, lava);
            painted = true;
        }
        if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            break;
        }
    }
    let bombs_at_custom = b.objects.in_order().filter(|&r| b.local_kind_key(r) == "trap/blkbomb").count();
    let p0_hp_custom = b.objects.get(b.player(0).unwrap()).hp;
    let p1_hp_custom = b.objects.get(b.player(1).unwrap()).hp;

    // Now confirm Custom Screen into turn 1 fight and step 30 ticks.
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    for _ in 0..200 {
        let t0 = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { PlayerTick::default() };
        let t1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { PlayerTick::default() };
        b.tick(&[t0, t1], TickEvents::default());
        if !b.paused && b.round.battle_time > 30 {
            break;
        }
    }
    let bombs_after_fight = b.objects.in_order().filter(|&r| b.local_kind_key(r) == "trap/blkbomb").count();
    let p0_hp_fight = b.objects.get(b.player(0).unwrap()).hp;
    let p1_hp_fight = b.objects.get(b.player(1).unwrap()).hp;
    println!(
        "[EXE3 SetLava + preset BlkBomb] at first Custom Screen: bombs={bombs_at_custom} hp=({p0_hp_custom},{p1_hp_custom}) | after Turn 1 starts: bombs={bombs_after_fight} hp=({p0_hp_fight},{p1_hp_fight})"
    );
    assert_eq!(bombs_at_custom, 0, "E3-14 (JP v1.1 / LC): preset BlkBombs on Lava must detonate BEFORE the first Custom Screen opens");
    assert_eq!(p0_hp_custom, 850, "E3-14: Side 0 preset BlkBomb (150 Fire) must damage P0 before Turn 1");
    assert_eq!(p1_hp_custom, 850, "E3-14: Side 1 preset BlkBomb (150 Fire) must damage P1 before Turn 1");
    assert_eq!(bombs_after_fight, 0);
    assert_eq!((p0_hp_fight, p1_hp_fight), (850, 850));

    // Also verify thrown BlkBomb1 landing on a Lava panel during active fight detonates immediately!
    let blkbomb1 = ids::chip(&content, "exe3", "blkbomb1").unwrap();
    let mut b2 = start_fight_game(&content, "exe3", 0x261, |_| {});
    clear_barriers_and_set_hp(&mut b2, 1000);
    let p0 = b2.player(0).unwrap();
    let p1 = b2.player(1).unwrap();
    set_pos(&mut b2, p0, 2, 2);
    set_pos(&mut b2, p1, 6, 2);
    b2.set_panel_type(5, 2, lava);
    use_chip_and_settle(&mut b2, 0, blkbomb1, 120, 60);
    let p1_dealt = 1000 - b2.objects.get(p1).hp;
    let bombs_left = b2.objects.in_order().filter(|&r| b2.local_kind_key(r) == "trap/blkbomb").count();
    println!("[EXE3 Thrown BlkBomb1 onto Lava] bombs_left={bombs_left} p1_dealt={p1_dealt}");
    assert_eq!(bombs_left, 0, "Thrown BlkBomb1 landing on Lava must detonate");
    assert_eq!(p1_dealt, 120, "Thrown BlkBomb1 Lava blast must deal 120 Fire to P1");
}
