//! Exhaustive all-chips smoke, engine-stop, and rollback determinism gate
//! across every game pack discovered under `content/`.
//!
//! For every registered chip of every game pack, clones ready-to-fight battle
//! states across three scenarios (`std_range`, `close_range`,
//! `side1_edge_obstacle`) and fires the chip under `catch_unwind`, checking:
//! - no panic and no `Battle::is_stopped()` (`RoundEnd::Error`);
//! - mid-action rollback determinism (`save_state` -> reference ticks ->
//!   divergent mispredicted branch -> `load_state` -> exact tick-by-tick
//!   `digest()` match on replay) at two checkpoints per chip;
//! - clean follow-up movement and buster shot.

#[path = "support/chip_battle.rs"]
mod chip_battle;

use chip_battle::{CONTENT_DIR, inject_chip, load_content, ready_battle};
use saito_battle::battle::{Battle, RoundEnd, TickEvents};
use saito_battle::content::Content;
use saito_battle::input::{PlayerTick, keys};
use saito_content_api::{ChipHandle, PackKind, packs};
use saito_match::ids;
use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// Game packs that have their own parallel `#[test]` entry below so `cargo test`
/// runs them concurrently across cores. Any newly added game pack under
/// `content/` is automatically discovered and audited by
/// [`unlisted_game_packs_are_audited`].
const PARALLEL_GAMES: &[&str] = &["exe1", "exe2", "exe3", "exe4", "exe5", "exe6", "oss"];

fn check_not_stopped(b: &Battle, where_at: &str) -> Result<(), String> {
    if let Some(RoundEnd::Error(msg)) = b.round_end() {
        return Err(format!("engine stopped ({where_at}): {msg}"));
    }
    Ok(())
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

/// Snapshot `b`, advance through `planned` inputs while recording tick digests,
/// restore, run a divergent mispredicted input branch that mutates both sides'
/// movement/actions/RNG, restore again, and replay `planned` asserting exact
/// tick-by-tick digest identity. Leaves `b` at the end of `planned`.
fn step_with_rollback_check(
    b: &mut Battle,
    shooter: usize,
    checkpoint: &str,
    planned: &[[PlayerTick; 2]],
) -> Result<(), String> {
    let snap = b.save_state();
    let snap_digest = b.digest();
    let mut expected = Vec::with_capacity(planned.len());
    for (i, inputs) in planned.iter().enumerate() {
        b.tick(inputs, TickEvents::default());
        check_not_stopped(b, &format!("{checkpoint}/ref+{i}"))?;
        expected.push(b.digest());
    }

    // Mispredict branch: different movement + buster inputs on both sides.
    b.load_state(&snap);
    if b.digest() != snap_digest {
        return Err(format!("{checkpoint}: digest mismatch immediately after load_state (before mispredict)"));
    }
    let defender = 1 - shooter;
    for t in 0..10u32 {
        let mut alt = [PlayerTick::default(), PlayerTick::default()];
        alt[shooter].held = if t % 2 == 0 { keys::UP | keys::B } else { keys::LEFT };
        alt[defender].held = if t % 3 == 0 { keys::DOWN | keys::B } else { keys::RIGHT };
        b.tick(&alt, TickEvents::default());
        check_not_stopped(b, &format!("{checkpoint}/mispredict+{t}"))?;
    }

    // Roll back to snapshot and replay the exact planned inputs.
    b.load_state(&snap);
    if b.digest() != snap_digest {
        return Err(format!("{checkpoint}: digest mismatch immediately after load_state (after mispredict)"));
    }
    for (i, inputs) in planned.iter().enumerate() {
        b.tick(inputs, TickEvents::default());
        check_not_stopped(b, &format!("{checkpoint}/replay+{i}"))?;
        let got = b.digest();
        if got != expected[i] {
            return Err(format!(
                "{checkpoint}: rollback digest drift at replay tick +{i} (expected {:#018x}, got {:#018x})",
                expected[i], got
            ));
        }
    }
    Ok(())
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
    verify_rollback: bool,
) -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
        let mut b = base.clone();
        inject_chip(&mut b, content, shooter, handle);

        let idle = PlayerTick::default();
        let idle_pair = [idle.clone(), idle.clone()];
        let mut fire_a = [idle.clone(), idle.clone()];
        fire_a[shooter].held = keys::A;
        b.tick(&fire_a, TickEvents::default());
        check_not_stopped(&b, "fire_a")?;

        if verify_rollback {
            // Checkpoint 1: early windup / dimming start (ticks 1..=25).
            let early = vec![idle_pair.clone(); 25];
            step_with_rollback_check(&mut b, shooter, "early", &early)?;
            for _ in 0..15 {
                b.tick(&idle_pair, TickEvents::default());
                check_not_stopped(&b, "pre_counter")?;
            }
        } else {
            for _ in 0..40 {
                b.tick(&idle_pair, TickEvents::default());
                check_not_stopped(&b, "windup")?;
            }
        }

        let defender = 1 - shooter;
        let mut def_buster = [idle.clone(), idle.clone()];
        def_buster[defender].held = keys::B;

        if verify_rollback {
            // Checkpoint 2: mid-action / defender counter (tick 41..=65).
            let mut mid = Vec::with_capacity(25);
            mid.push(def_buster);
            mid.extend(std::iter::repeat_n(idle_pair.clone(), 24));
            step_with_rollback_check(&mut b, shooter, "mid_action", &mid)?;
            for _ in 0..196 {
                b.tick(&idle_pair, TickEvents::default());
                check_not_stopped(&b, "post_mid")?;
            }
        } else {
            b.tick(&def_buster, TickEvents::default());
            check_not_stopped(&b, "def_buster")?;
            for _ in 0..220 {
                b.tick(&idle_pair, TickEvents::default());
                check_not_stopped(&b, "cooldown")?;
            }
        }

        step_player(&mut b, defender, keys::RIGHT, 15);
        check_not_stopped(&b, "def_right")?;
        step_player(&mut b, defender, keys::LEFT, 15);
        check_not_stopped(&b, "def_left")?;

        let mut fire_b = [idle.clone(), idle];
        fire_b[shooter].held = keys::B;
        b.tick(&fire_b, TickEvents::default());
        check_not_stopped(&b, "follow_up_b")?;
        for _ in 0..40 {
            b.tick(&idle_pair, TickEvents::default());
            check_not_stopped(&b, "tail")?;
        }
        Ok(())
    })) {
        Ok(res) => res,
        Err(e) => Err(panic_message(&*e)),
    }
}

fn audit_game(game: &str) {
    let content = load_content(game);
    // Real Operation controls movement independently of directional inputs.
    let auto = content.rules().flow.real_operation();
    let formation = |starts| chip_battle::ready_battle_at(&content, game, None, Some(starts));
    let std_range = if auto { formation([(2, 2), (5, 2)]) } else { ready_battle(&content, game) };

    let close_range = if auto {
        formation([(3, 2), (4, 2)])
    } else {
        let mut close_range = std_range.clone();
        step_player(&mut close_range, 0, keys::RIGHT, 15);
        step_player(&mut close_range, 1, keys::RIGHT, 15);
        close_range
    };
    let p0_close = close_range.player(0).unwrap();
    let p1_close = close_range.player(1).unwrap();
    assert_eq!(close_range.objects.get(p0_close).panel.x, 3, "{game}: close_range p0 at x=3");
    assert_eq!(close_range.objects.get(p1_close).panel.x, 4, "{game}: close_range p1 at x=4");

    let mut side1_edge_obstacle = if auto {
        formation([(1, 1), (5, 2)])
    } else {
        let mut side1_edge_obstacle = std_range.clone();
        step_player(&mut side1_edge_obstacle, 0, keys::LEFT, 15);
        step_player(&mut side1_edge_obstacle, 0, keys::UP, 15);
        side1_edge_obstacle
    };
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
        for (scenario_name, base, shooter, verify_rollback) in [
            ("std_range", &std_range, 0usize, true),
            ("close_range", &close_range, 0usize, false),
            ("side1_edge_obstacle", &side1_edge_obstacle, 1usize, false),
        ] {
            if let Err(msg) = run_chip_scenario(base, &content, shooter, handle, verify_rollback) {
                failures.push((key.clone(), scenario_name, msg));
            }
        }
    }

    assert!(tested > 0, "{game}: expected at least one chip to audit");
    eprintln!(
        "[{game}] audited {tested} chips across 3 scenarios + rollback determinism ({} skipped: {skipped:?}), {} failures",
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
fn all_exe1_chips_no_crash() {
    audit_game("exe1");
}

#[test]
fn all_oss_chips_no_crash() {
    audit_game("oss");
}

#[test]
fn all_exe2_chips_no_crash() {
    audit_game("exe2");
}

#[test]
fn all_exe3_chips_no_crash() {
    audit_game("exe3");
}

#[test]
fn all_exe4_chips_no_crash() {
    audit_game("exe4");
}

#[test]
fn all_exe5_chips_no_crash() {
    audit_game("exe5");
}

#[test]
fn all_exe6_chips_no_crash() {
    audit_game("exe6");
}

/// Dynamically discovers every `kind = "game"` pack under `content/` and audits
/// any game not yet listed in [`PARALLEL_GAMES`] so newly added games are
/// covered automatically without manual wiring.
#[test]
fn unlisted_game_packs_are_audited() {
    let dir = Path::new(CONTENT_DIR);
    let mut discovered: Vec<String> = packs::packs(dir)
        .unwrap_or_else(|e| panic!("content/: {e}"))
        .into_iter()
        .filter(|p| p.kind == PackKind::Game)
        .map(|p| p.id)
        .collect();
    discovered.sort();
    assert!(!discovered.is_empty(), "expected at least one game pack under content/");
    for game in discovered {
        if !PARALLEL_GAMES.contains(&game.as_str()) {
            audit_game(&game);
        }
    }
}

#[test]
fn primary_element_icons_match_the_rom_tables() {
    use saito_battle::content::Element;

    let mut errors = Vec::new();
    for (game, expected_count) in [("exe1", 176), ("oss", 181), ("exe2", 266), ("exe3", 312)] {
        let c = load_content(game);
        let path = Path::new(CONTENT_DIR).join(game).join("compat/chips.toml");
        let chips: toml::Table = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut count = 0;
        for (key, entry) in &chips {
            let id = entry["id"].as_integer().unwrap();
            let listed = match game {
                "exe2" => matches!(id, 1..=265 | 270),
                "exe3" => (1..=312).contains(&id),
                _ => entry["library"].as_integer() != Some(255),
            };
            if !listed {
                continue;
            }
            let handle = ids::chip(&c, game, key).unwrap();
            let chip = c.chip(handle);
            let expected = match entry["element"].as_str().unwrap() {
                "heat" => "fire",
                name => name,
            };
            let element = match chip.element {
                Element::Null => "null",
                Element::Fire => "fire",
                Element::Aqua => "aqua",
                Element::Elec => "elec",
                Element::Wood => "wood",
            };
            let info = saito_match::build::chip_info(&c, None, handle, &|_| None);
            let icon = info.family_name.as_deref().unwrap();
            if element != expected || icon != expected {
                errors.push(format!("{game}/{key}: ROM {expected}, element {element}, icon {icon}"));
            }
            count += 1;
        }
        assert_eq!(count, expected_count, "{game}");
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
