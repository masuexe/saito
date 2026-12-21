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
    let run = |state: &mut Battle<'_>| {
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
