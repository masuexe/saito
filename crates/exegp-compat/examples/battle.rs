//! Compare R4-S01 and its R4-B01 slot swap with an independent per-frame capture.
use exegp_compat::{
    Catalog, Deck,
    battle::{
        Battle,
        Side::{self, Left, Right},
        Source::{self, Chip, Slot},
    },
};
use serde::Deserialize;
use std::{env, fs};

#[derive(Deserialize)]
struct Trace {
    schema: String,
    entry: String,
    hp_events: Vec<Row>,
    // The original exegp_r4_replay.py output only covers the baseline.
    #[serde(default)]
    sample_id: Sample,
    player_records: Option<[u8; 11]>,
}

#[derive(Default, Deserialize, Clone, Copy, PartialEq)]
enum Sample {
    #[default]
    #[serde(rename = "R4-S01")]
    Baseline,
    #[serde(rename = "R4-B01")]
    Swap,
}

#[derive(Deserialize)]
struct Row {
    press: u32,
    hp: [u16; 2],
    left_delta: i32,
    right_delta: i32,
}

const START: [u16; 2] = [500, 500];
const DECK: [u8; 12] = [200, 4, 31, 52, 6, 36, 68, 8, 30, 85, 4, 9];

// Frame one follows one warm-up frame after natural entry. Source assignments
// come from turn1-actions.md, attribution-status.md and navi-ap.md.
// None means the amount must be observed even if the screen names the action.
type Step = (u32, [u16; 2], Option<(Side, Source)>);
const BASELINE: [Step; 17] = [
    (388, [500, 470], Some((Left, Slot(1)))),
    (936, [470, 470], Some((Right, Chip(4)))),
    (1494, [470, 410], Some((Left, Slot(3)))),
    (1866, [470, 460], Some((Right, Chip(119)))),
    (2176, [470, 400], Some((Left, Slot(6)))),
    (2832, [440, 400], Some((Right, Chip(239)))),
    (3136, [440, 350], None),
    (4139, [410, 350], None),
    (4687, [410, 320], Some((Left, Chip(4)))),
    (5245, [410, 260], Some((Left, Chip(52)))),
    (5617, [360, 260], None),
    (6175, [360, 200], Some((Left, Chip(68)))),
    (6800, [330, 200], None),
    (7136, [330, 150], Some((Left, Slot(0)))),
    (8002, [320, 150], None),
    (9068, [320, 60], Some((Left, Slot(2)))),
    (9585, [320, 0], Some((Left, Slot(4)))),
];

fn verify(catalog: &Catalog, deck: Deck, trace: &Trace) -> Result<usize, String> {
    if trace.schema != "exegp-r4-replay-v1" || trace.entry != "natural" {
        return Err("expected an exegp-r4-replay-v1 natural entry".into());
    }
    if deck.slots() != &DECK {
        return Err("save file 1 must have the R4-S01 deck equipped".into());
    }
    let deck = match trace.sample_id {
        Sample::Baseline => deck,
        Sample::Swap => deck
            .swapping(catalog, 2, 4)
            .map_err(|e| format!("swap failed with {e:?}"))?,
    };
    if let Some(records) = trace.player_records {
        if records != deck.battle_record_ids() {
            return Err(format!(
                "expected setup records {:?}, got {records:?}",
                deck.battle_record_ids()
            ));
        }
    } else if trace.sample_id == Sample::Swap {
        return Err("R4-B01 requires the player setup records".into());
    }
    if trace.hp_events.len() != BASELINE.len() {
        return Err(format!(
            "expected {} HP events, got {}",
            BASELINE.len(),
            trace.hp_events.len()
        ));
    }
    let mut battle =
        Battle::new(catalog, [Some(deck), None], START).map_err(|e| format!("{e:?}"))?;
    let mut computed = 0;
    for ((frame, hp, action), row) in BASELINE.into_iter().zip(&trace.hp_events) {
        // Replay samples once after each A press (one frame on, 30 off).
        let press = (frame - 1) / 31;
        let before = battle.hp();
        // The blind sample shares timing and the first 15 outcomes. Compute
        // its final two outcomes from the swapped deck without a second HP table.
        let between_hits = trace.sample_id == Sample::Swap && press == 292;
        if !between_hits && row.hp != hp {
            return Err(format!("frame {frame} expected {hp:?}, got {:?}", row.hp));
        }
        let delta = |i: usize| i32::from(row.hp[i]) - i32::from(before[i]);
        let expected = (press, delta(0), delta(1));
        let actual = (row.press, row.left_delta, row.right_delta);
        if actual != expected {
            return Err(format!(
                "frame {frame} replay mismatch, expected {expected:?}, got {actual:?}"
            ));
        }
        if let Some((actor, source)) = action {
            let event = battle
                .resolve(frame, actor, source)
                .map_err(|e| format!("press {press} resolution failed with {e:?}"))?;
            if event.after != row.hp {
                return Err(format!(
                    "press {press} expected {:?}, computed {event:?}",
                    row.hp
                ));
            }
            computed += 1;
        } else {
            battle
                .observe(frame, row.hp)
                .map_err(|e| format!("press {press} observation failed with {e:?}"))?;
        }
    }
    Ok(computed)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args_os()
        .nth(1)
        .ok_or("expected the path to a natural replay JSON file")?;
    let trace = serde_json::from_slice(&fs::read(path)?)?;
    let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").ok_or("set SAITO_EXEGP_ROM")?)?;
    let catalog = Catalog::read(&rom).map_err(|e| format!("catalog error {e:?}"))?;
    let save = fs::read(env::var_os("SAITO_EXEGP_TEST_SAVE").ok_or("set SAITO_EXEGP_TEST_SAVE")?)?;
    let deck = Deck::import_sram(&catalog, &save, 0).map_err(|e| format!("save error {e:?}"))?;
    let computed = verify(&catalog, deck, &trace)?;
    let total = trace.hp_events.len();
    let name = match trace.sample_id {
        Sample::Baseline => "R4-S01",
        Sample::Swap => "R4-B01",
    };
    println!(
        "{name} matched {total} HP events ({computed} computed, {} observed)",
        total - computed
    );
    Ok(())
}

#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

#[test]
fn baseline_checks_computed_and_observed_rows() {
    let mut rom = common::rom();
    let catalog = Catalog::read(&rom).unwrap();
    let mut deck = Deck::default();
    for (slot, id) in DECK.into_iter().enumerate() {
        deck = deck.replacing(&catalog, slot, id).unwrap();
    }
    let mut trace = Trace {
        schema: "exegp-r4-replay-v1".into(),
        entry: "natural".into(),
        hp_events: Vec::new(),
        sample_id: Sample::Baseline,
        player_records: None,
    };
    let mut prev = START;
    let presses = [
        12, 30, 48, 60, 70, 91, 101, 133, 151, 169, 181, 199, 219, 230, 258, 292, 309,
    ];
    for (press, (_, hp, _)) in presses.into_iter().zip(BASELINE) {
        trace.hp_events.push(Row {
            press,
            hp,
            left_delta: i32::from(hp[0]) - i32::from(prev[0]),
            right_delta: i32::from(hp[1]) - i32::from(prev[1]),
        });
        prev = hp;
    }
    assert_eq!(verify(&catalog, deck, &trace), Ok(12));

    // A matching HP trace cannot conceal a wrong setup record or vice versa.
    trace.sample_id = Sample::Swap;
    trace.player_records = Some(deck.battle_record_ids());
    assert!(
        verify(&catalog, deck, &trace)
            .unwrap_err()
            .contains("setup records")
    );
    trace.player_records = Some([4, 6, 52, 31, 36, 68, 8, 30, 85, 4, 9]);
    assert!(
        verify(&catalog, deck, &trace)
            .unwrap_err()
            .contains("press 292")
    );
    trace.hp_events[15].hp = [320, 90];
    trace.hp_events[15].right_delta = -60;
    trace.hp_events[16].right_delta = -90;
    assert_eq!(verify(&catalog, deck, &trace), Ok(12));

    // A changed AP must break the computed hit even with a perfect trace.
    rom[0x2a1ae0 + 4 * 16 + 4] = 40;
    let altered = Catalog::read(&rom).unwrap();
    assert!(
        verify(&altered, deck, &trace)
            .unwrap_err()
            .contains("press 12")
    );
    trace.hp_events[6].right_delta += 1;
    assert!(
        verify(&catalog, deck, &trace)
            .unwrap_err()
            .contains("frame 3136")
    );
    trace.hp_events.pop();
    assert!(
        verify(&catalog, deck, &trace)
            .unwrap_err()
            .contains("expected 17 HP events")
    );
}
