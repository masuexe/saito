mod common;

use exegp_compat::{
    Catalog, Deck,
    battle::{
        Error,
        Side::{Left, Right},
        initiative::Order,
        sample::{BASELINE, START},
        turn::{
            Impact,
            Outcome::{Hit, Observed},
            Status::{Complete, KnockedOut, NeedsWord, Ready},
            Turn, TurnError,
        },
    },
};

fn catalog() -> Catalog {
    let mut rom = common::rom();
    for (chip, sp) in [
        (4, 180u16),
        (31, 90),
        (30, 90),
        (7, 120),
        (8, 160),
        (52, 160),
        (68, 100),
        (119, 130),
    ] {
        let base = 0x2a1ae0 + chip * 16;
        rom[base..base + 2].copy_from_slice(&100u16.to_le_bytes());
        rom[base + 2..base + 4].copy_from_slice(&sp.to_le_bytes());
    }
    rom[0x2a1ae0 + 68 * 16 + 9] = 0x40;
    rom[0x2a1ae0 + 8 * 16 + 9] = 0x20;
    Catalog::read(&rom).unwrap()
}

fn deck(cat: &Catalog, cards: &[(usize, u8)]) -> Deck {
    cards.iter().fold(Deck::default(), |d, &(slot, id)| {
        d.replacing(cat, slot, id).unwrap()
    })
}

#[test]
fn first_five_confirmed_hits_follow_the_baseline_without_root_or_slot_in() {
    let cat = catalog();
    let left = deck(&cat, &[(1, 4), (3, 52), (6, 68), (10, 4)]);
    let right = deck(&cat, &[(1, 4), (3, 119), (11, 4)]);
    let mut turn = Turn::new(&cat, [left, right], START, 0xe2ea).unwrap();
    for ((side, slot, pair), (_, hp, _)) in [
        (Left, 1, 1),
        (Right, 1, 1),
        (Left, 3, 2),
        (Right, 3, 2),
        (Left, 6, 3),
    ]
    .into_iter()
    .zip(BASELINE)
    {
        let a = turn.settle(Hit).unwrap();
        assert_eq!((a.side, a.slot, a.pair), (side, slot, pair));
        assert_eq!(turn.hp(), hp);
    }
    assert_eq!(turn.status(), Complete);
    assert_eq!(turn.settle(Hit), Err(TurnError::Unexpected(Complete)));
}

#[test]
fn later_ties_are_independent_and_a_zero_delta_still_spends_the_attempt() {
    let cat = catalog();
    let mirror = deck(&cat, &[(1, 4), (3, 4), (6, 4), (7, 4)]);
    let mut turn = Turn::new(&cat, [mirror; 2], START, 0x0093).unwrap();
    assert!(turn.supply_word(0x7ccd).is_err());
    assert_eq!(turn.settle(Observed(START)).unwrap().side, Right);
    assert_eq!(turn.settle(Hit).unwrap().side, Left);
    assert_eq!(turn.hp(), [500, 470]);
    assert_eq!(turn.word(), Some(0xfd5e));
    assert_eq!(turn.settle(Hit).unwrap().side, Right);
    assert_eq!(turn.settle(Hit).unwrap().side, Left);
    assert_eq!(turn.word(), Some(0xf1ff));
    assert_eq!(turn.settle(Hit).unwrap().slot, 7);
    assert_eq!(turn.settle(Hit).unwrap().slot, 6);
    assert_eq!(turn.status(), Complete);
}

#[test]
fn variable_and_unmeasured_effects_require_resync_before_a_later_tie() {
    let cat = catalog();
    for chip in [7, 30, 31] {
        let mirror = deck(&cat, &[(1, chip), (3, 4), (6, 4), (7, 4)]);
        let mut turn = Turn::new(&cat, [mirror; 2], START, 0xe2ea).unwrap();
        assert_eq!(turn.forecast()[1].word, None);
        turn.settle(Observed(START)).unwrap();
        assert_eq!(turn.word(), None);
        turn.settle(Observed(START)).unwrap();
        let wait = NeedsWord { pair: 2 };
        assert_eq!(turn.status(), wait);
        assert_eq!(turn.settle(Hit), Err(TurnError::Unexpected(wait)));
        let saved = turn.clone();
        turn.supply_word(0x7ccd).unwrap();
        assert_eq!(turn.settle(Hit).unwrap().side, Right);
        assert_eq!(turn.settle(Hit).unwrap().side, Left);
        assert_eq!(turn.word(), Some(0x1534));
        assert_eq!(turn.settle(Hit).unwrap().slot, 6);
        let mut other = saved;
        other.supply_word(0x0a7c).unwrap();
        assert_eq!(other.settle(Hit).unwrap().side, Left);
    }
}

#[test]
fn opponent_chip_68_uses_an_extra_draw_and_flips_the_next_tie() {
    let cat = catalog();
    let mirror = deck(&cat, &[(1, 68), (3, 52), (6, 52), (7, 52)]);
    let mut turn = Turn::new(&cat, [mirror; 2], START, 0xe2ea).unwrap();
    let forecast = turn.forecast();
    assert_eq!(
        forecast.map(|p| p.word),
        [Some(0xb957), Some(0xe533), Some(0xe82d)]
    );
    for (side, slot, word) in [
        (Left, 1, 0xceb8),
        (Right, 1, 0xe533),
        (Left, 3, 0x1534),
        (Right, 3, 0xe82d),
        (Left, 6, 0x609e),
        (Right, 7, 0xfaa6),
    ] {
        let a = turn.settle(Hit).unwrap();
        assert_eq!((a.side, a.slot), (side, slot));
        assert_eq!(turn.word(), Some(word));
    }
}

#[test]
fn unavailable_records_and_earlier_destruction_are_skipped() {
    let cat = catalog();
    let left = deck(&cat, &[(1, 1), (3, 52), (6, 68)]);
    let right = deck(&cat, &[(3, 52), (7, 8)]);
    let mut turn = Turn::new(&cat, [left, right], START, 0xe2ea).unwrap();
    assert_eq!(turn.forecast()[1].word, Some(0xb957));
    assert!(matches!(turn.status(),Ready(a) if a.side==Left && a.pair==2));
    assert_eq!(
        turn.observe_chip(Right, 3, 101),
        Err(Error::InvalidChipHp(3))
    );
    turn.observe_chip(Right, 3, 0).unwrap();
    assert_eq!(turn.word(), None);
    assert_eq!(turn.settle(Hit).unwrap().slot, 3);
    assert_eq!(turn.settle(Hit).unwrap().slot, 6);
    turn.observe_chip(Right, 3, 100).unwrap();
    let Ready(current) = turn.status() else {
        panic!()
    };
    assert_eq!((current.side, current.slot), (Right, 7));
    turn.observe_chip(Right, 7, 0).unwrap();
    assert_eq!(turn.status(), Complete);
}

#[test]
fn unsupported_hit_and_invalid_observation_do_not_advance_and_ko_stops_play() {
    let cat = catalog();
    let left = deck(&cat, &[(1, 8), (3, 52)]);
    let right = deck(&cat, &[(1, 4)]);
    let mut turn = Turn::new(&cat, [left, right], START, 0xe2ea).unwrap();
    let Ready(first) = turn.status() else {
        panic!()
    };
    assert_eq!((first.side, first.chip), (Left, 8));
    assert_eq!(
        turn.settle(Hit),
        Err(TurnError::Battle(Error::UnsupportedChip(8)))
    );
    assert_eq!(
        turn.settle(Observed([420, 501])),
        Err(TurnError::Battle(Error::InvalidHp(Right)))
    );
    assert_eq!(turn.status(), Ready(first));
    assert_eq!(turn.hp(), START);
    turn.settle(Observed([15, 450])).unwrap();
    turn.settle(Hit).unwrap();
    assert_eq!(turn.status(), KnockedOut(Left));
    assert_eq!(turn.word(), None);
    assert!(turn.settle(Observed(START)).is_err());
    assert_eq!(turn.hp(), [0, 450]);
}

fn route(chip: u8, seed: u16) -> Turn {
    let mut rom = common::rom();
    for (id, hp, sp, ap, element, accuracy) in [
        (4, 40u16, 180u16, 30u16, 0, 112),
        (30, 130, 90, 90, 2, 69),
        (31, 130, 90, 90, 4, 68),
        (68, 120, 100, 60, 4, 85),
        (119, 80, 130, 50, 0, 100),
    ] {
        let base = 0x2a1ae0 + id * 16;
        for (i, v) in [hp, sp, ap].into_iter().enumerate() {
            rom[base + i * 2..base + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
        rom[base + 9] = element << 4;
        rom[base + 12] = accuracy;
    }
    let cat = Catalog::read(&rom).unwrap();
    let left = deck(&cat, &[(1, chip), (3, 4), (6, 68)]);
    let right = deck(&cat, &[(1, 4), (3, 119)]);
    Turn::new(&cat, [left, right], START, seed).unwrap()
}

#[test]
fn predicted_miss_and_empty_hit_spend_different_draws_without_chip_damage() {
    let miss = route(31, 0xe4db).predict().unwrap();
    assert_eq!(
        (miss.draws, miss.impact, miss.next.hp()),
        (2, Impact::Miss, START)
    );
    let mut turn = route(31, 0xe2ea);
    let hit = turn.predict().unwrap();
    assert_eq!(
        hit.impact,
        Impact::Hit {
            slot: 7,
            before: 0,
            after: 0
        }
    );
    assert_eq!(
        (hit.draws, hit.next.hp(), hit.next.word()),
        (3, [500, 410], Some(0x7ccd))
    );
    assert_eq!(turn.hp(), START);
    assert_eq!(turn.word(), Some(0xb957));
    // Confirming HP by hand need not agree with the predicted hit.
    turn.settle(Observed(START)).unwrap();
    assert_eq!(turn.word(), None);
    assert!(turn.predict().is_none());
}

#[test]
fn prediction_deletes_a_later_record_and_preserves_spent_targets() {
    for chip in [30, 31] {
        let turn = route(chip, 0x0293);
        assert_eq!(turn.forecast()[1].order, Order::Only(Left));
        let hit = turn.predict().unwrap();
        assert_eq!(turn.chip_hp(Right, 3), Some(80));
        assert_eq!(hit.next.chip_hp(Right, 3), Some(0));
        let response = hit.next.predict().unwrap();
        assert_eq!(response.action.side, Right);
        let second = response.next.predict().unwrap();
        assert_eq!(
            second.impact,
            Impact::Hit {
                slot: 1,
                before: 40,
                after: 10
            }
        );
        let third = second.next.predict().unwrap();
        assert_eq!(third.action.pair, 3);
        assert_eq!(third.next.status(), Complete);
        assert_eq!(third.next.hp(), [470, 320]);
    }
}

#[test]
fn unsupported_catalog_and_lethal_outcomes_require_confirmation() {
    let cat = catalog();
    let d = deck(&cat, &[(1, 31)]);
    assert!(
        Turn::new(&cat, [d, d], START, 0xe2ea)
            .unwrap()
            .predict()
            .is_none()
    );
    let mut turn = route(30, 0xe2ea);
    turn.settle(Observed([30, 410])).unwrap();
    assert!(turn.predict().is_none());
    let mut turn = route(4, 0xe2ea);
    turn.settle(Observed([30, 470])).unwrap();
    assert!(turn.word().is_some());
    assert!(turn.predict().is_none());
    assert_eq!(turn.hp(), [30, 470]);
    turn.settle(Hit).unwrap();
    assert_eq!(turn.status(), KnockedOut(Left));
}

#[test]
#[ignore = "requires local A89J and the rockmanexe-reverse round 8 corpus"]
fn measured_round8_actions_from_opening_inputs_only() {
    use std::{
        env, fs,
        path::{Path, PathBuf},
    };
    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let kb = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let data: serde_json::Value = serde_json::from_slice(
        &fs::read(kb.join("docs/exegp/samples/round8/samples.json")).unwrap(),
    )
    .unwrap();
    let hex = |x: &serde_json::Value| {
        u16::from_str_radix(x.as_str().unwrap().trim_start_matches("0x"), 16).unwrap()
    };
    let mut checked = 0;
    for s in data["continuous_scenarios"].as_array().unwrap() {
        let name = s["id"].as_str().unwrap();
        // A and T3 use variable-draw chips. C2 places a Navi in a program slot.
        if matches!(name, "R8-C-BUILD-A" | "R8-C-BASELINE-T3" | "R8-C-C2") {
            continue;
        }
        let opening = &s["opening"];
        let mut decks = [Deck::default(); 2];
        for (n, r) in opening["opening_records"].as_object().unwrap() {
            let record = n.parse::<usize>().unwrap();
            if record == 11 || r["hp"] == 0 {
                continue;
            }
            let (side, slot) = if record < 11 {
                (0, record + 1)
            } else {
                (1, record - 11)
            };
            let chip = r["chip"].as_u64().unwrap().try_into().unwrap();
            decks[side] = decks[side].replacing(&cat, slot, chip).unwrap();
        }
        let mut turn = Turn::new(&cat, decks, START, hex(&opening["pre_selection_word"])).unwrap();
        let forecast = turn.forecast();
        for event in s["observed_pair_actions"].as_array().unwrap() {
            let before = turn.word();
            // Only the order and words are under test. No HP trace is supplied.
            let a = turn.settle(Observed(START)).unwrap();
            let record = if a.side == Left {
                a.slot - 1
            } else {
                11 + a.slot
            };
            assert_eq!(event["record"], record, "{name}");
            assert_eq!(before, Some(hex(&event["live_from"])), "{name}");
            assert_eq!(turn.word(), Some(hex(&event["live_to"])), "{name}");
            if a.tied {
                assert_eq!(forecast[a.pair - 1].word, before);
            }
            checked += 1;
        }
        assert_eq!(turn.status(), Complete, "{name}");
    }
    assert_eq!(checked, 25);
}

#[test]
#[ignore = "requires local A89J and the rockmanexe-reverse round 9 corpus"]
fn round9_continuous_predictions_use_only_the_opening_decks_and_seed() {
    use exegp_compat::battle::selection::slot_paths;
    use std::{env, fs, path::PathBuf};

    let cat = Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
    let kb = env::var_os("ROCKMANEXE_REVERSE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../rockmanexe-reverse")
        });
    let data: serde_json::Value = serde_json::from_slice(
        &fs::read(kb.join("docs/exegp/samples/round9/samples.json")).unwrap(),
    )
    .unwrap();
    let mut counts = [0usize; 2];
    let mut trials = 0;
    for (batch, observed) in [("freeze", "observed"), ("extra", "extra-observed")] {
        for (index, row) in data[batch].as_array().unwrap().iter().enumerate() {
            let inputs = &row["inputs"];
            let Some(seed) = inputs["seed"].as_u64() else {
                continue;
            };
            let seed = u16::try_from(seed).unwrap();
            let paths = slot_paths(seed);
            let decks = std::array::from_fn(|i| {
                let mut deck = Deck::default();
                for (j, slot) in paths[i].into_iter().enumerate() {
                    let chip = inputs["records"][i][j][0]
                        .as_u64()
                        .unwrap()
                        .try_into()
                        .unwrap();
                    deck = deck.replacing(&cat, slot, chip).unwrap();
                }
                deck
            });
            let mut turn = Turn::new(&cat, decks, START, seed).unwrap();
            let forecast = turn.forecast();
            let mut last_pair = 0;
            let mut events = vec![];
            let record = |side, slot| if side == Left { slot - 1 } else { slot + 11 };
            while let Ready(a) = turn.status() {
                if a.pair != last_pair {
                    let f = forecast[a.pair - 1];
                    assert_eq!(turn.word(), f.word);
                    assert!(
                        matches!(f.order, Order::First(side,_) | Order::Only(side) if side == a.side)
                    );
                    last_pair = a.pair;
                }
                let p = turn.predict().unwrap();
                assert_eq!(p.action, a);
                let mut changes = vec![];
                for (side, slots) in [Left, Right].into_iter().zip(paths) {
                    for slot in slots {
                        let before = turn.chip_hp(side, slot).unwrap();
                        let after = p.next.chip_hp(side, slot).unwrap();
                        if before != after {
                            assert!(changes.is_empty());
                            changes =
                                vec![record(side, slot), usize::from(before), usize::from(after)];
                        }
                    }
                }
                turn = p.next;
                let [l, r] = turn.hp();
                events.push(serde_json::json!([
                    record(a.side, a.slot),
                    p.draws,
                    turn.word().unwrap(),
                    l,
                    r,
                    changes
                ]));
                counts[a.side as usize] += 1;
                assert!(events.len() <= 6);
            }
            assert_eq!(turn.status(), Complete);
            assert_eq!(
                serde_json::Value::Array(events),
                data[observed][index]["events"],
                "{}",
                row["name"]
            );
            trials += 1;
        }
    }
    assert_eq!((trials, counts), (20, [60, 36]));
}
