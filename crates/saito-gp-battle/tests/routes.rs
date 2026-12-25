//! Compare the public event stream with the cartridge captures. Only the
//! opening decks, selection word, starting field and player inputs drive the simulation.
use saito_gp_battle::{
    Action, Battle, Catalog, DecisionReason, Deck, Event, Impact, NaviOutcome, Side, SlotOutcome,
    Socket, Stop,
};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};

fn check_route(mut battle: Battle, round: u8, row: &Value) -> usize {
    let record = |side, slot| {
        if side == Side::Left {
            slot - 1
        } else {
            slot + 11
        }
    };
    let mut events = vec![];
    let mut last = battle.state();
    loop {
        let e = match battle.step() {
            Ok(event) => event,
            Err(Stop::NaviActions) => break,
            Err(reason) => panic!("premature stop {reason:?}"),
        };
        assert_eq!(e.before, last);
        assert_eq!(e.after, battle.state());
        last = e.after;
        let a = e.action;
        assert_eq!(battle.decks()[a.side as usize].slots()[a.slot], a.chip);
        let change = match e.impact {
            Impact::Hit {
                slot,
                before,
                after,
            } if before != after => {
                let foe = if a.side == Side::Left {
                    Side::Right
                } else {
                    Side::Left
                };
                json!([record(foe, slot), before, after])
            }
            _ => json!([]),
        };
        let [left, right] = e.after.health.navis;
        let stage = e.after.stage;
        let mut event = vec![
            json!(record(a.side, a.slot)),
            json!(e.draws),
            json!(e.after.word),
            json!(left),
            json!(right),
        ];
        if round == 10 {
            assert_eq!(row[1][events.len()][1], stage);
        } else {
            event.push(json!(stage));
        }
        event.push(change);
        events.push(Value::Array(event));
        assert!(events.len() <= 6);
    }
    assert_eq!(events.as_slice(), row[0].as_array().unwrap());
    events.len()
}

#[test]
#[ignore = "requires local A89J and the rockmanexe-reverse R10 and R11 fixtures"]
fn a89j_program_events_match_both_stage_corpora() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let root = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let deck = |slots: &[(usize, u8)]| {
        slots.iter().fold(Deck::default(), |deck, &(slot, id)| {
            deck.replacing(&cat, slot, id).unwrap()
        })
    };
    let right = deck(&[(0, 239), (1, 4), (3, 119)]);
    for round in [10, 11] {
        let path = root.join(format!("docs/exegp/samples/round{round}/samples.json"));
        let data: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let routes = data["routes"].as_array().unwrap();
        let mut count = 0;
        for (i, row) in routes.iter().enumerate() {
            let (left, seed, stage) = if round == 10 {
                let navi = [200, 208, 210, 239][i / 10];
                let blade = [31, 30][i / 5 % 2];
                let seed = [0xe2ea, 0x0293, 0x0a92, 0xe4db][i % 4];
                (
                    deck(&[(0, navi), (1, blade), (3, 4), (6, 68)]),
                    seed,
                    (i % 5) as u8,
                )
            } else {
                let setter = 184 + (i / 4) as u8;
                let blade = [30, 31][i / 2 % 2];
                let seed = [0x42d6, 0x0293][i % 2];
                (deck(&[(1, setter), (3, blade), (6, 68)]), seed, 0)
            };
            let battle = Battle::new(&cat, [left, right], seed, stage).unwrap();
            count += check_route(battle, round, row);
        }
        assert_eq!(
            (routes.len(), count),
            if round == 10 { (40, 180) } else { (28, 116) }
        );
    }
}

#[test]
#[ignore = "requires local A89J and round 13 capture"]
fn a89j_continuous_routes_match_every_transition() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let root = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let data: Value = serde_json::from_slice(
        &fs::read(root.join("docs/exegp/samples/round13/samples.json")).unwrap(),
    )
    .unwrap();
    for (name, count) in [("primary", 17), ("control", 10), ("blind", 10)] {
        let route = &data[name];
        let records = &route["inputs"]["opening_records"];
        let decks = [0, 1].map(|i| {
            (0..12).fold(Deck::default(), |deck, slot| {
                let id = records[record(i, slot).to_string()]["chip"]
                    .as_u64()
                    .unwrap_or(0);
                deck.replacing(&cat, slot, id as u8).unwrap()
            })
        });
        let mut battle = Battle::new(&cat, decks, 0xe2ea, 0).unwrap();
        let events = route["observations"]["events"].as_array().unwrap();
        assert_eq!(events.len(), count);
        for sample in events {
            let state = battle.state();
            let e = battle.advance().unwrap();
            assert_eq!(state, e.before);
            assert_eq!(battle.state(), e.after);
            let mut actual = json!({
                "draws":e.draws,"wb":state.word,"wa":e.after.word,
                "fb":state.stage,"fa":e.after.stage,"nb":state.health.navis,"na":e.after.health.navis,
            });
            let actor = match e.action {
                Action::Program(a, _) => Some((a.side, a.slot)),
                Action::Navi { side, .. } => Some((side, 0)),
                Action::SlotIn { .. }
                | Action::SlotAttack { .. }
                | Action::Defense { .. }
                | Action::Decision(_) => {
                    panic!("unexpected R14 event")
                }
                Action::Field | Action::Restore | Action::Selection => None,
            };
            actual["kind"] = match e.action {
                Action::Field => "field_phase",
                Action::Restore => "restore",
                Action::Selection => {
                    actual["slots_before"] = json!(state.paths);
                    actual["slots_after"] = json!(e.after.paths);
                    "selection"
                }
                _ => "action",
            }
            .into();
            if let Some((side, slot)) = actor {
                actual["actor"] = json!(record(side as usize, slot));
                actual["chip"] = json!(decks[side as usize].slots()[slot]);
            }
            let (hp, sp) = record_changes(&cat, &decks, e);
            actual["chp"] = json!(hp);
            actual["sp"] = json!(sp);
            for (key, val) in actual.as_object().unwrap() {
                assert_eq!(val, &sample[key], "{name} frame {} {key}", sample["frame"]);
            }
        }
        assert_eq!(battle.advance(), Err(Stop::SelectionLimit));
    }
}

fn record(i: usize, slot: usize) -> i32 {
    (12 * i + slot) as i32 - 1
}

fn record_changes(cat: &Catalog, decks: &[Deck; 2], e: Event) -> (Vec<Value>, Vec<Value>) {
    let state = e.before;
    let mut hp = vec![];
    let mut sp = vec![];
    for (i, deck) in decks.iter().enumerate() {
        for (slot, &id) in deck.slots().iter().enumerate() {
            if state.spent[i][slot] != e.after.spent[i][slot] {
                let speed = cat.get(id).unwrap().sp;
                let (old, new) = if state.spent[i][slot] {
                    (0, speed)
                } else {
                    (speed, 0)
                };
                sp.push(json!([record(i, slot), old, new]));
            }
        }
        if e.action != Action::Selection {
            assert_eq!(e.after.paths, state.paths);
            for (j, slot) in state.paths[i].into_iter().enumerate() {
                let old = state.health.programs[i][j];
                let new = e.after.health.programs[i][j];
                if old != new {
                    hp.push(json!([record(i, slot), old, new]));
                }
            }
        }
        let sockets = |s: saito_gp_battle::State| [s.player_socket_hp, s.opponent_socket_hp][i];
        for (j, old) in sockets(state).into_iter().enumerate() {
            let new = sockets(e.after)[j];
            if old != new {
                hp.push(json!([record(i, exegp_compat::R + j), old, new]));
            }
        }
    }
    (hp, sp)
}

#[test]
#[ignore = "requires local A89J and round 14 capture"]
fn a89j_mirror_matches_every_transition_through_ko() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let root = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let data: Value = serde_json::from_slice(
        &fs::read(root.join("docs/exegp/samples/round14/samples.json")).unwrap(),
    )
    .unwrap();
    let route = &data["mirror_route"];
    let mut battle = Battle::mirror(&cat, 0xe2ea).unwrap();
    for (i, deck) in battle.decks().iter().enumerate() {
        for (slot, &id) in deck.slots().iter().enumerate() {
            assert_eq!(
                route["opening"]["records"][record(i, slot).to_string()]["chip"],
                id
            );
        }
    }
    let samples = route["events"].as_array().unwrap();
    assert_eq!(samples[23]["frame"], 12660);
    for sample in &samples[..24] {
        let before = battle.state();
        let e = battle.advance().unwrap();
        assert_eq!(before, e.before);
        assert_eq!(battle.state(), e.after);
        let (hp, sp) = record_changes(&cat, battle.decks(), e);
        // Record 23 aliases selection metadata beyond the two decks.
        let changes = |key: &str| {
            sample[key]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r[0] != 23)
                .cloned()
                .collect::<Vec<_>>()
        };
        let frame = &sample["frame"];
        assert_eq!(sample["draws"], e.draws, "frame {frame}");
        assert_eq!(hp, changes("chip_hp_changes"), "frame {frame}");
        assert_eq!(sp, changes("sp_changes"), "frame {frame}");
        for (suffix, state) in [("before", before), ("after", e.after)] {
            assert_eq!(
                sample[format!("word_{suffix}")],
                state.word.unwrap(),
                "frame {frame}"
            );
            assert_eq!(
                sample[format!("hp_{suffix}")],
                json!(state.health.navis),
                "frame {frame}"
            );
            assert_eq!(
                sample[format!("gauges_{suffix}")],
                json!(state.gauges.unwrap()),
                "frame {frame}"
            );
        }
    }
    assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Right)));
}

fn sample_root() -> PathBuf {
    env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        })
        .join("docs/exegp/samples")
}

fn navi_capture_path(round: u8) -> PathBuf {
    env::var_os(format!("SAITO_EXEGP_R{round}_SAMPLES"))
        .map(PathBuf::from)
        .unwrap_or_else(|| sample_root().join(format!("round{round}/samples.json")))
}

fn navi_captures(round: u8) -> Value {
    serde_json::from_slice(&fs::read(navi_capture_path(round)).unwrap()).unwrap()
}

fn check_navi_fight(cat: &Catalog, decks: [Deck; 2], seed: u16, row: &Value, round: u8) -> usize {
    let [left, right] = decks.map(|d| d.slots()[0]);
    let mut battle = Battle::preview(cat, decks, seed, 0).unwrap();
    let start = battle.state();
    let initial = if round == 18 {
        "initial_word"
    } else {
        "initial"
    };
    assert_eq!(row[initial], start.word.unwrap());
    assert_eq!(row["paths"], json!(start.paths));
    for sample in row["events"].as_array().unwrap() {
        let before = battle.state();
        let e = battle.advance().unwrap();
        assert_eq!(before, e.before);
        assert_eq!(battle.state(), e.after);
        let context = format!("{left}/{right} {seed:04X} frame {}", sample[0]);
        let action = match e.action {
            Action::Program(a, _) => json!(record(a.side as usize, a.slot)),
            Action::Navi { side, outcome } => {
                assert_eq!(
                    outcome == NaviOutcome::Hit,
                    before.health.navis != e.after.health.navis,
                    "{context}"
                );
                let target = 1 - side as usize;
                assert_eq!(
                    outcome == NaviOutcome::Absorbed,
                    before.barriers[target] && !e.after.barriers[target],
                    "{context}"
                );
                // The slot probe labels the final hit by its phase. Its SP
                // change still identifies the attacking record.
                if sample[2] == "ko" && e.after.health.navis.contains(&0) {
                    json!("ko")
                } else {
                    json!(record(side as usize, 0))
                }
            }
            Action::SlotIn {
                side: Side::Right, ..
            } => json!("slot_entry"),
            Action::SlotAttack {
                side: Side::Right,
                slot,
                ..
            } => json!(record(1, slot as usize)),
            Action::Field => {
                assert!(before.barriers.contains(&true), "{context}");
                assert_eq!(e.after.barriers, [false; 2], "{context}");
                json!("end")
            }
            Action::Restore => json!("restore"),
            Action::Selection if sample[2] == "selection" => json!("selection"),
            Action::Selection => json!(e.after.paths),
            _ => panic!("unexpected socket at {context}"),
        };
        let (hp, sp) = record_changes(cat, &decks, e);
        let mut word = before.word.unwrap();
        for _ in 0..e.draws {
            word = word.wrapping_add(0x8d94).wrapping_mul(5).swap_bytes();
        }
        assert_eq!(word, e.after.word.unwrap(), "{context}");
        let mut fields = vec![sample[0].clone(), json!(e.after.turn), action];
        match round {
            17 => fields.push(json!(word)),
            18 => fields.extend([json!(before.word), json!(word), json!(e.draws)]),
            _ => unreachable!(),
        }
        fields.extend([
            json!(e.after.health.navis),
            json!(e.after.gauges),
            json!(hp),
            json!(sp),
        ]);
        let actual = Value::Array(fields);
        assert_eq!(sample, &actual, "{context}");
    }
    // The original R18 recorder stopped on a word change without an SP
    // change. These four traces end at shield expiry, before SP restoration.
    let events = row["events"].as_array().unwrap();
    if events.last().unwrap()[2] == "end" {
        assert_eq!(round, 18);
        let restore = battle.advance().unwrap();
        assert_eq!((restore.action, restore.draws), (Action::Restore, 0));
        assert_eq!(restore.before.word, restore.after.word);
        return events.len();
    }
    let loser = if battle.state().health.navis[0] == 0 {
        Side::Left
    } else {
        Side::Right
    };
    assert_eq!(battle.advance(), Err(Stop::KnockedOut(loser)));
    row["events"].as_array().unwrap().len()
}

#[test]
#[ignore = "requires local A89J and round 17 captures"]
fn a89j_mixed_navis_match_through_first_ko() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let data = navi_captures(17);
    let routes = data.as_array().unwrap();
    let sparse = [1, 0, 7, 0, 0, 19, 23, 0, 0];
    let dense = [4, 55, 40, 2, 16, 85, 17, 1, 5];
    let openings = [
        (0xe2ea, sparse),
        (0x428d, sparse),
        (0xa731, sparse),
        (0x1b7d, dense),
    ];
    let mut count = 0;
    let mut routes = routes.iter();
    for (seed, grid) in openings {
        let base = grid
            .into_iter()
            .enumerate()
            .fold(Deck::default(), |deck, (i, id)| {
                deck.replacing(&cat, i + 1, id).unwrap()
            });
        for [left, right] in [239, 208, 209, 210, 211]
            .into_iter()
            .flat_map(|id| [[200, id], [id, 200]])
        {
            let row = routes.next().unwrap();
            assert_eq!(row["left"], left);
            assert_eq!(row["right"], right);
            assert_eq!(row["seed"], seed);
            let decks = [left, right].map(|id| base.replacing(&cat, 0, id).unwrap());
            count += check_navi_fight(&cat, decks, seed, row, 17);
        }
    }
    assert!(routes.next().is_none());
    assert_eq!(count, 901);
}

fn round18_decks(cat: &Catalog, row: &Value) -> ([Deck; 2], u16) {
    let seed = u16::try_from(row["seed"].as_u64().unwrap()).unwrap();
    let decks = ["left", "right"].map(|side| {
        let id = u8::try_from(row[side].as_u64().unwrap()).unwrap();
        let grid: [u8; 11] = serde_json::from_value(row[format!("{side}_grid")].clone()).unwrap();
        std::iter::once(id)
            .chain(grid)
            .enumerate()
            .fold(Deck::default(), |deck, (slot, id)| {
                deck.replacing(cat, slot, id).unwrap()
            })
    });
    (decks, seed)
}

#[test]
#[ignore = "requires local A89J and round 18 captures"]
fn a89j_elemental_navi_fights_match_through_first_ko() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let data = navi_captures(18);
    assert_eq!(data["field"], 0);
    let mut seen = std::collections::BTreeSet::new();
    let mut count = 0;
    for row in data["elemental_routes"].as_array().unwrap() {
        let (decks, seed) = round18_decks(&cat, row);
        assert!(seen.insert((decks.map(|deck| deck.slots()[0]), seed)));
        count += check_navi_fight(&cat, decks, seed, row, 18);
    }
    assert_eq!(seen.len(), 39);
    assert_eq!(count, 819);
}

#[test]
#[ignore = "requires local A89J and round 18 captures"]
fn a89j_barrier_fights_match_through_ko_or_expiry() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let data = navi_captures(18);
    assert_eq!(data["field"], 0);
    for (key, fights, events) in [
        ("barrier_routes", 6, 181),
        ("barrier_navi_routes", 6, 146),
        ("barrier_miss_routes", 18, 441),
        ("barrier_after_miss_routes", 10, 261),
    ] {
        let mut seen = std::collections::BTreeSet::new();
        let mut count = 0;
        for row in data[key].as_array().unwrap() {
            let (decks, seed) = round18_decks(&cat, row);
            assert!(decks[0].slots()[1..exegp_compat::R].contains(&145));
            assert!(seen.insert((decks.map(|deck| deck.slots()[0]), seed)));
            count += check_navi_fight(&cat, decks, seed, row, 18);
        }
        assert_eq!(seen.len(), fights, "{key}");
        assert_eq!(count, events, "{key}");
    }
}

#[test]
#[ignore = "requires local A89J and round 18 captures"]
fn a89j_mixed_opponent_slot_in_matches_empty_grid_controls_and_r_attacks() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let data = navi_captures(18);
    assert_eq!(data["field"], 0);
    let rows = data["slot_in_routes"].as_array().unwrap();
    let mut count = 0;
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        let (decks, seed) = round18_decks(&cat, row);
        assert_eq!(seed, 0xe2ea);
        assert_eq!(decks[0], Deck::default());
        let right = decks[1].slots();
        assert_eq!(right[1..exegp_compat::R], [0; 9]);
        assert_eq!(right[exegp_compat::L], 0);
        assert!(seen.insert((right[0], right[exegp_compat::R])));
        count += check_navi_fight(&cat, decks, seed, row, 18);
    }
    assert_eq!(seen, [(210, 0), (210, 16), (239, 0), (239, 16)].into());
    assert_eq!(count, 148);
}

#[test]
#[ignore = "requires local A89J and round 18 mixed socket captures"]
fn a89j_mixed_opponent_socket_layouts_match_through_ko() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let path = navi_capture_path(18).with_file_name("mixed-slots.json");
    let rows: Vec<Value> = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut count = 0;
    let mut seen = std::collections::BTreeSet::new();
    for row in &rows {
        let (decks, seed) = round18_decks(&cat, row);
        assert!(seen.insert((decks.map(|deck| *deck.slots()), seed)));
        count += check_navi_fight(&cat, decks, seed, row, 18);
    }
    assert_eq!(seen.len(), 56);
    assert_eq!(count, 1803);
}

fn r19_data(group: &str, file: &str) -> Value {
    let dir = env::var_os(format!("SAITO_EXEGP_R19_{}", group.to_uppercase()))
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            navi_capture_path(19)
                .parent()
                .unwrap()
                .with_file_name(format!("round19-{group}"))
        });
    serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap()
}

fn r19_changes(cat: &Catalog, b: &Battle, e: Event) -> Value {
    let (hp, sp) = record_changes(cat, b.decks(), e);
    json!([
        e.after.turn,
        e.before.word,
        e.after.word,
        e.draws,
        e.after.health.navis,
        e.after.gauges,
        hp,
        sp
    ])
}

#[test]
#[ignore = "local GP ROM and round19-barrier"]
fn r19_cannon_against_barrier() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let data = r19_data("barrier", "samples.json");
    let mut count = 0;
    for group in [
        "witness_routes",
        "short_entry_routes",
        "no_barrier_routes",
        "no_press_routes",
        "blind_routes",
        "miss_natural_routes",
    ] {
        for row in data[group].as_array().unwrap() {
            let (decks, seed) = round18_decks(&cat, row);
            let mut b = Battle::preview(&cat, decks, seed, 0).unwrap();
            for sample in row["events"].as_array().unwrap() {
                let e = if sample[3] == "slot_entry" {
                    b.press(Socket::L).unwrap()
                } else {
                    b.advance().unwrap()
                };
                let expected = json!([
                    sample[1], sample[4], sample[5], sample[6], sample[7], sample[8], sample[9],
                    sample[10]
                ]);
                assert_eq!(
                    r19_changes(&cat, &b, e),
                    expected,
                    "{group} {seed:04X} frame {}",
                    sample[0]
                );
                count += 1;
            }
            assert!(b.state().health.navis.contains(&0));
        }
    }
    assert_eq!(count, 532);
}

#[test]
#[ignore = "local GP ROM and round19-player"]
fn r19_player_entry_and_controls() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let hex = |v: &Value| u16::from_str_radix(v.as_str().unwrap(), 16).unwrap();
    let mut count = 0;
    for file in ["natural.json", "manual.json", "holdout-natural.json"] {
        for row in r19_data("player", file)["runs"].as_array().unwrap() {
            let decks = ["left", "right"].map(|side| {
                let v = &row[side];
                let grid: [u8; 9] = serde_json::from_value(v["grid"].clone()).unwrap();
                let slots: [u8; 2] = serde_json::from_value(v["sockets"].clone()).unwrap();
                std::iter::once(serde_json::from_value(v["navi"].clone()).unwrap())
                    .chain(grid)
                    .chain(slots)
                    .enumerate()
                    .fold(Deck::default(), |d, (i, id)| {
                        d.replacing(&cat, i, id).unwrap()
                    })
            });
            let mut b = Battle::preview(&cat, decks, hex(&row["seed"]), 0).unwrap();
            let mut keys = row["press_log"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["accepted"] == true)
                .peekable();
            for sample in row["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| s["draws"] != 0)
            {
                let e = if matches!(
                    sample["kind"].as_str(),
                    Some("entry-short" | "entry-insert")
                ) {
                    let key = &keys.next().unwrap()["key"];
                    b.press(if key == 256 { Socket::R } else { Socket::L })
                        .unwrap()
                } else {
                    b.advance().unwrap()
                };
                // The ROM latches and clears the gauge before the entry draw.
                // The preview combines these into one input event.
                let mut gauges = sample["gauge_after"].clone();
                if let Some(p) = keys.peek()
                    && p["frame"].as_u64() <= sample["frame"].as_u64()
                {
                    gauges[0] = p["saved_after"].clone();
                }
                let hp: Vec<_> = sample["chip_hp"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|r| r[0] != -1 && r[0] != 11)
                    .collect();
                let expected = json!([
                    sample["turn"],
                    hex(&sample["word_before"]),
                    hex(&sample["word_after"]),
                    sample["draws"],
                    sample["navi_hp"],
                    gauges,
                    hp,
                    sample["chip_sp"]
                ]);
                assert_eq!(
                    r19_changes(&cat, &b, e),
                    expected,
                    "{} frame {}",
                    row["id"],
                    sample["frame"]
                );
                count += 1;
            }
            assert!(keys.next().is_none());
            assert!(b.state().health.navis.contains(&0));
        }
    }
    assert_eq!(count, 1017);
}

fn captured_decks(cat: &Catalog, row: &Value) -> [Deck; 2] {
    ["left", "right"].map(|side| {
        let deck = &row[side];
        let grid: [u8; 9] = serde_json::from_value(deck["grid"].clone()).unwrap();
        let sockets: [u8; 2] = serde_json::from_value(deck["sockets"].clone()).unwrap();
        let navi: u8 = serde_json::from_value(deck["navi"].clone()).unwrap();
        std::iter::once(navi)
            .chain(grid)
            .chain(sockets)
            .enumerate()
            .fold(Deck::default(), |d, (slot, id)| {
                d.replacing(cat, slot, id).unwrap()
            })
    })
}

fn check_captured_preview(cat: &Catalog, row: &Value) -> usize {
    let name = format!("{} seed {}", row["id"], row["seed"]);
    assert!(row.get("edit").is_none(), "{name}: modified opening");
    let decks = captured_decks(cat, row);
    let seed = u16::from_str_radix(row["seed"].as_str().unwrap(), 16).unwrap();
    let parse_field = |key: &str| {
        row.get(key).map(|value| {
            value
                .as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .filter(|&n| n <= 6)
                .unwrap_or_else(|| panic!("{name}: invalid {key} {value}"))
        })
    };
    let field = parse_field("field").unwrap_or(0);
    let mut battle = Battle::preview(cat, decks, seed, field).unwrap();
    let events = row["events"].as_array().unwrap();
    let start = battle.state();
    assert!(start.gauges.is_some(), "{name}: unsupported preview");
    let word = |s: saito_gp_battle::State| format!("{:04X}", s.word.unwrap());
    let defense = decks.map(|deck| cat.get(deck.slots()[0]).unwrap().defense);
    let mut hp_sp = Vec::new();
    for (side, deck) in decks.iter().enumerate() {
        for (slot, &id) in deck.slots().iter().enumerate() {
            let (hp, sp) = if id == 0 {
                (0, 0)
            } else {
                let chip = cat.get(id).unwrap();
                (chip.hp, chip.sp)
            };
            hp_sp.push(json!([record(side, slot), hp, sp]));
        }
    }
    assert_eq!(row["initial"]["hp_sp"], json!(hp_sp), "{name}");
    assert_eq!(row["initial"]["defense"], json!(defense), "{name}");
    assert_eq!(row["initial"]["gauge"], json!(start.gauges), "{name}");
    assert_eq!(row["initial"]["word"], word(start), "{name}");
    assert_eq!(row["initial"]["paths"], json!(start.paths), "{name}");
    let first = events.first().expect("missing opening selection");
    assert_eq!(first["kind"], "selection", "{name}");
    assert_eq!(first["turn"], start.turn, "{name}");
    assert_eq!(first["actor"], Value::Null, "{name}");
    assert_eq!(first["draws"], 0, "{name}");
    assert_eq!(first["word_before"], word(start), "{name}");
    assert_eq!(first["word_after"], word(start), "{name}");
    assert_eq!(first["paths"], json!(start.paths), "{name}");
    assert_eq!(first["navi_hp"], json!(start.health.navis), "{name}");
    assert_eq!(first["gauge_before"], json!(start.gauges), "{name}");
    assert_eq!(first["gauge_after"], json!(start.gauges), "{name}");
    for key in ["chip_hp", "chip_sp", "targets"] {
        assert_eq!(first[key], json!([]), "{name} {key}");
    }
    let mut verdict = None;
    for sample in &events[1..] {
        let context = format!("{name} frame {}", sample["frame"]);
        let before = battle.state();
        assert_eq!(sample["word_before"], word(before), "{context}");
        assert_eq!(sample["gauge_before"], json!(before.gauges), "{context}");
        let e = match sample.get("press") {
            Some(key) => {
                let slot = match key.as_str() {
                    Some("R") => Socket::R,
                    Some("L") => Socket::L,
                    _ => panic!("{context}: invalid input {key}"),
                };
                battle
                    .press(slot)
                    .unwrap_or_else(|err| panic!("{context}: {err:?}"))
            }
            None => battle
                .advance()
                .unwrap_or_else(|err| panic!("{context}: {err:?}")),
        };
        assert_eq!(e.before, before);
        assert_eq!(e.after, battle.state());
        let actor = match e.action {
            Action::Program(a, _) => Some(record(a.side as usize, a.slot)),
            Action::Navi { side, .. } => Some(record(side as usize, 0)),
            Action::Defense { .. } => None,
            Action::SlotIn { side, outcome, .. } => {
                assert_eq!(
                    side == Side::Left,
                    sample.get("press").is_some(),
                    "{context}"
                );
                let stage = match outcome {
                    SlotOutcome::Insert => "03000504",
                    SlotOutcome::Short => "03000501",
                    SlotOutcome::Unavailable => panic!("{context}: unavailable socket"),
                };
                assert_eq!(sample["stage"], stage, "{context}");
                None
            }
            Action::SlotAttack { side, slot, .. } => Some(record(side as usize, slot as usize)),
            Action::Selection => {
                assert_eq!(sample["kind"], "selection");
                // The recorder omits duplicate paths on reselection.
                if let Some(paths) = sample.get("paths") {
                    assert_eq!(*paths, json!(e.after.paths), "{context}");
                } else {
                    assert_eq!(e.after.paths, before.paths);
                }
                None
            }
            Action::Decision(decision) => {
                assert_eq!(sample["kind"], "settle", "{context}");
                assert_eq!(sample, events.last().unwrap());
                assert_eq!(e.after.turn, 10);
                if let Some(code) = row.get("result") {
                    let reason = match decision.reason {
                        DecisionReason::Destroyed(_) => 1,
                        DecisionReason::HpLost(_) => 2,
                        DecisionReason::Lottery => 3,
                    };
                    assert_eq!(
                        *code,
                        ((decision.winner as u8 + 1) << 4) | reason,
                        "{context}"
                    );
                }
                verdict = Some(decision);
                None
            }
            Action::Field => {
                assert_eq!(sample["kind"], "action", "{context}");
                assert!(
                    before.barriers.contains(&true)
                        || before.active_defense.iter().any(Option::is_some)
                        || matches!(before.stage, 1 | 3 | 6),
                    "{context}"
                );
                assert_eq!(e.after.barriers, [false; 2]);
                assert_eq!(e.after.active_defense, [None; 2]);
                None
            }
            Action::Restore => {
                assert_eq!(sample["kind"], "restore");
                None
            }
        };
        if actor.is_some() {
            let kind = if e.after.health.navis.contains(&0) {
                "settle"
            } else {
                "action"
            };
            assert_eq!(sample["kind"], kind, "{context}");
        }
        assert_eq!(sample["actor"], json!(actor), "{context}");
        assert_eq!(sample["turn"], e.after.turn, "{context}");
        assert_eq!(sample["draws"], e.draws, "{context}");
        assert_eq!(sample["word_after"], word(e.after), "{context}");
        assert_eq!(sample["navi_hp"], json!(e.after.health.navis), "{context}");
        assert_eq!(sample["gauge_after"], json!(e.after.gauges), "{context}");
        let (mut hp, sp) = record_changes(cat, &decks, e);
        for i in 0..2 {
            let old = before.health.navis[i];
            let new = e.after.health.navis[i];
            if old != new {
                hp.push(json!([record(i, 0), old, new]));
            }
        }
        hp.sort_by_key(|change| change[0].as_i64().unwrap());
        let targets: Vec<_> = hp
            .iter()
            .map(|change| {
                let index = change[0].as_i64().unwrap() + 1;
                [index / 12, index % 12]
            })
            .collect();
        assert_eq!(sample["targets"], json!(targets), "{context}");
        assert_eq!(sample["chip_hp"], json!(hp), "{context}");
        assert_eq!(sample["chip_sp"], json!(sp), "{context}");
    }
    let end = battle.state();
    if let Some(end_field) = parse_field("end_field") {
        assert_eq!(end.stage, end_field, "{name}: end_field");
    }
    let stop = match verdict {
        Some(decision) => Stop::Decided(decision),
        None if end.health.navis[0] == 0 => Stop::KnockedOut(Side::Left),
        None if end.health.navis[1] == 0 => Stop::KnockedOut(Side::Right),
        None => panic!("{name}: incomplete capture"),
    };
    assert_eq!(battle.advance(), Err(stop), "{name}");
    assert_eq!(battle.state(), end);
    events.len()
}

fn r20_samples() -> PathBuf {
    env::var_os("SAITO_EXEGP_R20")
        .map(PathBuf::from)
        .unwrap_or_else(sample_root)
}

#[test]
#[ignore = "local GP ROM and natural mGBA captures (defaults to R20 Navis)"]
fn compare_captured_previews() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let custom = env::var_os("SAITO_EXEGP_CAPTURE").map(PathBuf::from);
    let path = custom
        .clone()
        .unwrap_or_else(|| r20_samples().join("round20-navis/samples.json"));
    let data: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    if custom.is_some() {
        assert!(matches!(
            data["schema"].as_str(),
            Some("exegp-preview-1" | "exegp-preview-2")
        ));
        assert_eq!(data["rom"], "A89J");
        assert_eq!(data["field"], 0);
    }
    let runs = data["runs"].as_array().unwrap();
    assert!(!runs.is_empty());
    let mut names = std::collections::HashSet::new();
    let mut events = 0;
    for row in runs {
        let name = row["id"].as_str().unwrap();
        assert!(
            !name.is_empty() && names.insert(name),
            "invalid capture id {name}"
        );
        if data["schema"] == "exegp-preview-2" {
            let last = row["events"].as_array().unwrap().last().unwrap();
            assert_eq!(
                row.get("result").is_some(),
                last["actor"].is_null(),
                "{name}"
            );
        }
        events += check_captured_preview(&cat, row);
    }
    if custom.is_none() {
        assert_eq!((runs.len(), events), (26, 824));
    }
    println!("Matched {} battles, {events} records", runs.len());
}

#[test]
#[ignore = "local GP ROM and round20 swords"]
fn r20_swords() {
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let path = r20_samples().join("round20-swords/samples.json");
    let data: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let runs = data["runs"].as_array().unwrap();
    let mut total_events = 0;
    let mut count = (0, 0);
    for row in runs {
        total_events += row["events"].as_array().unwrap().len();
        if let Some(edit) = row.get("edit") {
            assert_eq!(edit["field"], "navi_hp");
        } else {
            count.0 += 1;
            count.1 += check_captured_preview(&cat, row);
        }
    }
    assert_eq!((runs.len(), total_events), (32, 709));
    assert_eq!(count, (20, 497));
}
