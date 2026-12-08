//! Exhaustive all-chips no-crash audit across EXE2, EXE3, EXE4, EXE5, and EXE6.
//!
//! Clones ready-to-fight battle states across three scenarios (`std_range`,
//! `close_range`, `side1_edge_obstacle`) and fires every in-game chip under
//! `catch_unwind`, followed by defender movement and a follow-up buster shot.

use saito_battle::battle::{Battle, TickEvents};
use saito_battle::content::{ChipCode, ChipUsage, Content};
use saito_battle::custom::FolderChip;
use saito_battle::hand::{ChipHand, chip_damage};
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_content_api::{ChipHandle, FormHandle};
use saito_match::build::Builds;
use saito_match::{Match, ids};
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Arc;

fn load_content(game: &str) -> Arc<Content> {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
    let mut report = saito_content::report::Report::default();
    let read = saito_content::index::read(dir, &[game.to_string()], &mut report)
        .unwrap_or_else(|| panic!("content/{game}: {report}"));
    let mut c = Content::default();
    c.scripts = read.scripts();
    c.presentation = saito_content::presentation::read(&read.dir.join(game), game)
        .unwrap_or_else(|e| panic!("presentation/{game}: {e}"));
    c.strings = read.strings;
    c.background_pool = saito_content::locale::background_pool(&read.dir);
    c.define().unwrap_or_else(|e| panic!("define/{game}: {}", e.message));
    Arc::new(c)
}

fn ready_battle(content: &Arc<Content>, game: &str, group: &str, stage_key: &str) -> Battle {
    let builds = Builds::of(content, game).unwrap_or_else(|e| panic!("Builds::of({game}): {e}"));
    let side = builds.new_build(content, group).unwrap_or_else(|e| panic!("new_build({game}, {group}): {e}"));
    let mut m = Match { sides: [side.clone(), side], ..Match::empty(content, game).unwrap() };
    m.rounds[0].stage = Some(
        ids::stage(content, game, stage_key)
            .unwrap_or_else(|| panic!("missing stage {stage_key} in {game}")),
    );
    let mut b = Battle::new(m.round(content, 1), content.clone());
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let idle = PlayerTick::default();
    for _ in 0..500 {
        let t0 = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { idle.clone() };
        let t1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { idle.clone() };
        b.tick(&[t0, t1], TickEvents::default());
        if !b.paused && b.round.battle_time > 15 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            break;
        }
    }
    assert!(!b.paused && b.round.battle_time > 15, "{game}: failed to reach fight state");
    for side_idx in 0..2 {
        let p = b.player(side_idx).unwrap_or_else(|| panic!("{game}: missing player {side_idx}"));
        let o = b.objects.get_mut(p);
        o.hp = 2000;
        o.max_hp = 2000;
    }
    b
}

fn inject_chip(b: &mut Battle, content: &Content, shooter: usize, handle: ChipHandle) {
    let dmg = chip_damage(b, Some(handle), shooter as u8);
    let code = content.defs.chip(handle).record.codes.first().copied().unwrap_or(ChipCode::ASTERISK);
    let mut hand = ChipHand::empty(content);
    hand.ids[0] = Some(handle);
    hand.damage[0] = dmg;
    hand.selection[0] = Some(FolderChip::new(handle, code));
    b.hands[shooter] = hand;
    b.turn_transforms[shooter].form = None;
    if let ChipUsage::Action(action) = content.defs.chip(handle).usage
        && let Some((fi, _)) = content
            .defs
            .forms
            .iter()
            .enumerate()
            .find(|(_, f)| !f.record.base && f.record.change == Some(action))
    {
        b.turn_transforms[shooter].form = Some(FormHandle(fi as u16));
    }
    if let Some(r) = b.player(shooter as u8) {
        let o = b.objects.get_mut(r);
        o.chips_held = 1;
        o.chip = Some(handle);
    }
}

fn step_player(b: &mut Battle, side: usize, key: u16, wait: usize) {
    let idle = PlayerTick::default();
    let mut inputs = [idle.clone(), idle.clone()];
    inputs[side].held = key;
    b.tick(&inputs, TickEvents::default());
    let idle_pair = [idle.clone(), idle];
    for _ in 0..wait {
        b.tick(&idle_pair, TickEvents::default());
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic>".to_string()
    }
}

fn run_chip_scenario(
    base: &Battle,
    content: &Content,
    shooter: usize,
    handle: ChipHandle,
) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(|| {
        let mut b = base.clone();
        inject_chip(&mut b, content, shooter, handle);

        let idle = PlayerTick::default();
        let idle_pair = [idle.clone(), idle.clone()];
        let mut fire_a = [idle.clone(), idle.clone()];
        fire_a[shooter].held = keys::A;
        b.tick(&fire_a, TickEvents::default());

        for _ in 0..40 {
            b.tick(&idle_pair, TickEvents::default());
        }

        let defender = 1 - shooter;
        let mut def_buster = [idle.clone(), idle.clone()];
        def_buster[defender].held = keys::B;
        b.tick(&def_buster, TickEvents::default());

        for _ in 0..220 {
            b.tick(&idle_pair, TickEvents::default());
        }

        step_player(&mut b, defender, keys::RIGHT, 15);
        step_player(&mut b, defender, keys::LEFT, 15);

        let mut fire_b = [idle.clone(), idle];
        fire_b[shooter].held = keys::B;
        b.tick(&fire_b, TickEvents::default());
        for _ in 0..40 {
            b.tick(&idle_pair, TickEvents::default());
        }
    }))
    .map_err(|e| panic_message(&*e))
}

fn audit_game(game: &str, group: &str, stage_key: &str) {
    let content = load_content(game);
    let std_range = ready_battle(&content, game, group, stage_key);

    let mut close_range = std_range.clone();
    step_player(&mut close_range, 0, keys::RIGHT, 15);
    step_player(&mut close_range, 1, keys::RIGHT, 15);
    let p0_close = close_range.player(0).unwrap();
    let p1_close = close_range.player(1).unwrap();
    assert_eq!(close_range.objects.get(p0_close).panel.x, 3, "{game}: close_range p0 at x=3");
    assert_eq!(close_range.objects.get(p1_close).panel.x, 4, "{game}: close_range p1 at x=4");

    let mut side1_edge_obstacle = std_range.clone();
    step_player(&mut side1_edge_obstacle, 0, keys::LEFT, 15);
    step_player(&mut side1_edge_obstacle, 0, keys::UP, 15);
    let p0_edge = side1_edge_obstacle.player(0).unwrap();
    assert_eq!(
        (side1_edge_obstacle.objects.get(p0_edge).panel.x, side1_edge_obstacle.objects.get(p0_edge).panel.y),
        (1, 1),
        "{game}: p0 at (1, 1)"
    );
    if let Some(rockcube) = ids::chip(&content, game, "rockcube") {
        inject_chip(&mut side1_edge_obstacle, &content, 1, rockcube);
        let idle = PlayerTick::default();
        let idle_pair = [idle.clone(), idle.clone()];
        let mut fire_a = [idle.clone(), idle];
        fire_a[1].held = keys::A;
        side1_edge_obstacle.tick(&fire_a, TickEvents::default());
        for _ in 0..220 {
            side1_edge_obstacle.tick(&idle_pair, TickEvents::default());
            if !side1_edge_obstacle.is_dimmed() && side1_edge_obstacle.hands[1].remaining() == 0 {
                break;
            }
        }
        for _ in 0..15 {
            side1_edge_obstacle.tick(&idle_pair, TickEvents::default());
        }
        assert!(
            !side1_edge_obstacle.is_dimmed() && side1_edge_obstacle.hands[1].remaining() == 0,
            "{game}: rockcube must finish dimming and clear hand"
        );
    }

    let mut tested = 0usize;
    let mut skipped = Vec::new();
    let mut failures = Vec::new();

    for i in 0..content.defs.chips.len() {
        let handle = ChipHandle(i as u16);
        let key = &content.defs.chip(handle).key;
        if key.is_empty() || !ids::in_game(&content, game, key) {
            skipped.push(key.clone());
            continue;
        }
        tested += 1;
        for (scenario_name, base, shooter) in [
            ("std_range", &std_range, 0usize),
            ("close_range", &close_range, 0usize),
            ("side1_edge_obstacle", &side1_edge_obstacle, 1usize),
        ] {
            if let Err(msg) = run_chip_scenario(base, &content, shooter, handle) {
                failures.push((key.clone(), scenario_name, msg));
            }
        }
    }

    eprintln!(
        "[{game}] audited {tested} chips across 3 scenarios ({} skipped: {skipped:?}), {} failures",
        skipped.len(),
        failures.len()
    );
    for (key, scenario, msg) in &failures {
        eprintln!("  FAIL {game} chip={key} scenario={scenario}: {msg}");
    }
    assert!(
        failures.is_empty(),
        "{game}: {} chip scenario failure(s):\n{}",
        failures.len(),
        failures
            .iter()
            .map(|(k, s, m)| format!("- {k} [{s}]: {m}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn all_exe2_chips_no_crash() {
    audit_game("exe2", "", "comp");
}

#[test]
fn all_exe3_chips_no_crash() {
    audit_game("exe3", "white", "light-1");
}

#[test]
fn all_exe4_chips_no_crash() {
    audit_game("exe4", "redsun", "netbattle-1");
}

#[test]
fn all_exe5_chips_no_crash() {
    audit_game("exe5", "protoman", "netbattle-1");
}

#[test]
fn all_exe6_chips_no_crash() {
    audit_game("exe6", "gregar", "netbattle-1");
}
