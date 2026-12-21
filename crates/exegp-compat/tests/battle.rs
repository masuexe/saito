mod common;

use exegp_compat::{
    Catalog, Deck, L, R,
    battle::{
        Battle, Error, Event,
        Side::{Left, Right},
        Source::{Chip, Slot},
    },
};

fn catalog(values: &[(usize, u16)]) -> Catalog {
    let mut data = common::rom();
    for &(id, ap) in values {
        let pos = 0x2a1ae0 + id * 16 + 4;
        data[pos..pos + 2].copy_from_slice(&ap.to_le_bytes());
    }
    Catalog::read(&data).unwrap()
}

#[test]
fn triple_needle_quantizes_each_hit_before_clamping() {
    // A89J measurements from ap-quantize-predict.md plus an overflow case.
    for (ap, damage) in [
        (33, 90),
        (47, 120),
        (63, 180),
        (77, 210),
        (88, 240),
        (96, 270),
        (104, 300),
        (118, 320),
        (u16::MAX, 320),
    ] {
        let cat = catalog(&[(52, ap)]);
        let mut battle = Battle::new(&cat, [None; 2], [500, 320]).unwrap();
        let event = battle.resolve(1, Left, Chip(52)).unwrap();
        assert_eq!(event.after, [500, 320 - damage], "AP {ap}");
        if damage == 320 {
            assert_eq!(
                battle.resolve(2, Right, Chip(119)),
                Err(Error::KnockedOut(Right))
            );
            assert_eq!(
                battle.resolve(2, Left, Chip(52)),
                Err(Error::KnockedOut(Right))
            );
        }
    }
}

#[test]
fn actor_selects_the_deck_and_duplicate_chips_keep_their_source() {
    let cat = catalog(&[(4, 35), (68, 69)]);
    let a = Deck::default()
        .replacing(&cat, 1, 4)
        .unwrap()
        .replacing(&cat, R, 4)
        .unwrap();
    let b = Deck::default()
        .replacing(&cat, 0, 239)
        .unwrap()
        .replacing(&cat, 1, 68)
        .unwrap();
    let mut battle = Battle::new(&cat, [Some(a), Some(b)], [500, 500]).unwrap();
    let mut copy = battle.clone();
    let actions = [
        (1, Left, Slot(1)),
        (2, Right, Slot(1)),
        (2, Left, Slot(R)),
        (3, Right, Slot(0)),
        (4, Left, Slot(0)),
    ];
    let run = |state: &mut Battle| {
        actions.map(|(frame, actor, source)| state.resolve(frame, actor, source).unwrap())
    };
    let events = run(&mut battle);
    assert_eq!(events, run(&mut copy));
    assert_eq!(
        events[2],
        Event {
            frame: 2,
            actor: Left,
            source: Slot(R),
            chip_id: 4,
            target: Right,
            before: [440, 470],
            after: [440, 440]
        }
    );
    assert_eq!(battle.hp(), [410, 390]);
}

#[test]
fn recover_uses_raw_ap_and_the_actors_own_ceiling() {
    let cat = catalog(&[(119, 37)]);
    let deck = Deck::default().replacing(&cat, L, 119).unwrap();
    let mut battle = Battle::new(&cat, [Some(deck), None], [500, u16::MAX]).unwrap();
    battle.observe(3, [460, 65530]).unwrap();
    let event = battle.resolve(4, Left, Slot(L)).unwrap();
    assert_eq!(event.target, Left);
    assert_eq!(event.after, [497, 65530]);
    assert_eq!(
        battle.resolve(5, Left, Slot(L)).unwrap().after,
        [500, 65530]
    );
    assert_eq!(
        battle.resolve(6, Right, Chip(119)).unwrap().after,
        [500, 65535]
    );
}

#[test]
fn rejected_actions_and_observations_leave_clock_and_hp_intact() {
    let cat = catalog(&[(200, 51), (4, 30)]);
    let decks = [Some(Deck::default()), None];
    assert!(matches!(
        Battle::new(&cat, decks, [500, 0]),
        Err(Error::InvalidHp(Right))
    ));
    let mut battle = Battle::new(&cat, decks, [500, 500]).unwrap();
    battle.observe(5, [410, 390]).unwrap();
    assert_eq!(battle.observe(4, [1, 1]), Err(Error::OutOfOrder));
    assert_eq!(battle.resolve(4, Right, Chip(4)), Err(Error::OutOfOrder));
    assert_eq!(battle.observe(9, [1, 501]), Err(Error::InvalidHp(Right)));
    assert_eq!(
        battle.resolve(9, Right, Slot(1)),
        Err(Error::MissingDeck(Right))
    );
    assert_eq!(
        battle.resolve(9, Left, Slot(12)),
        Err(Error::InvalidSlot(12))
    );
    assert_eq!(battle.resolve(9, Left, Slot(1)), Err(Error::EmptySlot(1)));
    assert_eq!(
        battle.resolve(9, Left, Slot(0)),
        Err(Error::UnverifiedAp {
            chip_id: 200,
            ap: 51
        })
    );
    for id in [0, 117, 118, 255] {
        assert_eq!(
            battle.resolve(9, Right, Chip(id)),
            Err(Error::UnsupportedChip(id))
        );
    }
    assert_eq!(battle.resolve(6, Right, Chip(4)).unwrap().after, [380, 390]);
}

#[test]
fn setup_preserves_empty_slots_and_both_slot_in_positions() {
    let cat = catalog(&[]);
    let deck = Deck::default()
        .replacing(&cat, 2, 31)
        .unwrap()
        .replacing(&cat, 4, 6)
        .unwrap()
        .replacing(&cat, 9, 4)
        .unwrap()
        .replacing(&cat, R, 4)
        .unwrap()
        .replacing(&cat, L, 9)
        .unwrap();
    assert_eq!(deck.battle_record_ids(), [0, 31, 0, 6, 0, 0, 0, 0, 4, 4, 9]);
    let swapped = deck.swapping(&cat, 2, 4).unwrap();
    assert_eq!(
        swapped.battle_record_ids(),
        [0, 6, 0, 31, 0, 0, 0, 0, 4, 4, 9]
    );
}

#[test]
fn swap_evidence_does_not_determine_rounding_for_modified_ap() {
    let cat = catalog(&[(6, 61), (31, 99)]);
    let mut battle = Battle::new(&cat, [None; 2], [500; 2]).unwrap();
    for (id, ap) in [(6, 61), (31, 99)] {
        assert_eq!(
            battle.resolve(1, Left, Chip(id)),
            Err(Error::UnverifiedAp { chip_id: id, ap })
        );
    }
    assert_eq!(battle.hp(), [500; 2]);
}

#[test]
fn snapshots_freeze_both_decks_and_replay_tied_frames() {
    use exegp_compat::battle::Input::*;
    let mut data = common::rom();
    let hp = 0x2a1ae0 + 4 * 16;
    data[hp..hp + 2].copy_from_slice(&40u16.to_le_bytes());
    let cat = Catalog::read(&data).unwrap();
    let deck = Deck::default()
        .replacing(&cat, 1, 4)
        .unwrap()
        .replacing(&cat, R, 4)
        .unwrap();
    let mut state = Battle::new(&cat, [Some(deck); 2], [320, 500]).unwrap();
    state.apply(8, Action(Left, Slot(1))).unwrap();
    let saved = state.clone();
    let run = |s: &mut Battle| {
        [
            (8, ObserveChip(Left, R, 12)),
            (8, NextTurn),
            (9, Action(Right, Slot(R))),
            (9, Observe([280, 450])),
            (10, Action(Left, Slot(R))),
        ]
        .map(|(frame, input)| s.apply(frame, input).unwrap())
    };
    let steps = run(&mut state);
    assert_eq!(state.hp(), [280, 420]);
    assert_eq!(state.turn(), 2);
    let slots = state.slots(Left).unwrap();
    assert_eq!((slots[0].hp, slots[1].hp, slots[R].hp), (280, 40, 12));
    assert_eq!((slots[1].last_turn, slots[R].last_turn), (Some(1), Some(2)));
    assert_eq!(state.slots(Right).unwrap()[0].hp, 420);
    assert_eq!(state.slots(Right).unwrap()[R].hp, 40);
    assert_eq!(saved.slots(Left).unwrap()[R].uses, 0);
    assert_eq!(
        (saved.hp(), saved.turn(), saved.frame()),
        ([320, 470], 1, 8)
    );
    let mut replay = saved;
    assert_eq!(run(&mut replay), steps);
    for side in [Left, Right] {
        assert_eq!(replay.slots(side), state.slots(side));
    }
}

#[test]
fn invalid_transitions_never_change_clock_or_revive_finished_encounters() {
    use exegp_compat::battle::Input::*;
    let cat = catalog(&[]);
    let deck = Deck::default().replacing(&cat, 1, 4).unwrap();
    let mut state = Battle::new(&cat, [Some(deck), None], [500, 30]).unwrap();
    state.apply(9, NextTurn).unwrap();
    for (input, error) in [
        (ObserveChip(Left, 1, u16::MAX), Error::InvalidChipHp(1)),
        (ObserveChip(Left, 0, 40), Error::InvalidChipHp(0)),
        (ObserveChip(Left, 2, 0), Error::EmptySlot(2)),
        (ObserveChip(Right, 1, 0), Error::MissingDeck(Right)),
    ] {
        assert_eq!(state.apply(20, input), Err(error));
    }
    assert_eq!(state.apply(8, NextTurn), Err(Error::OutOfOrder));
    assert_eq!((state.turn(), state.frame()), (2, 9));
    state.apply(10, Action(Left, Slot(1))).unwrap();
    for input in [
        NextTurn,
        Observe([500, 30]),
        ObserveChip(Left, 1, 0),
        Action(Right, Chip(119)),
    ] {
        assert_eq!(state.apply(11, input), Err(Error::KnockedOut(Right)));
    }
    assert_eq!((state.hp(), state.turn(), state.frame()), ([500, 0], 2, 10));
}

#[test]
fn sample_replays_every_suffix_from_its_own_snapshot() {
    use exegp_compat::battle::{Input, sample};
    assert_eq!(sample::turn_starts(), [0, 8, 17]);
    for variant in [sample::Variant::Baseline, sample::Variant::Swap] {
        let mut battle = variant.start(&catalog(&[])).unwrap();
        let mut snapshots = vec![];
        let mut events = vec![];
        for _ in 0..sample::STEPS {
            snapshots.push(battle.clone());
            events.push(variant.advance(&mut battle).unwrap().unwrap());
        }
        let remaining = if variant == sample::Variant::Swap {
            90
        } else {
            60
        };
        assert_eq!(
            (events[17].frame, events[17].after),
            (9068, [320, remaining])
        );
        assert_eq!(
            (events[18].frame, events[18].before),
            (9585, [320, remaining])
        );
        assert_eq!(battle.hp(), [320, 0]);
        assert_eq!(variant.advance(&mut battle), Ok(None));
        assert_eq!(
            events
                .iter()
                .filter(|s| matches!(s.input, Input::Action(..)))
                .count(),
            16
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| matches!(s.input, Input::Observe(..)))
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| s.input == Input::NextTurn)
                .map(|s| (s.turn, s.frame))
                .collect::<Vec<_>>(),
            [(2, 3825), (3, 8780)]
        );
        for (i, mut restored) in snapshots.into_iter().enumerate() {
            for &expected in &events[i..] {
                assert_eq!(variant.advance(&mut restored), Ok(Some(expected)));
            }
            assert_eq!(restored.slots(Left), battle.slots(Left));
            assert_eq!(restored.hp(), battle.hp());
        }
    }
}

#[test]
fn sample_stops_before_applying_a_divergent_action() {
    use exegp_compat::battle::sample;
    let mut battle = sample::Variant::Baseline
        .start(&catalog(&[(52, 30)]))
        .unwrap();
    sample::Variant::Baseline.advance(&mut battle).unwrap();
    sample::Variant::Baseline.advance(&mut battle).unwrap();
    assert_eq!(
        sample::Variant::Baseline.advance(&mut battle),
        Err(sample::Mismatch::Hp {
            frame: 1494,
            expected: [470, 410],
            actual: [470, 380]
        })
    );
    assert_eq!((battle.frame(), battle.hp()), (936, [470, 470]));
    assert_eq!(battle.slots(Left).unwrap()[3].uses, 0);
}

#[test]
fn observed_selections_are_distinct_from_actual_actions() {
    use exegp_compat::battle::{Input, Source::Record, sample};
    let mut battle = sample::Variant::Baseline.start(&catalog(&[])).unwrap();
    let mut right = vec![];
    let mut observations = vec![];
    while let Some(step) = sample::Variant::Baseline.advance(&mut battle).unwrap() {
        let selection = sample::selection(step.turn).unwrap();
        match step.input {
            Input::Action(Right, Record { index, chip_id }) if step.turn == 2 => {
                right.push((index, chip_id, selection.opponent_records.contains(&index)));
            }
            Input::Action(Left, Slot(index)) if index != 0 => {
                assert!(selection.player_slots.contains(&index));
            }
            Input::Observe(_) => observations.push(step.frame),
            _ => {}
        }
    }
    assert_eq!(
        right,
        [
            (13, 4, true),
            (15, 5, true),
            (11, 239, true),
            (21, 16, false)
        ]
    );
    assert_eq!(observations, [3136]);
    assert_eq!(
        sample::selection(2).unwrap().opponent_records,
        [11, 13, 15, 19]
    );
    assert_eq!(sample::selection(3).unwrap().player_slots, [2, 4, 8]);
    assert_eq!(sample::selection(4), None);
    let slots = battle.slots(Left).unwrap();
    for i in [1, 3, 6] {
        assert_eq!((slots[i].uses, slots[i].last_turn), (2, Some(2)));
    }
    assert_eq!(slots[8].uses, 0);
}

#[test]
fn opponent_record_probes_quantize_only_measured_ap_values() {
    for (id, ap, damage) in [
        (5u8, 39, 30),
        (5, 67, 60),
        (16, 19, 10),
        (16, 37, 30),
        (16, 58, 50),
        (239, 28, 20),
        (239, 57, 50),
    ] {
        let cat = catalog(&[(id.into(), ap)]);
        let mut battle = Battle::new(&cat, [None; 2], [500; 2]).unwrap();
        assert_eq!(
            battle.resolve(1, Right, Chip(id)).unwrap().after,
            [500 - damage, 500]
        );
    }
    for id in [5u8, 16, 239] {
        let cat = catalog(&[(id.into(), 33)]);
        let mut battle = Battle::new(&cat, [None; 2], [500; 2]).unwrap();
        assert_eq!(
            battle.resolve(1, Right, Chip(id)),
            Err(Error::UnverifiedAp {
                chip_id: id,
                ap: 33
            })
        );
    }
}
