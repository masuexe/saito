mod common;

use exegp_compat::{
    Catalog, Deck,
    battle::{
        Error,
        Side::{Left, Right},
        sample::{BASELINE, START},
        turn::{
            Outcome::{Hit, Observed},
            Status::{Complete, KnockedOut, NeedsWord, Ready},
            Turn, TurnError,
        },
    },
};

fn catalog() -> Catalog {
    let mut rom = common::rom();
    for (chip, sp) in [(4, 180u16), (8, 160), (52, 160), (68, 100), (119, 130)] {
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
    let wait = NeedsWord { pair: 2 };
    assert_eq!(turn.status(), wait);
    assert_eq!(turn.settle(Hit), Err(TurnError::Unexpected(wait)));
    let saved = turn.clone();
    turn.supply_word(0x7ccd).unwrap();
    assert_eq!(turn.settle(Hit).unwrap().side, Right);
    assert_eq!(turn.settle(Hit).unwrap().side, Left);
    assert_eq!(turn.status(), NeedsWord { pair: 3 });
    turn.supply_word(0x0a7c).unwrap();
    assert_eq!(turn.settle(Hit).unwrap().slot, 6);
    assert_eq!(turn.settle(Hit).unwrap().slot, 7);
    assert_eq!(turn.status(), Complete);
    let mut other = saved;
    other.supply_word(0x0a7c).unwrap();
    assert_eq!(other.settle(Hit).unwrap().side, Left);
}

#[test]
fn unavailable_records_and_earlier_destruction_are_skipped() {
    let cat = catalog();
    let left = deck(&cat, &[(1, 1), (3, 52), (6, 68)]);
    let right = deck(&cat, &[(3, 52), (7, 8)]);
    let mut turn = Turn::new(&cat, [left, right], START, 0xe2ea).unwrap();
    assert_eq!(turn.status(), NeedsWord { pair: 2 });
    assert_eq!(
        turn.observe_chip(Right, 3, 101),
        Err(Error::InvalidChipHp(3))
    );
    turn.observe_chip(Right, 3, 0).unwrap();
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
    assert!(turn.settle(Observed(START)).is_err());
    assert_eq!(turn.hp(), [0, 450]);
}
