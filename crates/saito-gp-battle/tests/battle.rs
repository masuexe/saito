use saito_gp_battle::{
    Action, Battle, Catalog, Decision, DecisionReason, Deck, Error, Health, Impact, NaviOutcome,
    PredictionError, Side, SlotOutcome, Socket, Stop, TurnError,
};

fn decks() -> [Deck; 2] {
    [
        include_str!("../examples/r12/left.toml"),
        include_str!("../examples/r12/right.toml"),
    ]
    .map(|text| toml::from_str(text).unwrap())
}

// Minimal synthetic A89J catalog for CI. No graphics, save or ROM required.
fn catalog(right_hp: u16) -> Catalog {
    catalog_with_cannon(right_hp, 60)
}

fn catalog_with_cannon(right_hp: u16, cannon_ap: u16) -> Catalog {
    let mut rom = vec![0; 0x800000];
    rom[0xac..0xb0].copy_from_slice(b"A89J");
    for id in 0..249 {
        let addr = 0x2a6248 + 4 * id;
        rom[addr..addr + 4].copy_from_slice(&0x08140000u32.to_le_bytes());
    }
    rom[0x140000..0x140004].copy_from_slice(&[11, 0, 1, 0x80]);
    for (id, hp, sp, ap, effect, accuracy, defense) in [
        (200, 500, 30, 50, 0x10, 97, 89),
        (201, 400, 20, 50, 0x08, 79, 95),
        (202, 500, 30, 50, 0x10, 97, 89), // Same stats as 200, unverified ID.
        (203, 550, 40, 60, 0x35, 88, 93),
        (239, right_hp, 50, 30, 0, 70, 75),
        (1, 60, 150, cannon_ap, 0, 85, 0),
        (2, 90, 140, 80, 0, 81, 0),
        (3, 150, 110, 120, 0, 73, 0),
        (4, 40, 180, 30, 0x10, 112, 0),
        (5, 70, 100, 50, 0x10, 115, 0),
        (6, 90, 90, 60, 0x10, 120, 0),
        (7, 150, 80, 70, 0x10, 130, 0),
        (8, 40, 160, 20, 0x2010, 112, 0),
        (9, 60, 90, 30, 0x2010, 115, 0),
        (36, 150, 30, 30, 0x32, 70, 0),
        (37, 60, 10, 10, 0x33, 61, 0),
        (38, 160, 20, 0, 0x34, 70, 0),
        (85, 100, 20, 120, 0x805, 75, 0),
        (16, 120, 40, 10, 0x20, 89, 0),
        (17, 220, 50, 20, 0x20, 88, 0),
        (18, 250, 40, 30, 0x20, 87, 0),
        (19, 300, 50, 40, 0x20, 86, 0),
        (23, 40, 110, 70, 0x31, 65, 0),
        (24, 80, 100, 80, 0x31, 72, 0),
        (25, 70, 110, 90, 0x31, 72, 0),
        (30, 130, 90, 90, 0x2030, 69, 0),
        (184, 10, 60, 0, 0xe1, 100, 0),
        (31, 130, 90, 90, 0x4030, 68, 0),
        (52, 120, 160, 20, 10, 89, 0),
        (68, 120, 100, 60, 0x4010, 85, 0),
        (119, 80, 130, 50, 0xd0, 100, 0),
        (12, 40, 150, 20, 0x1010, 112, 0),
        (20, 120, 60, 20, 0x3020, 91, 0),
        (26, 110, 100, 80, 0x1030, 79, 0),
        (29, 130, 90, 90, 0x1030, 69, 0),
        (32, 80, 130, 70, 0x30, 75, 0),
        (33, 60, 100, 10, 0x36, 75, 0),
        // Nonempty socket probes, one without HP, one without SP.
        (34, 0, 40, 10, 0x20, 89, 0),
        (35, 120, 0, 10, 0x20, 89, 0),
        (51, 70, 150, 20, 0x9, 89, 0),
        (53, 140, 170, 20, 0xb, 89, 0),
        (77, 120, 50, 50, 0xa, 78, 0),
        (98, 180, 120, 10, 0x2020, 82, 0),
        (120, 80, 120, 80, 0xd0, 100, 0),
        (124, 20, 60, 300, 0xd0, 100, 0),
        (145, 120, 200, 0, 0x283, 100, 0),
        (208, 500, 30, 60, 0x2040, 85, 96),
        (209, 500, 40, 60, 0x1041, 84, 77),
        (210, 450, 160, 20, 0x4021, 82, 88),
        (211, 600, 10, 80, 0x3040, 82, 73),
        (188, 10, 60, 0, 0xe6, 100, 0),
    ] {
        let base = 0x2a1ae0 + id * 16;
        for (i, value) in [hp, sp, ap, 10, effect].into_iter().enumerate() {
            let offset = base + 2 * i;
            rom[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        }
        rom[base + 12] = accuracy;
        rom[base + 13] = defense;
    }
    Catalog::read(&rom).unwrap()
}

const OBSERVED: Health = Health {
    navis: [440, 350],
    programs: [[10, 130, 90], [0; 3]],
};

fn r12(cat: &Catalog) {
    let mut battle = Battle::new(cat, decks(), 0xe2ea, 0).unwrap();
    assert_eq!(battle.paths(), [[1, 3, 6], [1, 3, 7]]);
    assert_eq!(battle.state().word, Some(0xb957));
    assert!(battle.field_after_navis(OBSERVED).is_err());
    let first = battle.step().unwrap();
    assert_eq!(first.action.side, Side::Right);
    assert_eq!(
        first.impact,
        Impact::Hit {
            slot: 6,
            before: 120,
            after: 90
        }
    );
    assert_eq!(battle.step().unwrap().impact, Impact::Field(6));
    let checkpoint = battle.clone();
    let rest = |b: &mut Battle| std::array::from_fn::<_, 3, _>(|_| b.step().unwrap());
    let events = rest(&mut battle);
    assert_eq!(events.map(|e| e.action.chip), [31, 119, 68]);
    assert_eq!(events.map(|e| e.draws), [3, 1, 1]);
    assert_eq!(
        events.map(|e| e.after.health.navis),
        [[470, 410], [470, 460], [470, 400]]
    );
    assert_eq!(battle.state().health.programs, [[10, 130, 90], [0, 20, 0]]);
    assert_eq!(battle.step(), Err(Stop::NaviActions));
    let tick = battle.field_after_navis(OBSERVED).unwrap();
    assert_eq!(tick.observed_after_navis, OBSERVED);
    assert_eq!(tick.after.health.navis, [420, 330]);
    assert_eq!(tick.after.health.programs, [[0, 110, 70], [0; 3]]);
    assert_eq!(tick.after.word, None);
    assert_eq!(battle.step(), Err(Stop::FieldSettled));
    assert!(battle.field_after_navis(OBSERVED).is_err());
    assert_eq!(battle.state(), tick.after);

    battle = checkpoint;
    assert_eq!(rest(&mut battle), events);
    assert_eq!(battle.field_after_navis(OBSERVED).unwrap(), tick);
}

#[test]
fn poison_route_replays_from_mid_pair_phase() {
    r12(&catalog(500));
}

#[test]
fn rejected_observation_preserves_every_slot_and_can_be_retried() {
    let mut battle = Battle::new(&catalog(500), decks(), 0xe2ea, 0).unwrap();
    while battle.step().is_ok() {}
    let before = battle.state();
    let mut bad = OBSERVED;
    bad.programs[0][0] = 0;
    bad.programs[1][2] = 1;
    assert_eq!(
        battle.field_after_navis(bad),
        Err(TurnError::Battle(Error::InvalidChipHp(7)))
    );
    for hp in [[0, 350], [440, 501]] {
        let bad = Health {
            navis: hp,
            ..OBSERVED
        };
        assert!(battle.field_after_navis(bad).is_err());
        assert_eq!(battle.state(), before);
    }
    battle.field_after_navis(OBSERVED).unwrap();
}

#[test]
fn unverified_attempts_do_not_consume_slots_or_rng() {
    let cat = catalog(500);
    let [left, right] = decks();
    let unknown = left.replacing(&cat, 1, 33).unwrap();
    let lethal = left.replacing(&cat, 1, 4).unwrap();
    for (cat, decks, reason) in [
        (
            cat.clone(),
            [unknown, right],
            PredictionError::Battle(Error::UnsupportedChip(33)),
        ),
        (
            catalog(30),
            [lethal, right],
            PredictionError::LethalHit(Side::Right),
        ),
    ] {
        let mut battle = Battle::new(&cat, decks, 0xe2ea, 0).unwrap();
        if decks[0] == unknown {
            battle.step().unwrap();
        }
        let before = battle.state();
        let stopped = battle.step().unwrap_err();
        assert!(
            matches!(stopped, Stop::Unverified { action, reason: r } if r == reason && action.side == Side::Left)
        );
        assert_eq!(battle.step(), Err(stopped));
        assert_eq!(battle.state(), before);
        assert!(battle.field_after_navis(OBSERVED).is_err());
    }
}

#[test]
fn empty_paths_and_invalid_setup() {
    let cat = catalog(500);
    assert_eq!(
        Battle::new(&cat, decks(), 0, 7).unwrap_err(),
        Error::UnsupportedStage(7)
    );
    let mut battle = Battle::new(&cat, [Deck::default(); 2], 0, 0).unwrap();
    assert_eq!(battle.step(), Err(Stop::NaviActions));
    assert_eq!(battle.state().health.navis, [500; 2]);
}

#[test]
#[ignore = "requires local A89J"]
fn a89j_poison_route() {
    let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
    r12(&Catalog::read(&rom).unwrap());
}

#[test]
fn native_turns_carry_damage_and_restore_sp() {
    let cat = catalog(500);
    let decks = saito_gp_battle::poison_decks(&cat).unwrap();
    let mut battle = Battle::new(&cat, decks, 0xe2ea, 0).unwrap();
    for _ in 0..5 {
        battle.step().unwrap();
    }
    let checkpoint = battle.clone();
    let replay = |b: &mut Battle| std::array::from_fn::<_, 12, _>(|_| b.advance().unwrap());
    let events = replay(&mut battle);
    assert_eq!(events, replay(&mut checkpoint.clone()));
    assert_eq!(
        events.map(|e| e.draws),
        [4, 3, 1, 0, 8, 3, 1, 4, 3, 1, 0, 8]
    );
    assert_eq!(events[1].after.health, OBSERVED);
    assert_eq!(events[2].after.health.programs, [[0, 110, 70], [0; 3]]);
    assert!(events[2].after.spent[0][1]);
    assert_eq!(events[3].after.spent, [[false; 12]; 2]);
    assert_eq!(events[4].after.health.programs, [[0, 110, 40], [0, 70, 0]]);
    assert_eq!(events[4].after.word, Some(0x2f8f));
    assert_eq!(
        events[7].action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Miss
        }
    );
    assert!(events[7].after.spent[1][0]);
    assert_eq!(events[9].after.health.programs, [[0, 90, 0], [0; 3]]);
    let end = battle.state();
    assert_eq!(
        (end.turn, end.word, end.health.navis),
        (3, Some(0x1da5), [350, 170])
    );
    assert_eq!(end.paths, [[2, 5, 9], [2, 5, 8]]);
    assert_eq!(battle.advance(), Err(Stop::SelectionLimit));
    assert_eq!(battle.step(), Err(Stop::SelectionLimit));
    assert!(battle.field_after_navis(OBSERVED).is_err());
    assert_eq!(battle.state(), end);
}

#[test]
fn edited_inputs_do_not_inherit_navi_scheduling() {
    let cat = catalog(500);
    let [left, right] = saito_gp_battle::poison_decks(&cat).unwrap();
    for (catalog, decks, stage) in [
        (cat.clone(), [left.replacing(&cat, 9, 0).unwrap(), right], 0),
        (cat.clone(), [left, right], 1),
        (catalog(501), [left, right], 0),
    ] {
        let mut battle = Battle::new(&catalog, decks, 0xe2ea, stage).unwrap();
        for _ in 0..5 {
            battle.advance().unwrap();
        }
        let before = battle.state();
        assert_eq!(battle.advance(), Err(Stop::NaviActions));
        assert_eq!(battle.state(), before);
    }
}

// A89J controlled program captures, notes/neutral-programs.md. Only the
// visible sockets, opening word and field are inputs to these runs.
fn programs(cat: &Catalog, left: [u8; 3], right: [u8; 3], stage: u8) -> Battle {
    let build = |slots: [usize; 3], ids: [u8; 3]| {
        slots
            .into_iter()
            .zip(ids)
            .fold(Deck::default(), |d, (slot, id)| {
                d.replacing(cat, slot, id).unwrap()
            })
    };
    Battle::new(
        cat,
        [build([1, 3, 6], left), build([1, 3, 7], right)],
        0xe2ea,
        stage,
    )
    .unwrap()
}

fn mirror_route(cat: &Catalog) {
    let mut deck = Deck::default();
    for (slot, id) in [(1, 1), (3, 7), (6, 19), (7, 23)] {
        deck = deck.replacing(cat, slot, id).unwrap();
    }
    let mut battle = Battle::new(cat, [deck; 2], 0xe2ea, 0).unwrap();
    let events = std::array::from_fn::<_, 5, _>(|_| battle.step().unwrap());
    assert_eq!(events.map(|e| e.action.chip), [1, 1, 7, 7, 19]);
    assert_eq!(events.map(|e| e.draws), [3, 2, 2, 1, 2]);
    assert_eq!(
        events.map(|e| e.after.word.unwrap()),
        [0x7ccd, 0xe33d, 0xe82d, 0xc54c, 0xfaa6]
    );
    assert_eq!(
        events.map(|e| e.after.health.navis),
        [[500, 440], [440, 440], [370, 440], [370, 370], [370, 330]]
    );
    assert_eq!(events[0].impact, Impact::NaviOnly);
    assert_eq!(
        events[1].after.health.programs,
        [[60, 150, 300], [60, 150, 40]]
    );
    assert_eq!(
        events[2].impact,
        Impact::Hit {
            slot: 6,
            before: 300,
            after: 230
        }
    );
    assert_eq!(
        events[3].impact,
        Impact::Hit {
            slot: 7,
            before: 40,
            after: 0
        }
    );
    assert_eq!(
        events[4].impact,
        Impact::All {
            affected: 2,
            destroyed: 0
        }
    );
    assert_eq!(
        battle.state().health.programs,
        [[60, 150, 230], [20, 110, 0]]
    );
    assert!(!battle.state().spent[1][7]);
    assert_eq!(battle.advance(), Err(Stop::NaviActions));
}

#[test]
fn mirror_destroys_sword_before_it_can_act_then_hits_spent_slots() {
    mirror_route(&catalog(500));
}

#[test]
fn neutral_weapons_preserve_target_draws_and_miss_order() {
    let cat = catalog(500);
    let mut battle = programs(&cat, [23, 18, 6], [24, 2, 17], 0);
    let first = battle.step().unwrap();
    assert_eq!(
        (first.draws, first.impact),
        (
            3,
            Impact::Hit {
                slot: 7,
                before: 220,
                after: 150
            }
        )
    );
    let second = battle.step().unwrap();
    assert_eq!(
        (second.draws, second.impact),
        (
            3,
            Impact::Hit {
                slot: 3,
                before: 250,
                after: 170
            }
        )
    );
    let third = battle.step().unwrap();
    assert_eq!((third.action.chip, third.impact), (2, Impact::NaviOnly));
    assert_eq!(
        battle.step().unwrap().impact,
        Impact::All {
            affected: 3,
            destroyed: 0
        }
    );
    assert_eq!(
        battle.step().unwrap().after.health.programs,
        [[40, 170, 90], [50, 60, 60]]
    );
    assert_eq!(battle.state().word, Some(0x22a9));
    let last = battle.step().unwrap();
    assert_eq!(last.after.word, Some(0x19bb));
    assert_eq!(
        last.after.health,
        Health {
            navis: [320, 340],
            programs: [[20, 150, 70], [50, 60, 60]]
        }
    );
    assert_eq!(battle.advance(), Err(Stop::NaviActions));

    let mut ice = programs(&cat, [3, 25, 17], [16, 6, 1], 2);
    let steps = std::array::from_fn::<_, 6, _>(|_| ice.step().unwrap());
    assert_eq!(
        steps.map(|e| e.after.word.unwrap()),
        [0xceb8, 0xe533, 0x1534, 0xe82d, 0x609e, 0x22a9]
    );
    assert_eq!(steps[2].impact, Impact::Miss);
    assert_eq!(steps[4].impact, Impact::Miss);
    assert_eq!(
        ice.state().health,
        Health {
            navis: [430, 360],
            programs: [[140, 60, 150], [100, 70, 40]]
        }
    );
    assert_eq!(ice.advance(), Err(Stop::NaviActions));
}

#[test]
fn missing_program_targets_still_allow_navi_damage() {
    for (id, loss) in [(4, 30), (5, 50), (7, 70), (68, 60)] {
        let e = programs(&catalog(500), [id, 0, 0], [0; 3], 0)
            .step()
            .unwrap();
        assert_eq!(e.impact, Impact::NaviOnly);
        assert_eq!(e.after.health.navis, [500, 500 - loss]);
    }
    let mut empty = programs(&catalog(500), [23, 0, 0], [0; 3], 0);
    let e = empty.step().unwrap();
    assert_eq!(
        e.impact,
        Impact::Hit {
            slot: 7,
            before: 0,
            after: 0
        }
    );
    assert_eq!(e.draws, 3);
    let blocked = programs(&catalog(500), [23, 0, 0], [0; 3], 5)
        .step()
        .unwrap();
    assert_eq!((blocked.impact, blocked.draws), (Impact::Blocked, 1));
    let bomb = programs(&catalog(500), [19, 0, 0], [0, 4, 0], 0)
        .step()
        .unwrap();
    assert_eq!(
        bomb.impact,
        Impact::All {
            affected: 1,
            destroyed: 1
        }
    );
    assert_eq!(bomb.after.health.programs[1], [0; 3]);
}

#[test]
#[ignore = "local A89J"]
fn a89j_mirror_matches_controlled_capture() {
    let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
    mirror_route(&Catalog::read(&rom).unwrap());
    elemental_routes(&Catalog::read(&rom).unwrap());
}

// Two full paths from notes/elemental-programs.md, with no mid-turn writes.
fn elemental_routes(cat: &Catalog) {
    let mut grass = programs(cat, [12, 52, 124], [29, 77, 98], 3);
    let actions = std::array::from_fn::<_, 6, _>(|_| grass.step().unwrap());
    assert_eq!(actions.map(|e| e.action.chip), [12, 29, 52, 77, 98, 124]);
    assert_eq!(actions.map(|e| e.after.stage), [0; 6]);
    assert_eq!(
        actions.map(|e| e.after.word.unwrap()),
        [0x9762, 0xe533, 0xe33d, 0xe82d, 0x609e, 0xfaa6]
    );
    assert_eq!(
        actions.map(|e| e.after.health.navis),
        [
            [500, 460],
            [410, 460],
            [410, 400],
            [260, 400],
            [250, 400],
            [500, 400]
        ]
    );
    assert_eq!(actions[2].impact, Impact::Multi(3));
    assert_eq!(actions[3].impact, Impact::Multi(3));
    assert_eq!(actions[5].impact, Impact::Recover);
    assert_eq!(
        grass.state().health.programs,
        [[30, 20, 10], [130, 120, 140]]
    );
    assert_eq!(grass.step(), Err(Stop::NaviActions));

    let mut guarded = programs(cat, [145, 52, 120], [23, 4, 77], 0);
    let first = guarded.step().unwrap();
    assert_eq!(first.impact, Impact::Barrier);
    assert_eq!(first.after.barriers, [true, false]);
    let mut saved = guarded.clone();
    let sword = guarded.step().unwrap();
    assert_eq!(saved.step().unwrap(), sword);
    assert_eq!((sword.impact, sword.draws), (Impact::Absorbed, 2));
    assert_eq!(sword.after.health, sword.before.health);
    assert_eq!(sword.after.barriers, [false; 2]);
    assert_eq!(sword.after.word, Some(0x7ccd));
    for hp in [[470, 500], [470, 440], [500, 440], [350, 440]] {
        assert_eq!(guarded.step().unwrap().after.health.navis, hp);
    }
    assert_eq!(
        guarded.state().health.programs,
        [[120, 120, 50], [40, 40, 120]]
    );
    assert_eq!(guarded.state().word, Some(0xc54c));
}

#[test]
fn field_changes_multihits_recovery_and_barrier_follow_captures() {
    elemental_routes(&catalog(500));
}

#[test]
fn elemental_bonuses_add_before_rounding_and_field_changes_follow_damage() {
    let cat = catalog(500);
    for (chip, src, dst, field, next, loss) in [
        (12, 209, 211, 3, 0, 60),
        (20, 211, 210, 4, 3, 50),
        (8, 200, 209, 1, 0, 40),
    ] {
        let left = Deck::default()
            .replacing(&cat, 0, src)
            .unwrap()
            .replacing(&cat, 1, chip)
            .unwrap();
        let right = Deck::default()
            .replacing(&cat, 0, dst)
            .unwrap()
            .replacing(&cat, 7, 19)
            .unwrap();
        let e = Battle::new(&cat, [left, right], 0xe2ea, field)
            .unwrap()
            .step()
            .unwrap();
        assert_eq!(e.after.stage, next);
        assert_eq!(e.before.health.navis[1] - e.after.health.navis[1], loss);
        assert_eq!(e.after.health.programs[1][2], 300 - loss);
    }
    for (id, count) in [(51, 2), (52, 3), (53, 4)] {
        let e = programs(&cat, [id, 0, 0], [0; 3], 0).step().unwrap();
        assert_eq!((e.impact, e.draws), (Impact::Multi(count), 1));
        assert_eq!(e.after.health.navis, [500, 500 - 20 * u16::from(count)]);
    }
    let leap = programs(&cat, [32, 0, 0], [0; 3], 5).step().unwrap();
    assert!(matches!(leap.impact, Impact::Hit { before: 0, .. }));
    let blocked = programs(&cat, [26, 0, 0], [0; 3], 5).step().unwrap();
    assert_eq!(blocked.impact, Impact::Blocked);
}

#[test]
fn a_barrier_survives_holes_misses_and_healing_but_only_absorbs_one_action() {
    let cat = catalog(500);
    for (chip, field, expected) in [
        (23, 5, Impact::Blocked),
        (120, 0, Impact::Recover),
        (52, 0, Impact::Absorbed),
    ] {
        let mut b = programs(&cat, [145, 7, 1], [chip, 4, 1], field);
        b.step().unwrap();
        assert_eq!(b.step().unwrap().impact, expected);
        let hit = b.step().unwrap();
        assert_eq!(hit.impact == Impact::Absorbed, chip != 52);
        assert_eq!(hit.after.barriers, [false; 2]);
    }
    // 309E leaves 0003 after selection. The sword misses, then 4 hits.
    let deck = |a, slot, b| {
        Deck::default()
            .replacing(&cat, 1, a)
            .unwrap()
            .replacing(&cat, slot, b)
            .unwrap()
    };
    let mut b = Battle::new(&cat, [deck(145, 4, 7), deck(23, 3, 4)], 0x309e, 0).unwrap();
    b.step().unwrap();
    assert_eq!(b.step().unwrap().impact, Impact::Miss);
    assert_eq!(b.step().unwrap().impact, Impact::Absorbed);
}

#[test]
fn hp_alone_does_not_determine_if_the_barrier_was_spent() {
    use exegp_compat::battle::turn::{Outcome, Turn};
    let cat = catalog(500);
    let b = programs(&cat, [145, 0, 0], [1, 4, 0], 0);
    let mut turn = Turn::for_stage(&cat, *b.decks(), 0xe2ea, 0).unwrap();
    turn.settle(Outcome::Observed([500; 2])).unwrap();
    assert!(turn.barrier_active(Side::Left));
    assert!(!turn.can_confirm_hit(1));
    assert_eq!(turn.predict().unwrap().impact, Impact::Absorbed);
    turn.settle(Outcome::Observed([500; 2])).unwrap();
    assert_eq!(
        turn.try_predict().unwrap_err(),
        PredictionError::UnverifiedBarrier
    );
    assert!(!turn.can_confirm_hit(4));
}

#[test]
#[ignore = "local A89J"]
fn catalog_programs_resolve_on_every_field_without_a_second_actor() {
    let rom = std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
    let cat = Catalog::read(&rom).unwrap();
    for id in 1..=190 {
        if !matches!(id,1..=32|40..=45|48|51..=57|66..=68|75..=77|98..=100|117..=124|145|184..=190)
        {
            continue;
        }
        for stage in 0..=6 {
            let mut b = programs(&cat, [id, 0, 0], [0; 3], stage);
            let event = b
                .step()
                .unwrap_or_else(|stop| panic!("ID {id}, field {stage}: {stop:?}"));
            assert_eq!(event.action.chip, id);
            assert_eq!(
                event.impact == Impact::Blocked,
                stage == 5 && matches!(id,23..=31|40..=42|55..=57)
            );
            assert_eq!(b.step(), Err(Stop::NaviActions));
        }
    }
}

#[test]
fn unresolved_barriers_stop_before_field_damage_or_reselection() {
    use exegp_compat::battle::turn::{Outcome, Turn};
    let cat = catalog(500);
    for stage in [1, 6] {
        for opponent in [0, 1] {
            let b = programs(&cat, [145, 0, 0], [opponent, 0, 0], stage);
            let mut turn = Turn::for_stage(&cat, *b.decks(), 0xe2ea, stage)
                .unwrap()
                .predict()
                .unwrap()
                .next;
            if opponent != 0 {
                turn.settle(Outcome::Observed([500; 2])).unwrap();
            }
            assert!(turn.has_unresolved_barrier());
            assert!(turn.word().is_some());
            assert!(turn.field_phase(turn.hp()).is_err());
            assert!(turn.settle_field().is_err());
            assert!(turn.reselect().is_err());
        }
    }
}

#[test]
fn r14_only_accepts_verified_openings_and_requires_full_events() {
    let cat = catalog(500);
    assert!(matches!(
        Battle::mirror(&cat, 0),
        Err(Error::UnverifiedSeed(0))
    ));
    assert!(matches!(
        Battle::mirror(&catalog_with_cannon(500, 61), 0xe2ea),
        Err(Error::UnsupportedChip(1))
    ));
    let mut battle = Battle::mirror(&cat, 0xe2ea).unwrap();
    let start = battle.state();
    assert_eq!(battle.step(), Err(Stop::RequiresAdvance));
    assert_eq!(battle.state(), start);
    let mut custom = Battle::new(&cat, *battle.decks(), 0xe2ea, 0).unwrap();
    assert_eq!(custom.state().gauges, None);
    for _ in 0..5 {
        custom.advance().unwrap();
    }
    assert_eq!(custom.advance(), Err(Stop::NaviActions));
}

#[test]
fn fixed_ko_examples_reject_manual_entries_without_changing_the_replay() {
    let cat = catalog(500);
    for seed in [0xe2ea, 0x1b7d, 0x6a51] {
        let mut battle = Battle::mirror(&cat, seed).unwrap();
        battle.advance().unwrap();
        let mut control = battle.clone();
        let before = battle.state();
        assert_eq!(before.gauges, Some([5, 5]));
        for slot in [Socket::R, Socket::L] {
            assert!(!battle.can_press(slot));
            assert!(battle.press(slot).is_err());
            assert_eq!(battle.state(), before);
        }
        assert_eq!(battle.advance(), control.advance());
        let (turn, _) = exegp_compat::battle::turn::Turn::mirror_opening(&cat, seed).unwrap();
        assert!(turn.player_entry(100, Socket::R).is_err());
        assert!(turn.mirror_insert([Some(Socket::R), None]).is_err());
    }
}

#[test]
fn r14_slot_entry_resume_and_lethal_damage() {
    let cat = catalog(500);
    for (seed, actions, hp, word, insert) in [
        (0xe2ea, 19, 10, 0xe32d, true),
        (0x1b7d, 16, 200, 0xc792, true),
        (0x6a51, 15, 180, 0x4fae, false),
    ] {
        let mut battle = Battle::mirror(&cat, seed).unwrap();
        let mut events = vec![];
        while let Ok(e) = battle.advance() {
            assert!(events.len() < 24);
            if let Action::SlotIn {
                slot,
                outcome,
                side: Side::Right,
            } = e.action
            {
                assert_eq!(slot, Socket::L);
                assert_eq!(
                    outcome,
                    if insert {
                        SlotOutcome::Insert
                    } else {
                        SlotOutcome::Short
                    }
                );
                assert_eq!(e.draws, 2);
                assert_eq!(e.after.gauges.unwrap()[1], 0);
                assert_eq!(e.before.spent, e.after.spent);
                let mut checkpoint = battle.clone();
                let next = checkpoint.advance().unwrap();
                assert_eq!(battle.clone().advance(), Ok(next));
                if insert {
                    assert!(matches!(
                        next.action,
                        Action::SlotAttack {
                            side: Side::Right,
                            slot: Socket::L,
                            chip: 1,
                            impact: Impact::NaviOnly
                        }
                    ));
                    assert!(next.after.spent[1][11]);
                } else {
                    assert_eq!(next.action, Action::Restore);
                }
            }
            events.push(e);
        }
        assert_eq!(events.len(), actions + 5);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e.action, Action::SlotIn { .. }))
                .count(),
            1
        );
        let end = battle.state();
        assert_eq!(end.turn, 3);
        assert_eq!(end.health.navis, [hp, 0]);
        assert_eq!(end.word, Some(word));
        assert_eq!(end.spent[1][11], insert);
        assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Right)));
        assert_eq!(battle.state(), end);
        if seed == 0xe2ea {
            assert_eq!(end.gauges, Some([95, 30]));
            let ko = events.last().unwrap();
            assert_eq!(ko.before.health.navis[1], 20);
            assert!(matches!(
                ko.action,
                Action::Program(
                    _,
                    Impact::Hit {
                        slot: 4,
                        before: 70,
                        after: 10
                    }
                )
            ));
        }
    }
}

#[test]
fn custom_previews_select_the_same_l_as_the_ko_samples() {
    let cat = catalog(500);
    for (seed, count, word) in [(0xe2ea, 15, 0xf72f), (0x1b7d, 14, 0x1411)] {
        let mut example = Battle::mirror(&cat, seed).unwrap();
        let mut decks = *example.decks();
        // Chip 36 is outside the selected paths up to these two entries.
        decks[0] = decks[0].replacing(&cat, 5, 0).unwrap();
        let mut custom = Battle::preview(&cat, decks, seed, 0).unwrap();
        for _ in 0..count {
            assert_eq!(custom.advance().unwrap(), example.advance().unwrap());
        }
        let snapshot = custom.state();
        assert_eq!(snapshot.word, Some(word));
        for _ in 0..2 {
            assert_eq!(custom.advance().unwrap(), example.advance().unwrap());
        }
        assert!(custom.state().spent[1][11]);
    }
}

#[test]
fn empty_grids_play_to_completion_for_all_eight_navis_on_field_zero() {
    let cat = catalog(500);
    let ids = [200, 201, 203, 208, 209, 210, 211, 239];
    for left in ids {
        for right in ids {
            let decks = [left, right].map(|id| Deck::default().replacing(&cat, 0, id).unwrap());
            let mut battle = Battle::preview(&cat, decks, 0xe2ea, 0).unwrap();
            let mut events = 0;
            loop {
                match battle.advance() {
                    Ok(event) => {
                        events += 1;
                        assert!(events < 40);
                        assert!(matches!(
                            event.action,
                            Action::Navi { .. }
                                | Action::Restore
                                | Action::Selection
                                | Action::Decision(_)
                        ));
                    }
                    Err(Stop::KnockedOut(_) | Stop::Decided(_)) => break,
                    Err(err) => panic!("{left} vs {right}: {err:?}"),
                }
            }
            assert_eq!(
                Battle::preview(&cat, decks, 0xe2ea, 7).unwrap_err(),
                Error::UnsupportedStage(7)
            );
        }
    }
}

#[test]
fn empty_megaman_mirror_breaks_the_tie_again_before_the_turn_ten_ko() {
    let cat = catalog(500);
    // Same opener, opposite final initiative. The last hit preempts a decision.
    for (seed, defeated, hp, word) in [
        (0x0002, Side::Right, [50, 0], 0x5760),
        (0x0007, Side::Left, [0, 50], 0xbb89),
    ] {
        let mut battle = Battle::preview(&cat, [Deck::default(); 2], seed, 0).unwrap();
        let first = battle.advance().unwrap();
        assert_eq!(first.after.health.navis, [500, 450]);
        let last = advance_events(&mut battle, 36);
        assert_eq!(last.before.health.navis, [50, 50]);
        assert_eq!(last.after.turn, 10);
        assert_eq!(last.after.health.navis, hp);
        assert_eq!(last.after.word, Some(word));
        assert_eq!(battle.advance(), Err(Stop::KnockedOut(defeated)));
    }
}

fn sockets_only(cat: &Catalog, r: u8, l: u8) -> Deck {
    Deck::default()
        .replacing(cat, exegp_compat::R, r)
        .unwrap()
        .replacing(cat, exegp_compat::L, l)
        .unwrap()
}

#[test]
fn socket_only_mirrors_preserve_the_opponents_l_and_r_thresholds() {
    let cat = catalog(500);
    let deck = sockets_only(&cat, 16, 1);
    for (seed, step, gauge, slot, word, hp) in [
        (0xe2ea, 23, 60, Socket::L, 0x082c, [140, 200]),
        (0x000f, 27, 70, Socket::R, 0xfa50, [140, 150]),
    ] {
        let mut battle = Battle::preview(&cat, [Deck::default(), deck], seed, 0).unwrap();
        let entry = advance_events(&mut battle, step);
        assert_eq!(
            entry.action,
            Action::SlotIn {
                side: Side::Right,
                slot,
                outcome: SlotOutcome::Insert
            }
        );
        assert_eq!(entry.before.gauges, Some([gauge, gauge]));
        assert_eq!(entry.after.gauges, Some([gauge, 0]));
        let hit = battle.advance().unwrap();
        assert_eq!(hit.after.health.navis, hp);
        assert_eq!(hit.after.word, Some(word));
    }
}

#[test]
fn socket_only_mirror_registers_both_cannons_before_the_speed_tie() {
    let cat = catalog(500);
    let deck = sockets_only(&cat, 16, 1);
    let mut battle = Battle::preview(&cat, [deck; 2], 0xe2ea, 0).unwrap();
    assert!(!battle.can_press(Socket::L));
    advance_events(&mut battle, 22);
    let player = battle.press(Socket::L).unwrap();
    let opponent = battle.advance().unwrap();
    for (entry, side, gauge, word, draws) in [
        (player, Side::Left, [0, 60], 0x55aa, 1),
        (opponent, Side::Right, [0, 0], 0x14d4, 2),
    ] {
        assert_eq!(
            entry.action,
            Action::SlotIn {
                side,
                slot: Socket::L,
                outcome: SlotOutcome::Insert
            }
        );
        assert_eq!(entry.after.gauges, Some(gauge));
        assert_eq!(entry.after.word, Some(word));
        assert_eq!(entry.draws, draws);
    }
    let first = battle.advance().unwrap();
    assert_eq!(first.after.health.navis, [200, 140]);
    assert_eq!(first.draws, 3);
    assert!(!battle.can_press(Socket::R));
    let reply = battle.advance().unwrap();
    assert!(matches!(
        reply.action,
        Action::SlotAttack {
            side: Side::Right,
            impact: Impact::Miss,
            ..
        }
    ));
    assert_eq!(reply.after.word, Some(0x4281));
    let cleared = advance_events(&mut battle, 5);
    assert_eq!(cleared.before.player_socket_hp, [120, 60]);
    assert_eq!(cleared.before.opponent_socket_hp, [120, 60]);
    assert_eq!(cleared.after.player_socket_hp, [120, 0]);
    assert_eq!(cleared.after.opponent_socket_hp, [120, 0]);
    let ko = advance_events(&mut battle, 6);
    assert_eq!(ko.after.health.navis, [100, 0]);
    assert_eq!(ko.after.word, Some(0xa012));
    assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Right)));
}

#[test]
fn socket_only_short_entries_lock_each_socket_without_spending_sp() {
    let cat = catalog(500);
    let mut battle = Battle::preview(
        &cat,
        [sockets_only(&cat, 16, 1), Deck::default()],
        0xe2ea,
        0,
    )
    .unwrap();
    for (slot, word) in [(Socket::L, 0xe33d), (Socket::R, 0x609e)] {
        battle.advance().unwrap();
        assert!(battle.can_press(slot));
        let entry = battle.press(slot).unwrap();
        assert_eq!(
            entry.action,
            Action::SlotIn {
                side: Side::Left,
                slot,
                outcome: SlotOutcome::Short
            }
        );
        assert_eq!(entry.after.word, Some(word));
        assert!(!entry.after.spent[0][slot as usize]);
    }
    advance_events(&mut battle, 3);
    assert!(!battle.can_press(Socket::L) && !battle.can_press(Socket::R));
    let cleared = advance_events(&mut battle, 2);
    assert_eq!(cleared.after.player_socket_hp, [0, 0]);
}

#[test]
fn megaman_mirrors_accept_manual_input_after_selection_slot_attack_and_short_entry() {
    let cat = catalog(500);
    let deck = sockets_only(&cat, 16, 1);

    // 1. After turn-2 reselection: short at E2EA, insert at 0002.
    let mut sel_short = Battle::preview(&cat, [deck, Deck::default()], 0xe2ea, 0).unwrap();
    let sel = advance_events(&mut sel_short, 4);
    assert_eq!(sel.action, Action::Selection);
    assert!(sel_short.can_press(Socket::L) && sel_short.can_press(Socket::R));
    let entry = sel_short.press(Socket::L).unwrap();
    assert_eq!(
        (entry.action, entry.after.word),
        (
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::L,
                outcome: SlotOutcome::Short,
            },
            Some(0x3a58)
        )
    );

    let mut sel_ins = Battle::preview(&cat, [deck, Deck::default()], 0x0002, 0).unwrap();
    advance_events(&mut sel_ins, 4);
    let entry = sel_ins.press(Socket::L).unwrap();
    assert_eq!(
        (entry.action, entry.after.word),
        (
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::L,
                outcome: SlotOutcome::Insert,
            },
            Some(0x20da)
        )
    );
    let atk = sel_ins.advance().unwrap();
    assert!(matches!(
        atk.action,
        Action::SlotAttack {
            side: Side::Left,
            slot: Socket::L,
            ..
        }
    ));
    assert_eq!(atk.after.health.navis, [450, 390]);
    assert!(sel_ins.can_press(Socket::R) && !sel_ins.can_press(Socket::L));

    // 2. Chained second socket right after player's own inserted attack at gauge 5 (0004).
    let mut chain = Battle::preview(&cat, [deck, Deck::default()], 0x0004, 0).unwrap();
    advance_events(&mut chain, 2);
    assert_eq!(chain.press(Socket::L).unwrap().after.word, Some(0xcd14));
    let first = chain.advance().unwrap();
    assert_eq!(first.after.gauges, Some([5, 15]));
    assert!(chain.can_press(Socket::R) && !chain.can_press(Socket::L));
    let second_entry = chain.press(Socket::R).unwrap();
    assert_eq!(
        (second_entry.action, second_entry.after.word),
        (
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::R,
                outcome: SlotOutcome::Insert,
            },
            Some(0xcf75)
        )
    );
    let second_atk = chain.advance().unwrap();
    assert!(matches!(
        second_atk.action,
        Action::SlotAttack {
            side: Side::Left,
            slot: Socket::R,
            ..
        }
    ));
    assert!(!chain.can_press(Socket::R) && !chain.can_press(Socket::L));

    // 3. After both simultaneous socket attacks complete (E2EA: R then L inserts and wins).
    let mut sim = Battle::preview(&cat, [deck; 2], 0xe2ea, 0).unwrap();
    advance_events(&mut sim, 22);
    sim.press(Socket::R).unwrap();
    sim.advance().unwrap(); // opponent L enters
    sim.advance().unwrap(); // opponent L attacks first; player R still pending
    assert!(!sim.can_press(Socket::L) && !sim.can_press(Socket::R));
    let second_sim = sim.advance().unwrap(); // player R attacks
    assert_eq!(second_sim.after.gauges, Some([10, 10]));
    assert!(sim.can_press(Socket::L) && !sim.can_press(Socket::R));
    let follow = sim.press(Socket::L).unwrap();
    assert_eq!(
        (follow.action, follow.after.word),
        (
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::L,
                outcome: SlotOutcome::Insert,
            },
            Some(0x8c46)
        )
    );
    while sim.advance().is_ok() {}
    assert_eq!(sim.state().health.navis, [40, 0]);
    assert_eq!(sim.state().word, Some(0x3ee4));

    // 4. Right after opponent's short Slot-In entry (0002: player inserts L).
    let mut after_short = Battle::preview(&cat, [deck; 2], 0x0002, 0).unwrap();
    let opp_short = loop {
        let e = after_short.advance().unwrap();
        if matches!(
            e.action,
            Action::SlotIn {
                side: Side::Right,
                outcome: SlotOutcome::Short,
                ..
            }
        ) {
            break e;
        }
    };
    assert_eq!(opp_short.after.gauges, Some([60, 0]));
    assert!(after_short.can_press(Socket::L) && after_short.can_press(Socket::R));
    let player_ins = after_short.press(Socket::L).unwrap();
    assert_eq!(
        (player_ins.action, player_ins.after.word),
        (
            Action::SlotIn {
                side: Side::Left,
                slot: Socket::L,
                outcome: SlotOutcome::Insert,
            },
            Some(0x8f2e)
        )
    );
    while after_short.advance().is_ok() {}
    assert_eq!(after_short.state().health.navis, [100, 0]);
    assert_eq!(after_short.state().word, Some(0xd83a));
}

#[test]
fn all_verified_navis_support_neutral_sockets_with_barrier_and_restore_cleanup() {
    let cat = catalog(500);

    // 1. Socket HP clears on Action::Restore AFTER separate Action::Field barrier expiry.
    let left = Deck::default()
        .replacing(&cat, 0, 239)
        .unwrap()
        .replacing(&cat, 1, 145)
        .unwrap()
        .replacing(&cat, 2, 145)
        .unwrap()
        .replacing(&cat, exegp_compat::R, 16)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 1)
        .unwrap();
    let right = left.replacing(&cat, 0, 201).unwrap();
    let mut battle = Battle::preview(&cat, [left, right], 0x000a, 0).unwrap();
    let field_expiry = loop {
        let e = battle.advance().unwrap();
        if e.after.turn == 5 && e.action == Action::Field {
            break e;
        }
    };
    assert_eq!(field_expiry.draws, 1);
    assert_eq!(field_expiry.before.opponent_socket_hp, [120, 60]);
    assert_eq!(field_expiry.after.opponent_socket_hp, [120, 60]);
    let restore = battle.advance().unwrap();
    assert_eq!((restore.action, restore.draws), (Action::Restore, 0));
    assert_eq!(restore.before.opponent_socket_hp, [120, 60]);
    assert_eq!(restore.after.opponent_socket_hp, [0, 60]);
    while battle.advance().is_ok() {}
    assert_eq!(
        battle.advance(),
        Err(Stop::Decided(Decision {
            winner: Side::Left,
            reason: DecisionReason::Destroyed([0, 2]),
        }))
    );

    // 2. Simultaneous manual + auto Slot-In in IceMan mirror flips decision to player KO.
    let ice = sockets_only(&cat, 16, 1).replacing(&cat, 0, 208).unwrap();
    let mut auto = Battle::preview(&cat, [ice; 2], 0xe2ea, 0).unwrap();
    while auto.advance().is_ok() {}
    assert_eq!(auto.state().health.navis, [10, 20]);
    assert_eq!(
        auto.advance(),
        Err(Stop::Decided(Decision {
            winner: Side::Left,
            reason: DecisionReason::Destroyed([0, 1]),
        }))
    );
    let mut manual = Battle::preview(&cat, [ice; 2], 0xe2ea, 0).unwrap();
    while manual.state().gauges != Some([70, 70]) {
        manual.advance().unwrap();
    }
    assert!(manual.can_press(Socket::L) && manual.can_press(Socket::R));
    manual.press(Socket::L).unwrap();
    while manual.advance().is_ok() {}
    assert_eq!(manual.state().health.navis, [70, 0]);
    assert_eq!(manual.state().word, Some(0xa928));
    assert_eq!(manual.advance(), Err(Stop::KnockedOut(Side::Right)));

    // 3. Barrier absorbs inserted random-target sword (23) without taking target draw.
    let attacker = sockets_only(&cat, 23, 1);
    let defender = Deck::default()
        .replacing(&cat, 1, 145)
        .unwrap()
        .replacing(&cat, exegp_compat::R, 19)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 4)
        .unwrap();
    let mut shield_hit = Battle::preview(&cat, [attacker, defender], 0x3f52, 0).unwrap();
    assert!(shield_hit.advance().unwrap().after.barriers[1]);
    shield_hit.press(Socket::R).unwrap();
    let blocked = shield_hit.advance().unwrap();
    assert!(matches!(
        blocked.action,
        Action::SlotAttack {
            side: Side::Left,
            slot: Socket::R,
            chip: 23,
            impact: Impact::Absorbed,
        }
    ));
    assert_eq!(blocked.draws, 2);
    assert!(!blocked.after.barriers[1]);

    // 4. Low-level Turn API enforces registered socket cleanup before reselect/decision.
    let norm = Deck::default().replacing(&cat, 0, 239).unwrap();
    let norm_l = norm.replacing(&cat, exegp_compat::L, 1).unwrap();
    let mut turn = exegp_compat::battle::turn::Turn::neutral_preview(&cat, [norm_l, norm], 0x0001)
        .unwrap()
        .unwrap();
    let mut registered = false;
    for number in 1..=10 {
        if number > 1 {
            turn = turn.reselect().unwrap();
        }
        let (first, side, _, _) = turn.mirror_navi([false; 2]).unwrap();
        turn = first;
        if !registered {
            let entry = turn.player_entry(5, Socket::L).unwrap();
            assert_eq!(entry.outcome, SlotOutcome::Short);
            turn = entry.next;
            registered = true;
        }
        let mut spent = [false; 2];
        spent[side as usize] = true;
        turn = turn.mirror_navi(spent).unwrap().0;
        assert!(turn.clear_registered_sockets().is_err());
        turn = turn.settle_field().unwrap();
    }
    assert_eq!(
        turn.mirror_decision().unwrap(),
        Decision {
            winner: Side::Right,
            reason: DecisionReason::Destroyed([1, 0]),
        }
    );
}

#[test]
fn mirror_preview_accepts_full_chip_and_navi_catalog() {
    let cat = catalog(500);
    let plain = Deck::default();
    let cannon = plain.replacing(&cat, 1, 1).unwrap();
    let other = cannon.replacing(&cat, 0, 239).unwrap();
    for (left, right, field) in [
        (sockets_only(&cat, 16, 1), sockets_only(&cat, 145, 1), 0),
        (sockets_only(&cat, 0, 36), plain, 0),
        (plain, sockets_only(&cat, 120, 0), 0),
        (plain, sockets_only(&cat, 184, 0), 0),
        (plain, plain.replacing(&cat, 0, 202).unwrap(), 0),
        (plain, plain.replacing(&cat, 0, 202).unwrap(), 1),
        (cannon, cannon.replacing(&cat, 6, 33).unwrap(), 0),
        (cannon, cannon.replacing(&cat, 6, 33).unwrap(), 5),
        (
            other,
            other.replacing(&cat, exegp_compat::L, 120).unwrap(),
            0,
        ),
        (
            other,
            other.replacing(&cat, exegp_compat::L, 184).unwrap(),
            1,
        ),
        (
            other,
            other.replacing(&cat, exegp_compat::L, 145).unwrap(),
            0,
        ),
        (
            other,
            other.replacing(&cat, exegp_compat::R, 36).unwrap(),
            0,
        ),
    ] {
        let mut preview = Battle::preview(&cat, [left, right], 0xe2ea, field).unwrap();
        assert_eq!(preview.state().gauges, Some([0, 0]));
        assert!(preview.advance().is_ok());
    }
    let edited = catalog_with_cannon(500, 61);
    assert_eq!(
        Battle::preview(&edited, [cannon; 2], 0xe2ea, 0)
            .unwrap()
            .state()
            .gauges,
        Some([0, 0])
    );
}

#[test]
fn special_swords_spend_one_tie_draw_before_the_first_attack() {
    let cat = catalog(500);
    for (id, draws, word, hp, reply_draws, reply_word) in [
        (37, 4, 0xe533, 490, 2, 0x1534),
        (38, 5, 0xe33d, 420, 4, 0x609e),
    ] {
        let deck = Deck::default().replacing(&cat, 1, id).unwrap();
        let mut b = Battle::preview(&cat, [deck; 2], 0xe2ea, 0).unwrap();
        let first = b.advance().unwrap();
        assert!(matches!(first.action, Action::Program(a, _) if a.tied && a.side == Side::Left));
        assert_eq!((first.draws, first.after.word), (draws, Some(word)));
        assert_eq!(first.after.health.navis, [500, hp]);
        let second = b.advance().unwrap();
        assert!(matches!(second.action, Action::Program(a, _) if !a.tied && a.side == Side::Right));
        assert_eq!(
            (second.draws, second.after.word),
            (reply_draws, Some(reply_word))
        );
    }
}

#[test]
fn empty_opponent_l_socket_rejects_explicit_insertion() {
    let cat = catalog(500);
    let deck = Deck::default().replacing(&cat, 1, 1).unwrap();
    let turn = exegp_compat::battle::turn::Turn::neutral_preview(&cat, [deck; 2], 0xe2ea)
        .unwrap()
        .unwrap();
    assert!(matches!(
        turn.mirror_insert([None, Some(Socket::L)]),
        Err(TurnError::Battle(Error::UnsupportedChip(0)))
    ));
}

#[test]
fn silver_fist_only_damages_the_navi() {
    let cat = catalog(500);
    let left = Deck::default().replacing(&cat, 1, 85).unwrap();
    let right = Deck::default().replacing(&cat, 7, 19).unwrap();
    let mut b = Battle::preview(&cat, [left, right], 0xe2ea, 0).unwrap();
    let e = b.advance().unwrap();
    assert!(matches!(e.action, Action::Program(_, Impact::NaviOnly)));
    assert_eq!(e.draws, 2);
    assert_eq!(e.after.health.navis, [500, 380]);
    assert_eq!(e.before.health.programs, e.after.health.programs);
}

#[test]
fn custom_preview_ends_on_either_program_or_charge_shot_ko() {
    let cat = catalog(500);
    let left = [1, 2, 3, 6]
        .into_iter()
        .fold(Deck::default(), |d, i| d.replacing(&cat, i, 3).unwrap());
    for (seed, draws, word) in [(0xe2ea, 3, 0x5932), (3, 5, 0xbb5c)] {
        let mut b = Battle::preview(&cat, [left, Deck::default()], seed, 0).unwrap();
        let ko = loop {
            let e = b.advance().unwrap();
            if e.after.health.navis[1] == 0 {
                break e;
            }
        };
        assert_eq!(matches!(ko.action, Action::Navi { .. }), seed == 3);
        assert_eq!(ko.draws, draws);
        assert_eq!(ko.after.word, Some(word));
        assert_eq!(b.advance(), Err(Stop::KnockedOut(Side::Right)));
        assert_eq!(ko.after, b.state());
    }
}

fn socket_deck(cat: &Catalog, r: u8, l: u8) -> Deck {
    [
        (1, 1),
        (3, 7),
        (6, 19),
        (7, 23),
        (exegp_compat::R, r),
        (exegp_compat::L, l),
    ]
    .into_iter()
    .fold(Deck::default(), |deck, (slot, id)| {
        deck.replacing(cat, slot, id).unwrap()
    })
}

#[test]
fn mixed_opponent_slots_use_live_catalog_stats() {
    let cat = catalog_with_cannon(500, 61);
    let left = Deck::default().replacing(&cat, 3, 7).unwrap();
    let right = Deck::default()
        .replacing(&cat, 0, 210)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 1)
        .unwrap();
    let preview = Battle::preview(&cat, [left, right], 0xe2ea, 0).unwrap();
    assert_eq!(preview.state().gauges, Some([0, 0]));
}

#[test]
fn mixed_opponent_uses_l_at_sixty_and_prefers_r_at_seventy() {
    let cat = catalog(500);
    let right = Deck::default()
        .replacing(&cat, 0, 239)
        .unwrap()
        .replacing(&cat, exegp_compat::R, 16)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 1)
        .unwrap();
    for (seed, step, slot, gauge, outcome, word, remaining) in [
        (
            0xe2ea,
            23,
            Socket::L,
            60,
            SlotOutcome::Insert,
            0x3670,
            [120, 0],
        ),
        (
            0x000f,
            27,
            Socket::R,
            70,
            SlotOutcome::Insert,
            0x829e,
            [0, 60],
        ),
        (
            0x428d,
            25,
            Socket::L,
            60,
            SlotOutcome::Short,
            0x33e1,
            [120, 0],
        ),
    ] {
        let mut battle = Battle::preview(&cat, [Deck::default(), right], seed, 0).unwrap();
        for _ in 1..step {
            let event = battle.advance().unwrap();
            assert!(!matches!(event.action, Action::SlotIn { .. }));
            assert!(!battle.can_press(Socket::R) && !battle.can_press(Socket::L));
        }
        let entry = battle.advance().unwrap();
        assert_eq!(
            entry.action,
            Action::SlotIn {
                side: Side::Right,
                slot,
                outcome
            }
        );
        assert_eq!(entry.before.gauges, Some([gauge; 2]));
        assert_eq!(entry.after.gauges, Some([gauge, 0]));
        assert_eq!((entry.draws, entry.after.word), (2, Some(word)));
        let next = battle.advance().unwrap();
        let inserted = outcome == SlotOutcome::Insert;
        if inserted {
            assert!(
                matches!(next.action, Action::SlotAttack { side: Side::Right, slot: used, .. } if used == slot)
            );
        } else {
            assert!(matches!(
                next.action,
                Action::Navi {
                    side: Side::Right,
                    ..
                }
            ));
        }
        assert_eq!(next.after.spent[1][slot as usize], inserted);
        let mut branch = battle.clone();
        loop {
            let e = battle.advance().unwrap();
            assert_eq!(e, branch.advance().unwrap());
            assert_eq!(e.before.opponent_socket_hp, [120, 60]);
            if e.action == Action::Restore && e.after.turn == entry.after.turn + 1 {
                assert_eq!(e.after.opponent_socket_hp, remaining);
                assert_eq!(e.after.spent[1][slot as usize], inserted);
                break;
            }
        }
    }
}

#[test]
fn inserted_attack_can_damage_selected_chips_or_end_a_mixed_fight() {
    let cat = catalog(500);
    let left = socket_deck(&cat, 0, 0);
    for (id, l, step, slot, hp) in [
        (210, 0, 23, Socket::R, [40, 170]),
        (239, 1, 18, Socket::L, [0, 350]),
    ] {
        let right = socket_deck(&cat, 16, l).replacing(&cat, 0, id).unwrap();
        let mut battle = Battle::preview(&cat, [left, right], 0xa731, 0).unwrap();
        for _ in 1..step {
            battle.advance().unwrap();
        }
        let attack = battle.advance().unwrap();
        assert!(
            matches!(attack.action, Action::SlotAttack { side: Side::Right, slot: used, .. } if used == slot)
        );
        assert_eq!(attack.after.health.navis, hp);
        if slot == Socket::L {
            assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Left)));
        } else {
            assert_eq!(attack.after.health.programs[0], [30, 120, 0]);
        }
    }
}

#[test]
fn perpetual_barriers_reach_a_single_turn_ten_lottery() {
    let cat = catalog(500);
    let deck = Deck::default()
        .replacing(&cat, 1, 145)
        .unwrap()
        .replacing(&cat, 2, 145)
        .unwrap();
    for (seed, word, after, winner) in [
        (0xe2ea, 0xde34, 0x664c, Side::Left),
        (0x1b7c, 0xcffe, 0x030a, Side::Left),
        (0xc4d9, 0x77a9, 0x66b9, Side::Right),
    ] {
        let mut battle = Battle::preview(&cat, [deck; 2], seed, 0).unwrap();
        for turn in 1..=10 {
            if turn > 1 {
                assert_eq!(battle.advance().unwrap().action, Action::Restore);
                assert_eq!(battle.advance().unwrap().action, Action::Selection);
            }
            // Two shields and two absorbed shots.
            for _ in 0..4 {
                battle.advance().unwrap();
            }
        }
        let last = battle.state();
        assert_eq!(last.turn, 10);
        assert_eq!(last.health.navis, [500; 2]);
        assert_eq!(last.word, Some(word));
        assert!(last.spent.iter().all(|side| side[0]));
        let decision = Decision {
            winner,
            reason: DecisionReason::Lottery,
        };
        let mut replay = battle.clone();
        let e = battle.advance().unwrap();
        assert_eq!(replay.advance(), Ok(e));
        assert_eq!(e.action, Action::Decision(decision));
        assert_eq!((e.draws, e.after.word), (2, Some(after)));
        assert_eq!(e.after.spent, [[false; 12]; 2]);
        assert_eq!(e.after.gauges, last.gauges);
        for _ in 0..2 {
            assert_eq!(battle.advance(), Err(Stop::Decided(decision)));
            assert_eq!(battle.state(), e.after);
        }
    }
}

#[test]
fn turn_api_cannot_reroll_a_decision_or_select_turn_eleven() {
    let cat = catalog(500);
    let deck = Deck::default().replacing(&cat, 0, 239).unwrap();
    let mut turn = exegp_compat::battle::turn::Turn::neutral_preview(&cat, [deck; 2], 0x1b7c)
        .unwrap()
        .unwrap();
    for number in 1..=10 {
        if number > 1 {
            turn = turn.reselect().unwrap();
        }
        let (first, side, _, _) = turn.mirror_navi([false; 2]).unwrap();
        let mut spent = [false; 2];
        spent[side as usize] = true;
        turn = first.mirror_navi(spent).unwrap().0;
        assert!(turn.mirror_decision().is_err());
        turn = turn.settle_field().unwrap();
        if number < 10 {
            assert!(turn.mirror_decision().is_err());
        }
    }
    assert!(turn.reselect().is_err());
    assert_eq!(
        turn.mirror_decision().unwrap().reason,
        DecisionReason::Lottery
    );
    assert!(turn.mirror_decision().is_err());
    assert!(turn.reselect().is_err());
    assert_eq!(turn.word(), Some(0xf17b));
}

#[test]
fn time_up_uses_all_slots_then_hp_loss_then_lottery() {
    use DecisionReason::{Destroyed, HpLost, Lottery};
    use Side::{Left, Right};
    let cat = catalog(500);
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/exegp-r23.json")).unwrap();
    let mut records = cases.len();
    for case in &cases {
        let mut battle = fixture_opening(&cat, case);
        let name = case["id"].as_str().unwrap();
        let (winner, reason, draws, word) = match name {
            "hp-left" => (Left, HpLost([240, 270]), 1, 0x704d),
            "hp-right" => (Right, HpLost([300, 270]), 1, 0x4d5a),
            "lottery-right" => (Right, Lottery, 2, 0xf17b),
            "lottery-left" => (Left, Lottery, 2, 0x664c),
            "broken-left" => (Right, Destroyed([1, 0]), 1, 0xe9e3),
            "broken-right" => (Left, Destroyed([0, 1]), 1, 0x9f09),
            "expiry-hp" => (Left, HpLost([0, 150]), 0, 0x5519),
            "expiry-lottery" => (Left, Lottery, 1, 0x38ac),
            _ => panic!("unexpected R23 opening {name}"),
        };
        let e = (0..100)
            .map(|_| {
                records += 1;
                battle.advance().unwrap()
            })
            .find(|e| matches!(e.action, Action::Decision(_)))
            .unwrap();
        let decision = Decision { winner, reason };
        assert_eq!(e.action, Action::Decision(decision), "{name}");
        assert_eq!(
            (e.after.turn, e.draws, e.after.word),
            (10, draws, Some(word)),
            "{name}"
        );
        if name == "broken-left" {
            // Roll is at full HP, but lost chip 4 outside the final path.
            assert_eq!(e.after.health.navis, [400, 450]);
            assert!(!e.before.paths[0].contains(&9));
        }
        if name == "broken-right" {
            assert!(!e.before.paths[1].contains(&2));
        }
        assert_eq!(battle.advance(), Err(Stop::Decided(decision)));
        assert_eq!(battle.state(), e.after);
    }
    assert_eq!((cases.len(), records), (8, 407));
}

#[test]
fn elecman_can_win_on_the_last_chip_destruction_despite_lower_hp() {
    let cat = catalog(500);
    let elec = Deck::default().replacing(&cat, 0, 210).unwrap();
    let decks = [38, 145].map(|id| elec.replacing(&cat, 1, id).unwrap());
    let mut battle = Battle::preview(&cat, decks, 0x0226, 0).unwrap();
    // The last reply destroys the spent Variable Sword. Barrier survives at 20 HP.
    let reply = advance_events(&mut battle, 52);
    assert_eq!(reply.before.health.programs[0][0], 20);
    assert_eq!(reply.after.health.programs[0][0], 0);
    assert_eq!(reply.after.health.programs[1][0], 20);
    assert_eq!(reply.after.health.navis, [250, 40]);
    let end = battle.advance().unwrap();
    assert_eq!(
        (end.after.turn, end.draws, end.after.word),
        (10, 1, Some(0xfd67))
    );
    assert_eq!(
        end.action,
        Action::Decision(Decision {
            winner: Side::Right,
            reason: DecisionReason::Destroyed([1, 0]),
        })
    );
}

#[test]
fn last_turn_ko_takes_precedence_over_the_decision() {
    let cat = catalog(500);
    let left = Deck::default().replacing(&cat, 1, 145).unwrap();
    let right = Deck::default().replacing(&cat, 0, 239).unwrap();
    let mut battle = Battle::preview(&cat, [left, right], 0x000a, 0).unwrap();
    for _ in 0..46 {
        battle.advance().unwrap();
    }
    let last = battle.state();
    assert_eq!(last.turn, 10);
    assert_eq!(last.health.navis, [380, 0]);
    assert_eq!(last.word, Some(9932));
    assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Right)));
}

#[test]
fn mirror_barriers_are_spent_independently_before_the_next_attack() {
    let cat = catalog(500);
    let deck = socket_deck(&cat, 0, 0).replacing(&cat, 1, 145).unwrap();
    let mut battle = Battle::preview(&cat, [deck; 2], 0xe2ea, 0).unwrap();
    battle.advance().unwrap();
    assert_eq!(battle.advance().unwrap().after.barriers, [true; 2]);
    for remaining in [[false, true], [false, false]] {
        let event = battle.advance().unwrap();
        assert!(matches!(event.action, Action::Program(_, Impact::Absorbed)));
        assert_eq!(event.after.barriers, remaining);
        assert_eq!(event.after.health, event.before.health);
    }
    let next = battle.advance().unwrap();
    assert_eq!(next.after.health.navis, [430, 500]);
    assert_eq!(next.after.health.programs[0][2], 230);
}

#[test]
fn barrier_blocks_the_whole_navi_attack_once_including_spent_programs() {
    let cat = catalog(500);
    let left = socket_deck(&cat, 0, 0).replacing(&cat, 1, 145).unwrap();
    let right = Deck::default().replacing(&cat, 0, 210).unwrap();
    let mut battle = Battle::preview(&cat, [left, right], 0xe2ea, 0).unwrap();
    let arm = battle.advance().unwrap();
    assert!(matches!(arm.action, Action::Program(_, Impact::Barrier)));
    assert!(arm.after.spent[0][1]);
    assert_eq!(arm.after.barriers, [true, false]);
    for _ in 0..2 {
        battle.advance().unwrap();
    }
    let blocked = battle.advance().unwrap();
    assert_eq!(
        blocked.action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Absorbed
        }
    );
    assert_eq!(blocked.before.health, blocked.after.health);
    assert_eq!(blocked.after.barriers, [false; 2]);
    assert_eq!(blocked.after.gauges, Some([20; 2]));
    assert!(blocked.after.spent[1][0]);
    assert_eq!((blocked.draws, blocked.after.word), (4, Some(50508)));
    for _ in 0..4 {
        battle.advance().unwrap();
    }
    let hit = battle.advance().unwrap();
    assert_eq!(
        hit.action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Hit
        }
    );
    assert_eq!(hit.after.health.navis, [480, 290]);
    assert_eq!(hit.after.health.programs[0], [0, 0, 20]);
}

#[test]
fn two_missed_programs_leave_the_barrier_for_the_incoming_navi() {
    let cat = catalog(500);
    let base = socket_deck(&cat, 0, 0);
    let left = base
        .replacing(&cat, 0, 208)
        .unwrap()
        .replacing(&cat, 1, 145)
        .unwrap();
    let right = base.replacing(&cat, 0, 239).unwrap();
    let mut battle = Battle::preview(&cat, [left, right], 0x1b7c, 0).unwrap();
    for _ in 0..8 {
        battle.advance().unwrap();
    }
    for _ in 0..2 {
        let miss = battle.advance().unwrap();
        assert!(matches!(miss.action, Action::Program(_, Impact::Miss)));
        assert_eq!(miss.after.barriers, [true, false]);
        battle.advance().unwrap();
    }
    let blocked = battle.advance().unwrap();
    assert_eq!(
        blocked.action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Absorbed
        }
    );
    assert_eq!(blocked.after.health.navis, [340, 380]);
    assert_eq!(blocked.after.gauges, Some([55; 2]));
    assert_eq!(blocked.after.barriers, [false; 2]);
}

#[test]
fn unused_barrier_expires_before_sp_restore_and_cannot_protect_next_turn() {
    let cat = catalog(500);
    let left = Deck::default().replacing(&cat, 1, 145).unwrap();
    let right = Deck::default().replacing(&cat, 0, 239).unwrap();
    let mut battle = Battle::preview(&cat, [left, right], 0x000a, 0).unwrap();
    battle.advance().unwrap();
    let miss = battle.advance().unwrap();
    assert_eq!(
        miss.action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Miss
        }
    );
    assert_eq!(miss.after.barriers, [true, false]);
    battle.advance().unwrap();
    let expiry = battle.advance().unwrap();
    assert_eq!((expiry.action, expiry.draws), (Action::Field, 1));
    assert_eq!(expiry.after.barriers, [false; 2]);
    assert_eq!(expiry.after.spent, expiry.before.spent);
    assert_eq!(expiry.after.word, Some(59482));
    let restore = battle.advance().unwrap();
    assert_eq!((restore.action, restore.draws), (Action::Restore, 0));
    assert_eq!(restore.after.spent, [[false; 12]; 2]);
    assert_eq!(restore.after.word, expiry.after.word);
    assert_eq!(battle.advance().unwrap().action, Action::Selection);
    let hit = battle.advance().unwrap();
    assert_eq!(hit.after.health.navis, [470, 450]);
    assert_eq!(hit.after.word, Some(33888));
}

#[test]
fn r15_gate_uses_opponent_tags_before_checking_hp_or_sp() {
    use exegp_compat::R;
    use exegp_compat::battle::turn::Turn;
    let cat = catalog(500);
    let player = socket_deck(&cat, 16, 1);
    let opening = |r, l, seed| {
        Turn::neutral_preview(&cat, [player, socket_deck(&cat, r, l)], seed)
            .unwrap()
            .unwrap()
    };
    let fresh = [false; 12];
    // Feed the gate the measured step-23 word after the eight opening draws.
    let turn = opening(16, 1, 0x9be9);
    assert_eq!(turn.word(), Some(0x175c));
    assert!(turn.mirror_entry(59, &fresh).unwrap().is_none());
    assert!(
        opening(0, 0, 0x9be9)
            .mirror_entry(75, &fresh)
            .unwrap()
            .is_none()
    );
    assert!(
        opening(16, 0, 0x9be9)
            .mirror_entry(69, &fresh)
            .unwrap()
            .is_none()
    );
    for (r, l, gauge, slot) in [
        (16, 1, 60, Socket::L),
        (16, 1, 69, Socket::L),
        (16, 1, 70, Socket::R),
        (16, 0, 75, Socket::R),
        (0, 16, 75, Socket::L),
    ] {
        let entry = opening(r, l, 0x9be9)
            .mirror_entry(gauge, &fresh)
            .unwrap()
            .unwrap();
        assert_eq!(
            (entry.slot, entry.outcome, entry.next.word()),
            (slot, SlotOutcome::Insert, Some(0xfc34))
        );
    }
    let mut spent = fresh;
    spent[R] = true;
    let used = turn.mirror_entry(75, &spent).unwrap().unwrap();
    assert_eq!(
        (used.slot, used.outcome, used.next.word()),
        (Socket::R, SlotOutcome::Unavailable, Some(0xfc34))
    );
    for id in [34, 35] {
        let dead = opening(id, 1, 0x9be9)
            .mirror_entry(75, &fresh)
            .unwrap()
            .unwrap();
        assert_eq!(
            (dead.slot, dead.outcome),
            (Socket::R, SlotOutcome::Unavailable)
        );
    }
    assert_eq!(turn.word(), Some(0x175c));
}

#[test]
fn r15_blind_openings_trigger_immediately_after_third_selection() {
    let cat = catalog(500);
    let mut decks = *Battle::mirror(&cat, 0xe2ea).unwrap().decks();
    // None of these paths uses slot 5. Keep chip 36 out of Slot-In previews.
    decks[0] = decks[0].replacing(&cat, 5, 0).unwrap();
    for (seed, before, after, gauge, slot, actions) in [
        (0xc0de, 0x0920, 0x995c, 65, Socket::L, 15),
        (0x1000, 0xfa6f, 0x2c12, 65, Socket::L, 15),
        (0x1014, 0xcba0, 0x9adb, 70, Socket::R, 18),
    ] {
        let mut battle = Battle::preview(&cat, decks, seed, 0).unwrap();
        let events: Vec<_> = std::iter::from_fn(|| battle.advance().ok())
            .take(30)
            .collect();
        assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Right)));
        // Two restores, two selections, one Slot-In entry.
        assert_eq!(events.len(), actions + 5);
        assert!(events.iter().all(|e| !e.after.paths[0].contains(&5)));
        let i = events
            .iter()
            .position(|e| e.action == Action::Selection && e.after.turn == 3)
            .unwrap();
        assert_eq!(events[i].after.word, Some(before));
        let entry = events[i + 1];
        assert_eq!(
            entry.action,
            Action::SlotIn {
                side: Side::Right,
                slot,
                outcome: SlotOutcome::Insert
            }
        );
        assert_eq!(entry.after.word, Some(after));
        assert_eq!(entry.after.gauges, Some([gauge, 0]));
        assert!(
            matches!(events[i+2].action,Action::SlotAttack {slot: actual,..} if actual == slot)
        );
        assert!(matches!(events[i+3].action,Action::Program(a,_) if a.pair == 1));
    }
}

#[test]
fn r15_short_branch_words() {
    use exegp_compat::battle::turn::Turn;
    let cat = catalog(500);
    let deck = socket_deck(&cat, 16, 1);
    // Recreate the input word at the check, independent of the preceding decks.
    for (seed, before, after) in [(0x7d8f, 0x1d58, 0x92d1), (0x79f0, 0x882e, 0x00b8)] {
        let turn = Turn::neutral_preview(&cat, [deck; 2], seed)
            .unwrap()
            .unwrap();
        assert_eq!(turn.word(), Some(before));
        let entry = turn.mirror_entry(60, &[false; 12]).unwrap().unwrap();
        assert_eq!(
            (entry.outcome, entry.next.word()),
            (SlotOutcome::Short, Some(after))
        );
    }
}

#[test]
fn inserted_attacks_damage_the_path_without_spending_a_pair_and_can_end_battle() {
    let cat = catalog(500);
    for r in [16, 3, 145] {
        let deck = socket_deck(&cat, r, 1);
        let mut battle = Battle::preview(&cat, [deck; 2], 2, 0).unwrap();
        for _ in 0..20 {
            battle.advance().unwrap();
        }
        let before = battle.state();
        assert_eq!(before.word, Some(0x8910));
        if r == 145 {
            // Barrier in R socket is now fully supported: turn-start/pre-navi AI Slot-In handles it
            // cleanly without stopping with Stop::SlotIn.
            let mut ran = false;
            for _ in 0..40 {
                match battle.advance() {
                    Ok(_) => ran = true,
                    Err(Stop::KnockedOut(_)) | Err(Stop::Decided(_)) => break,
                    Err(other) => panic!("unexpected stop with Barrier in R socket: {other:?}"),
                }
            }
            assert!(ran);
            continue;
        }
        let entry = battle.advance().unwrap();
        assert_eq!(
            entry.action,
            Action::SlotIn {
                side: Side::Right,
                slot: Socket::R,
                outcome: SlotOutcome::Insert
            }
        );
        assert_eq!(entry.after.word, Some(0x19ca));
        assert_eq!(entry.after.spent, before.spent);
        let attack = battle.advance().unwrap();
        let mut spent = before.spent;
        spent[1][exegp_compat::R] = true;
        assert_eq!(attack.after.spent, spent);
        assert_eq!(attack.after.gauges.unwrap()[1], 5);
        if r == 3 {
            assert_eq!(attack.after.health.navis, [0, 120]);
            assert_eq!((attack.draws, attack.after.word), (2, Some(0x38f3)));
            assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Left)));
        } else {
            assert_eq!(
                attack.after.health.programs[0],
                before.health.programs[0].map(|hp| hp - 10)
            );
            assert_eq!((attack.draws, attack.after.word), (1, Some(0xd644)));
            let Action::Program(a, _) = battle.advance().unwrap().action else {
                panic!("missing pending attack")
            };
            assert_eq!((a.side, a.pair, a.slot), (Side::Left, 2, 3));
        }
    }
}

#[test]
fn short_entry_resumes_and_missed_socket_stays_spent_across_restoration() {
    let cat = catalog(500);
    let deck = socket_deck(&cat, 16, 1);
    for seed in [0, 1] {
        let mut battle = Battle::preview(&cat, [deck; 2], seed, 0).unwrap();
        let entry = (0..24)
            .map(|_| battle.advance().unwrap())
            .find(|e| matches!(e.action, Action::SlotIn { .. }))
            .unwrap();
        assert_eq!(entry.after.gauges.unwrap()[1], 0);
        let next = battle.advance().unwrap();
        if seed == 0 {
            assert_eq!(
                entry.action,
                Action::SlotIn {
                    side: Side::Right,
                    slot: Socket::L,
                    outcome: SlotOutcome::Short
                }
            );
            assert_eq!(
                next.action,
                Action::Navi {
                    side: Side::Right,
                    outcome: NaviOutcome::Hit
                }
            );
            assert_eq!(next.after.word, Some(0xc119));
            assert!(!next.after.spent[1][exegp_compat::L]);
        } else {
            assert_eq!(
                next.action,
                Action::SlotAttack {
                    side: Side::Right,
                    slot: Socket::L,
                    chip: 1,
                    impact: Impact::Miss
                }
            );
            assert_eq!(next.before.health, next.after.health);
            let restore = battle.advance().unwrap();
            assert_eq!(restore.action, Action::Restore);
            assert!(restore.after.spent[1][exegp_compat::L]);
        }
    }
}

#[test]
fn full_gauges_reach_100_and_use_the_last_slot_in_cutoff() {
    use exegp_compat::battle::turn::Turn;
    let cat = catalog(500);
    let plain = (1..=9).fold(Deck::default(), |d, i| d.replacing(&cat, i, 16).unwrap());
    let player = plain
        .replacing(&cat, exegp_compat::R, 4)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 9)
        .unwrap();
    let mut battle = Battle::preview(&cat, [player, plain], 0xe2ea, 0).unwrap();
    // A89J frames 15848, 16561 and 17305. Two restores and two selections
    // precede the 19th action. Neither operation increments a gauge.
    for _ in 0..22 {
        battle.advance().unwrap();
    }
    for (word, gauge) in [(0x9ea3, 95), (0x13dd, 100), (0xa7cd, 100)] {
        let after = battle.advance().unwrap().after;
        assert_eq!((after.word, after.gauges), (Some(word), Some([gauge; 2])));
    }
    // One valid opponent socket and a second draw with residue 99.
    let turn = Turn::neutral_preview(
        &cat,
        [player, plain.replacing(&cat, exegp_compat::R, 16).unwrap()],
        0x2b70,
    )
    .unwrap()
    .unwrap();
    assert_eq!(turn.word(), Some(0x0c28));
    for (gauge, outcome) in [(95, SlotOutcome::Short), (100, SlotOutcome::Insert)] {
        let entry = turn.mirror_entry(gauge, &[false; 12]).unwrap().unwrap();
        assert_eq!((entry.outcome, entry.next.word()), (outcome, Some(0xe41f)));
    }
}

#[test]
fn player_press_is_one_draw_and_can_interrupt_the_last_charge_shot() {
    let cat = catalog(500);
    let decks = [socket_deck(&cat, 4, 9), socket_deck(&cat, 0, 0)];
    let mut b = Battle::preview(&cat, decks, 0xe2ea, 0).unwrap();
    let start = b.state();
    assert!(b.press(Socket::R).is_err());
    assert_eq!(b.state(), start);
    b.advance().unwrap();
    let mut short = b.clone();
    let e = short.press(Socket::R).unwrap();
    assert_eq!(
        e.action,
        Action::SlotIn {
            side: Side::Left,
            slot: Socket::R,
            outcome: SlotOutcome::Short
        }
    );
    assert_eq!(
        (e.draws, e.after.word, e.after.gauges),
        (1, Some(0xe533), Some([0, 5]))
    );
    let next = short.advance().unwrap();
    assert_eq!(next.after.word, Some(0x1534));
    assert!(!next.after.spent[0][exegp_compat::R]);
    assert!(!short.can_press(Socket::R));
    assert!(short.can_press(Socket::L));
    for _ in 1..23 {
        b.advance().unwrap();
    }
    assert_eq!(b.state().word, Some(0x175c));
    for slot in [Socket::R, Socket::L] {
        let mut branch = b.clone();
        let e = branch.press(slot).unwrap();
        assert_eq!(
            (e.draws, e.after.word, e.after.gauges),
            (1, Some(0xb038), Some([0, 75]))
        );
        let ko = branch.advance().unwrap();
        assert!(matches!(ko.action,Action::SlotAttack{side:Side::Left,slot:s,..} if s==slot));
        assert_eq!(
            (ko.after.word, ko.after.health.navis, ko.after.gauges),
            (Some(0xe8b0), [170, 0], Some([5, 80]))
        );
        assert!(ko.after.spent[0][slot as usize]);
        assert_eq!(branch.advance(), Err(Stop::KnockedOut(Side::Right)));
    }
    assert_eq!(b.advance().unwrap().after.health.navis, [120, 20]);
}

#[test]
fn simultaneous_entries_compare_both_sockets_before_resuming() {
    use exegp_compat::battle::turn::Turn;
    let cat = catalog(500);
    for (l, r, first, word) in [
        (4, 16, Side::Left, 0x3dde),
        (16, 4, Side::Right, 0x3dde),
        (4, 4, Side::Right, 0x3af9),
    ] {
        let decks = [socket_deck(&cat, l, 9), socket_deck(&cat, r, 1)];
        let turn = Turn::neutral_preview(&cat, decks, 0x4c1c).unwrap().unwrap();
        assert_eq!(turn.word(), Some(2));
        let player = turn.player_entry(100, Socket::R).unwrap();
        assert_eq!(player.next.word(), Some(0xeec3));
        let opponent = player.next.mirror_entry(75, &[false; 12]).unwrap().unwrap();
        assert_eq!(opponent.next.word(), Some(0x0545));
        assert!(!opponent.next.socket_available(Side::Right, Socket::R));
        let (next, side, _, _) = opponent.next.mirror_insert([Some(Socket::R); 2]).unwrap();
        assert_eq!((side, next.word()), (first, Some(word)));
    }
}

#[test]
fn a_short_opponent_entry_disables_that_socket_even_with_full_sp() {
    use exegp_compat::battle::turn::Turn;
    let cat = catalog(500);
    let deck = socket_deck(&cat, 16, 1);
    let turn = Turn::neutral_preview(&cat, [deck; 2], 0x7d8f)
        .unwrap()
        .unwrap();
    let e = turn.mirror_entry(60, &[false; 12]).unwrap().unwrap();
    assert_eq!(e.outcome, SlotOutcome::Short);
    assert!(!e.next.socket_available(Side::Right, Socket::L));
    assert!(e.next.mirror_entry(60, &[false; 12]).unwrap().is_none());
    assert_eq!(
        e.next.mirror_entry(75, &[false; 12]).unwrap().unwrap().slot,
        Socket::R
    );
}

#[test]
fn mixed_navis_act_before_200_and_spend_speed_even_on_a_miss() {
    let cat = catalog(500);
    let base = socket_deck(&cat, 0, 0);
    for (id, damage, final_hp) in [
        (239, 0, [310, 0]),
        (208, 60, [0, 20]),
        (209, 60, [130, 0]),
        (210, 20, [270, 0]),
        (211, 80, [0, 100]),
    ] {
        let rival = base.replacing(&cat, 0, id).unwrap();
        let mut battle = Battle::preview(&cat, [base, rival], 0xe2ea, 0).unwrap();
        for _ in 0..5 {
            battle.advance().unwrap();
        }
        let e = battle.advance().unwrap();
        assert_eq!(
            e.action,
            Action::Navi {
                side: Side::Right,
                outcome: if damage == 0 {
                    NaviOutcome::Miss
                } else {
                    NaviOutcome::Hit
                }
            }
        );
        assert_eq!(e.draws, 4);
        assert!(e.after.spent[1][0]);
        assert_eq!(e.after.gauges, Some([30; 2]));
        assert_eq!(e.after.health.navis[0], 370 - damage);
        assert_eq!(
            e.after.health.programs[0],
            if id == 210 {
                [40, 130, 210]
            } else {
                [60, 150, 230]
            }
        );
        let mut result = battle.advance();
        for _ in 0..30 {
            if result.is_err() {
                break;
            }
            result = battle.advance();
        }
        assert!(matches!(result, Err(Stop::KnockedOut(_))));
        assert_eq!(battle.state().health.navis, final_hp);
    }
    let altered = catalog(501);
    let rival = base.replacing(&altered, 0, 239).unwrap();
    let battle = Battle::preview(&altered, [rival, base], 0xe2ea, 0).unwrap();
    assert_eq!(battle.state().gauges, Some([0, 0]));
    assert_eq!(battle.state().health.navis, [501, 500]);
}

#[test]
fn navi_weakness_affects_order_and_damage_in_either_orientation() {
    let cat = catalog(500);
    let deck = |id| socket_deck(&cat, 0, 0).replacing(&cat, 0, id).unwrap();
    // R18, E2EA. Water vs wood is a speed comparison with no damage bonus.
    for (first, second, damage, draws) in [
        (208, 209, 100, 3),
        (209, 211, 100, 3),
        (211, 210, 130, 4),
        (210, 208, 40, 4),
        (208, 211, 60, 3),
    ] {
        for (ids, side) in [
            ([first, second], Side::Left),
            ([second, first], Side::Right),
        ] {
            let mut battle = Battle::preview(&cat, ids.map(deck), 0xe2ea, 0).unwrap();
            for _ in 0..5 {
                assert!(matches!(
                    battle.advance().unwrap().action,
                    Action::Program(..)
                ));
            }
            let e = battle.advance().unwrap();
            assert_eq!(
                e.action,
                Action::Navi {
                    side,
                    outcome: NaviOutcome::Hit
                }
            );
            assert_eq!(e.draws, draws);
            let target = 1 - side as usize;
            let mut expected = e.before.health;
            expected.navis[target] -= damage;
            if first == 210 {
                for hp in &mut expected.programs[target] {
                    *hp = hp.saturating_sub(damage);
                }
            }
            assert_eq!(e.after.health, expected);
            assert_eq!(e.after.gauges, Some([30; 2]));
        }
    }
}

#[test]
fn mirrors_settle_unused_barriers_before_the_lottery() {
    let cat = catalog(500);
    let shield = Deck::default()
        .replacing(&cat, 1, 145)
        .unwrap()
        .replacing(&cat, 2, 145)
        .unwrap();
    // At 0005 the first Navi on turn ten rolls 90. IceMan misses but ElecMan hits.
    // The expiry event takes the settlement draw only in the IceMan mirror.
    for (id, hp, seed, draws, word, winner) in [
        (239, 500, 0x0001, 2, 0x951a, Side::Left),
        (239, 500, 0x0005, 2, 0x006b, Side::Right),
        (239, 500, 0x000c, 1, 0x5d0a, Side::Left),
        (239, 500, 0x000f, 1, 0xaabf, Side::Right),
        (208, 500, 0x0005, 1, 0x006b, Side::Right),
        (210, 450, 0x0005, 2, 0x006b, Side::Right),
    ] {
        let deck = shield.replacing(&cat, 0, id).unwrap();
        let mut battle = Battle::preview(&cat, [deck; 2], seed, 0).unwrap();
        let mut expired = false;
        let end = (0..100)
            .map(|_| battle.advance().unwrap())
            .find(|e| {
                if e.after.turn == 10 && e.action == Action::Field {
                    assert_eq!((e.draws, e.after.barriers), (1, [false; 2]));
                    expired = true;
                }
                matches!(e.action, Action::Decision(_))
            })
            .unwrap();
        assert_eq!(expired, draws == 1);
        assert_eq!((end.after.turn, end.after.health.navis), (10, [hp; 2]));
        assert_eq!((end.draws, end.after.word), (draws, Some(word)));
        assert_eq!(
            end.action,
            Action::Decision(Decision {
                winner,
                reason: DecisionReason::Lottery
            })
        );
    }
}

#[test]
fn mirrors_break_barrier_sword_and_navi_ties_separately() {
    let cat = catalog(500);
    // E2EA gives the first shield to the left, the first sword and Navi attack
    // to the right. FireMan and WoodMan skip the Navi accuracy draw.
    for (id, hp, damage, draws, first, second) in [
        (239, 500, 30, 5, 0x387c, 0x67d4),
        (208, 500, 60, 5, 0x387c, 0x67d4),
        (209, 500, 60, 4, 0x8b44, 0x3a58),
        (210, 450, 20, 5, 0x387c, 0x67d4),
        (211, 600, 80, 4, 0x8b44, 0x3a58),
    ] {
        let deck = Deck::default()
            .replacing(&cat, 0, id)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 3, 38)
            .unwrap();
        let mut battle = Battle::preview(&cat, [deck; 2], 0xe2ea, 0).unwrap();
        assert_eq!(battle.advance().unwrap().after.barriers, [true, false]);
        assert_eq!(battle.advance().unwrap().after.barriers, [true; 2]);
        for (side, count, word, barriers) in [
            (Side::Right, 4, 0xe82d, [false, true]),
            (Side::Left, 3, 0xfaa6, [false; 2]),
        ] {
            let e = battle.advance().unwrap();
            assert!(
                matches!(e.action, Action::Program(a, Impact::Absorbed) if a.side == side && a.chip == 38)
            );
            assert_eq!((e.draws, e.after.word), (count, Some(word)));
            assert_eq!(e.after.barriers, barriers);
        }
        for (side, count, word, navis) in [
            (Side::Right, draws, first, [hp - damage, hp]),
            (Side::Left, draws - 1, second, [hp - damage; 2]),
        ] {
            let e = battle.advance().unwrap();
            assert_eq!(
                e.action,
                Action::Navi {
                    side,
                    outcome: NaviOutcome::Hit
                }
            );
            assert_eq!((e.draws, e.after.word), (count, Some(word)));
            assert_eq!(e.after.health.navis, navis);
            let target = 1 - side as usize;
            let expected = if id == 210 {
                [100, 140, 0]
            } else {
                [120, 160, 0]
            };
            assert_eq!(e.after.health.programs[target], expected);
        }
    }
}

#[test]
fn normal_navi_tie_rolls_accuracy_after_the_extra_draw() {
    let cat = catalog(500);
    let deck = socket_deck(&cat, 0, 0).replacing(&cat, 0, 239).unwrap();
    let mut battle = Battle::preview(&cat, [deck; 2], 0x428d, 0).unwrap();
    for _ in 0..28 {
        battle.advance().unwrap();
    }
    // The fourth draw would hit (46). The fifth misses (97 > 95).
    let e = battle.advance().unwrap();
    assert_eq!(e.before.turn, 6);
    assert_eq!(
        e.action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Miss
        }
    );
    assert_eq!(e.draws, 5);
    assert_eq!(e.before.health, e.after.health);
    assert_eq!(e.after.health.navis, [120; 2]);
    assert_eq!(e.after.word, Some(0x9984));
    assert!(e.after.spent[1][0]);
}

#[test]
fn player_entry_in_mixed_fights_locks_the_socket_even_when_short() {
    let cat = catalog(500);
    let left = Deck::default()
        .replacing(&cat, exegp_compat::R, 16)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 1)
        .unwrap();
    let right = Deck::default().replacing(&cat, 0, 239).unwrap();
    let mut b = Battle::preview(&cat, [left, right], 0xe2ea, 0).unwrap();
    b.advance().unwrap();
    let mut short = b.clone();
    assert!(matches!(
        short.press(Socket::R).unwrap().action,
        Action::SlotIn {
            outcome: SlotOutcome::Short,
            ..
        }
    ));
    short.advance().unwrap();
    assert!(!short.can_press(Socket::R));
    assert!(short.can_press(Socket::L));
    b.advance().unwrap();
    for (slot, hp) in [(Socket::R, 440), (Socket::L, 390)] {
        let mut branch = b.clone();
        let entry = branch.press(slot).unwrap();
        assert_eq!(entry.after.gauges, Some([0, 10]));
        let attack = branch.advance().unwrap();
        assert_eq!(attack.after.health.navis, [470, hp]);
        assert!(attack.after.spent[0][slot as usize]);
        assert!(!branch.can_press(slot));
        assert!(branch.can_press(if slot == Socket::R {
            Socket::L
        } else {
            Socket::R
        }));
    }
    for turn in [1, 2] {
        while short.advance().unwrap().action != Action::Restore {}
        let s = short.state();
        assert_eq!(s.turn, turn);
        assert_eq!(
            s.player_socket_hp,
            if turn == 1 { [120, 60] } else { [0, 60] }
        );
        assert!(!s.spent[0][exegp_compat::R]);
        short.advance().unwrap();
    }
    let right = right.replacing(&cat, 0, 210).unwrap();
    let mut late = Battle::preview(&cat, [left, right], 0xe2ea, 0).unwrap();
    while late.state().turn < 6 {
        late.advance().unwrap();
    }
    assert_eq!(late.state().gauges, Some([50, 50]));
    late.press(Socket::R).unwrap();
    assert_eq!(late.advance().unwrap().after.health.navis[1], 190);
}

#[test]
fn inserted_cannon_spends_the_shield_only_on_hit() {
    let cat = catalog(500);
    let left = Deck::default().replacing(&cat, exegp_compat::L, 1).unwrap();
    let right = Deck::default().replacing(&cat, 1, 145).unwrap();
    for (seed, impact) in [
        (0x3f52, Impact::Absorbed),
        (0x0014, Impact::Miss),
        (0, Impact::Miss),
    ] {
        let mut b = Battle::preview(&cat, [left, right], seed, 0).unwrap();
        assert!(b.advance().unwrap().after.barriers[1]);
        b.press(Socket::L).unwrap();
        let e = b.advance().unwrap();
        assert!(matches!(e.action,Action::SlotAttack{impact:actual,..} if actual==impact));
        assert_eq!(e.after.health.navis[1], 500);
        assert_eq!(e.after.barriers[1], impact == Impact::Miss);
        assert!(e.after.spent[0][exegp_compat::L]);
        loop {
            let e = b.advance().unwrap();
            if matches!(
                e.action,
                Action::Navi {
                    side: Side::Left,
                    ..
                }
            ) {
                assert_eq!(
                    e.after.health.navis[1],
                    if impact == Impact::Miss { 500 } else { 450 }
                );
                assert!(!e.after.barriers[1]);
                break;
            }
        }
    }
    for decks in [
        [right, left.replacing(&cat, exegp_compat::L, 145).unwrap()],
        [right, left.replacing(&cat, exegp_compat::L, 120).unwrap()],
        [right, left.replacing(&cat, exegp_compat::L, 184).unwrap()],
        [left, right.replacing(&cat, 2, 33).unwrap()],
    ] {
        let mut b = Battle::preview(&cat, decks, 0, 0).unwrap();
        assert_eq!(b.state().gauges, Some([0, 0]));
        assert!(b.advance().is_ok());
    }
}

fn advance_events(battle: &mut Battle, count: usize) -> saito_gp_battle::Event {
    for _ in 1..count {
        battle.advance().unwrap();
    }
    battle.advance().unwrap()
}

#[test]
fn roll_heals_on_hits_misses_and_ko() {
    let cat = catalog(500);
    let rock = Deck::default();
    let roll = rock.replacing(&cat, 0, 201).unwrap();
    let mut battle = Battle::preview(&cat, [rock, roll], 0xe2ea, 0).unwrap();
    for (turn, outcome, hp, word) in [
        (1, NaviOutcome::Hit, 450, 0xe82d),
        (2, NaviOutcome::Miss, 450, 0x2f8f),
    ] {
        let shot = battle.advance().unwrap();
        assert_eq!(shot.after.health.navis[1], 350);
        let e = battle.advance().unwrap();
        assert_eq!(
            e.action,
            Action::Navi {
                side: Side::Right,
                outcome
            }
        );
        assert_eq!(e.after.turn, turn);
        assert_eq!((e.draws, e.after.word), (4, Some(word)));
        assert_eq!(e.after.health.navis, [hp, 400]);
        assert!(e.after.spent[1][0]);
        assert_eq!(battle.advance().unwrap().action, Action::Restore);
        assert_eq!(battle.advance().unwrap().action, Action::Selection);
    }
    let rock = socket_deck(&cat, 0, 0);
    let roll = rock.replacing(&cat, 0, 201).unwrap();
    let mut battle = Battle::preview(&cat, [roll, rock], 0xe2ea, 0).unwrap();
    let ko = advance_events(&mut battle, 31);
    assert_eq!(ko.before.health.navis, [50, 20]);
    assert_eq!(ko.after.health.navis, [100, 0]);
    assert_eq!((ko.draws, ko.after.word), (5, Some(0xb762)));
    assert_eq!(battle.advance(), Err(Stop::KnockedOut(Side::Right)));
}

#[test]
fn roll_heals_through_barrier_and_a_miss_leaves_it_armed_until_expiry() {
    let cat = catalog(500);
    let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
    let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
    for (seed, outcome, word) in [
        (0x1a2b, NaviOutcome::Absorbed, 0x72f2),
        (0x3f40, NaviOutcome::Miss, 0xaf2c),
    ] {
        let mut battle = Battle::preview(&cat, [roll, shield], seed, 0).unwrap();
        let e = advance_events(&mut battle, 3);
        assert_eq!(
            e.action,
            Action::Navi {
                side: Side::Left,
                outcome
            }
        );
        assert_eq!(e.before.health.navis, [350, 500]);
        assert_eq!(e.after.health.navis, [400, 500]);
        assert_eq!((e.draws, e.after.word), (4, Some(word)));
        assert_eq!(e.after.barriers, [false, outcome == NaviOutcome::Miss]);
        if outcome == NaviOutcome::Miss {
            let expiry = battle.advance().unwrap();
            assert_eq!((expiry.action, expiry.draws), (Action::Field, 1));
            let restore = battle.advance().unwrap();
            assert_eq!((restore.action, restore.draws), (Action::Restore, 0));
            // On turn ten the expiry precedes a zero-draw decision.
            let last = (0..100)
                .map(|_| battle.advance().unwrap())
                .find(|e| e.after.turn == 10 && e.action == Action::Field)
                .unwrap();
            assert_eq!((last.draws, last.after.word), (1, Some(0x5519)));
            assert_eq!(last.after.barriers, [false; 2]);
            let e = battle.advance().unwrap();
            let decision = Decision {
                winner: Side::Left,
                reason: DecisionReason::HpLost([0, 150]),
            };
            assert_eq!(e.action, Action::Decision(decision));
            assert_eq!((e.draws, e.after.word), (0, Some(0x5519)));
            assert_eq!(e.after.spent, [[false; 12]; 2]);
            assert_eq!(battle.advance(), Err(Stop::Decided(decision)));
            assert_eq!(battle.state(), e.after);
        }
    }
}

#[test]
fn muramasa_uses_rolls_hp_after_healing_and_any_new_damage() {
    let cat = catalog(500);
    let mut roll = Deck::default().replacing(&cat, 0, 201).unwrap();
    for (slot, id) in [(1, 37), (2, 37), (3, 145), (4, 145), (5, 145)] {
        roll = roll.replacing(&cat, slot, id).unwrap();
    }
    let rock = Deck::default().replacing(&cat, 1, 3).unwrap();
    let shield = rock.replacing(&cat, 3, 145).unwrap();
    // Only the left grid selects slot 1 again on turn two. With Roll
    // on the right, the faster cannon fires again before her sword.
    for (decks, side, outcome, damage, word) in [
        (
            [roll, shield],
            Side::Left,
            NaviOutcome::Absorbed,
            70,
            0x691c,
        ),
        ([roll, rock], Side::Left, NaviOutcome::Hit, 70, 0x5932),
        ([rock, roll], Side::Right, NaviOutcome::Hit, 190, 0x691c),
    ] {
        let mut battle = Battle::preview(&cat, decks, 0xe2ea, 0).unwrap();
        let i = side as usize;
        let first = advance_events(&mut battle, 2);
        assert_eq!(first.after.health.navis[i], 280);
        assert_eq!(first.after.health.navis[1 - i], 380);

        let mut events = (0..10).map(|_| battle.advance().unwrap());
        let heal = events
            .find(|e| matches!(e.action, Action::Navi { side: actor, .. } if actor == side))
            .unwrap();
        assert_eq!(heal.action, Action::Navi { side, outcome });
        assert_eq!(heal.after.health.navis[i], 330);

        let second = events
            .find(|e| matches!(e.action, Action::Program(a, _) if a.side == side && a.chip == 37))
            .unwrap();
        assert_eq!(second.before.turn, 2);
        assert_eq!(second.before.health.navis[i], 400 - damage);
        assert_eq!(
            second.before.health.navis[1 - i] - second.after.health.navis[1 - i],
            damage
        );
        assert_eq!((second.draws, second.after.word), (3, Some(word)));
    }
}

#[test]
fn sword_accuracy_determines_whether_barrier_blocks_blues() {
    let cat = catalog(500);
    let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    // Each pair rolls exactly the cutoff and then one above it.
    for (id, seed, impact, word) in [
        (36, 0x0145, Impact::Absorbed, 0x2679),
        (36, 0x0091, Impact::Miss, 0x2b0e),
        (37, 0x0008, Impact::Absorbed, 0x9384),
        (37, 0x0352, Impact::Miss, 0xfca3),
        (38, 0x07a8, Impact::Absorbed, 0xacac),
        (38, 0x0eea, Impact::Miss, 0xabe8),
    ] {
        let deck = blues.replacing(&cat, 1, id).unwrap();
        let mut battle = Battle::preview(&cat, [deck, shield], seed, 0).unwrap();
        let sword = advance_events(&mut battle, 2);
        assert!(matches!(sword.action, Action::Program(a, result)
            if a.chip == id && result == impact));
        assert_eq!(sword.draws, if id == 38 { 3 } else { 2 });
        assert_eq!(sword.after.health, sword.before.health);
        let guarded = impact == Impact::Miss;
        assert_eq!(sword.after.barriers, [false, guarded]);

        let follow = battle.advance().unwrap();
        let (outcome, draws, hp) = if guarded {
            assert_eq!(follow.after.health, follow.before.health);
            (NaviOutcome::Absorbed, 4, 500)
        } else {
            (NaviOutcome::Hit, 5, 440)
        };
        assert_eq!(
            follow.action,
            Action::Navi {
                side: Side::Left,
                outcome
            }
        );
        assert_eq!((follow.draws, follow.after.word), (draws, Some(word)));
        assert_eq!(follow.after.barriers, [false; 2]);
        assert_eq!(follow.after.health.navis, [550, hp]);
    }
}

#[test]
fn blues_and_roll_check_both_accuracy_boundaries_before_healing() {
    use NaviOutcome::{Hit, Miss};
    let cat = catalog(500);
    let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    // Blues rolls 93 or 94, then Roll rolls 86 or 87.
    for (seed, first, second, word, hp) in [
        (0x199e, Hit, Hit, 0x0dde, [390, 500]),
        (0x2e82, Miss, Hit, 0xe3b9, [400, 500]),
        (0x5997, Hit, Miss, 0xb04b, [390, 550]),
        (0x01f0, Miss, Miss, 0xfaee, [400, 550]),
    ] {
        let mut battle = Battle::preview(&cat, [roll, blues], seed, 0).unwrap();
        let attack = battle.advance().unwrap();
        assert_eq!(
            attack.action,
            Action::Navi {
                side: Side::Right,
                outcome: first
            }
        );
        assert_eq!(attack.draws, if first == Hit { 5 } else { 4 });
        assert_eq!(
            attack.after.health.navis[0],
            if first == Hit { 340 } else { 400 }
        );
        let heal = battle.advance().unwrap();
        assert_eq!(
            heal.action,
            Action::Navi {
                side: Side::Left,
                outcome: second
            }
        );
        assert_eq!((heal.draws, heal.after.word), (4, Some(word)));
        assert_eq!(heal.after.health.navis, hp);
    }
}

#[test]
fn navi_mirrors_break_the_tie_once_before_checking_accuracy() {
    use NaviOutcome::{Hit, Miss};
    use Side::{Left, Right};
    let cat = catalog(500);
    // Each pair rolls the hit limit and the first miss, in opposite orders.
    for (id, seed, actions) in [
        (
            201,
            0x1dba,
            [
                (Right, Hit, 5, 0xc4c7, [350, 400]),
                (Left, Miss, 4, 0xbaba, [400, 400]),
            ],
        ),
        (
            201,
            0x11d2,
            [
                (Left, Miss, 5, 0xd758, [400, 400]),
                (Right, Hit, 4, 0x28ee, [350, 400]),
            ],
        ),
        (
            203,
            0xd470,
            [
                (Left, Hit, 6, 0x7482, [550, 490]),
                (Right, Miss, 4, 0xf212, [550, 490]),
            ],
        ),
        (
            203,
            0x1700,
            [
                (Right, Miss, 5, 0x440c, [550, 550]),
                (Left, Hit, 5, 0xda65, [550, 490]),
            ],
        ),
        (
            208,
            0xad4d,
            [
                (Left, Hit, 5, 0xd2b8, [500, 440]),
                (Right, Miss, 4, 0xd94c, [500, 440]),
            ],
        ),
        (
            208,
            0xa542,
            [
                (Right, Miss, 5, 0xaa81, [500, 500]),
                (Left, Hit, 4, 0xc3a3, [500, 440]),
            ],
        ),
        (
            210,
            0x3c85,
            [
                (Left, Hit, 5, 0xa203, [450, 430]),
                (Right, Miss, 4, 0xbf68, [450, 430]),
            ],
        ),
        (
            210,
            0x03da,
            [
                (Right, Miss, 5, 0xd639, [450, 450]),
                (Left, Hit, 4, 0xb241, [450, 430]),
            ],
        ),
    ] {
        let deck = Deck::default().replacing(&cat, 0, id).unwrap();
        let mut battle = Battle::preview(&cat, [deck; 2], seed, 0).unwrap();
        for (side, outcome, draws, word, hp) in actions {
            let e = battle.advance().unwrap();
            assert_eq!(e.action, Action::Navi { side, outcome });
            assert_eq!((e.draws, e.after.word), (draws, Some(word)));
            assert_eq!(e.after.health.navis, hp);
        }
    }
}

#[test]
fn blues_mirror_keeps_the_target_draw_after_the_tie_break() {
    let cat = catalog(500);
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    let mut defender = blues;
    for slot in [1, 3, 6] {
        defender = defender.replacing(&cat, slot, 7).unwrap();
    }
    // Removing slot 1 changes the number of earlier actions. Both runs still target it.
    let gap = defender.replacing(&cat, 1, 0).unwrap();
    for (deck, step, word, hp) in [
        (defender, 4, 0x2922, [90, 150, 150]),
        (gap, 3, 0x7941, [0, 150, 150]),
    ] {
        let mut battle = Battle::preview(&cat, [blues, deck], 0x002e, 0).unwrap();
        let hit = advance_events(&mut battle, step);
        assert_eq!(hit.before.paths[1], [1, 3, 6]);
        assert_eq!(hit.before.spent[1][1], step == 4);
        assert_eq!((hit.draws, hit.after.word), (6, Some(word)));
        assert_eq!(hit.after.health.navis[1], 490);
        assert_eq!(hit.after.health.programs[1], hp);
    }
}

#[test]
fn blues_uses_the_fourth_or_fifth_draw_to_target_a_spent_or_empty_slot() {
    let cat = catalog(500);
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    // Chip 7 always hits. With three copies on the path, seed 006D picks
    // slot 1 against IceMan but slot 3 against ElecMan (defense exactly 88).
    for (id, draws, hp, seed, gap, word, programs) in [
        (208, 5, 440, 0x006d, None, 0xe2e6, [90, 150, 150]),
        (208, 5, 440, 0x0081, Some(1), 0xc507, [0, 150, 150]),
        (210, 4, 390, 0x006d, None, 0x6d66, [150, 90, 150]),
        (210, 4, 390, 0x0099, Some(3), 0xc91c, [150, 0, 150]),
        (209, 4, 440, 0x01bb, None, 0xfdcd, [150, 150, 90]),
        (211, 4, 540, 0x0081, Some(6), 0xa72d, [150, 150, 0]),
    ] {
        let mut rival = Deck::default().replacing(&cat, 0, id).unwrap();
        for slot in [1, 3, 6] {
            if Some(slot) != gap {
                rival = rival.replacing(&cat, slot, 7).unwrap();
            }
        }
        let mut battle = Battle::preview(&cat, [blues, rival], seed, 0).unwrap();
        let hit = advance_events(&mut battle, if gap.is_some() { 4 } else { 5 });
        assert_eq!(
            hit.action,
            Action::Navi {
                side: Side::Left,
                outcome: NaviOutcome::Hit
            }
        );
        assert_eq!(hit.before.paths[1], [1, 3, 6]);
        for slot in hit.before.paths[1] {
            assert_eq!(hit.before.spent[1][slot], Some(slot) != gap);
        }
        assert_eq!((hit.draws, hit.after.word), (draws, Some(word)));
        assert_eq!(hit.after.health.navis[1], hp);
        assert_eq!(hit.after.health.programs[1], programs);
    }
}

#[test]
fn blues_skips_targeting_on_a_miss_or_block_against_iceman() {
    use NaviOutcome::{Absorbed, Hit, Miss};
    let cat = catalog(500);
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    let ice = Deck::default().replacing(&cat, 0, 208).unwrap();
    let shield = ice
        .replacing(&cat, 1, 145)
        .unwrap()
        .replacing(&cat, 2, 145)
        .unwrap();
    // Roll 92 then 93 against defense 96, with and without Barrier.
    for (rival, seed, result, draws, word) in [
        (ice, 0x00a4, Hit, 5, 0x5eb7),
        (ice, 0x00a2, Miss, 4, 0x51f5),
        (shield, 0x0046, Absorbed, 4, 0xe3bf),
        (shield, 0x0003, Miss, 4, 0x98ba),
    ] {
        let mut battle = Battle::preview(&cat, [rival, blues], seed, 0).unwrap();
        let reply = advance_events(&mut battle, if rival == ice { 2 } else { 3 });
        assert_eq!(
            reply.action,
            Action::Navi {
                side: Side::Right,
                outcome: result
            }
        );
        assert_eq!((reply.draws, reply.after.word), (draws, Some(word)));
        assert_eq!(
            reply.after.health.navis,
            [if result == Hit { 440 } else { 500 }, 490]
        );
        assert_eq!(reply.after.barriers[0], rival == shield && result == Miss);
    }
}

#[test]
fn elemental_attacks_and_rolls_reply_follow_different_accuracy_limits() {
    use NaviOutcome::{Hit, Miss};
    let cat = catalog(500);
    let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
    // Last hit and first miss against Roll's defense of 95. Even WoodMan
    // (10 SP) goes first. Roll skips accuracy against FireMan and WoodMan.
    for (id, hit, miss, wounded, healed, hp, draws) in [
        (208, 0x001f, 0x00d7, 340, 390, 500, 4),
        (209, 0x00cc, 0x001f, 340, 390, 500, 3),
        (210, 0x0010, 0x0021, 380, 400, 450, 4),
        (211, 0x0010, 0x0021, 320, 370, 600, 3),
    ] {
        let rival = Deck::default().replacing(&cat, 0, id).unwrap();
        for (seed, outcome, before, after) in [(hit, Hit, wounded, healed), (miss, Miss, 400, 400)]
        {
            let mut battle = Battle::preview(&cat, [roll, rival], seed, 0).unwrap();
            let attack = battle.advance().unwrap();
            assert_eq!(
                attack.action,
                Action::Navi {
                    side: Side::Right,
                    outcome
                }
            );
            assert_eq!(attack.draws, 4);
            assert_eq!(attack.after.health.navis, [before, hp]);
            let heal = battle.advance().unwrap();
            assert_eq!(
                heal.action,
                Action::Navi {
                    side: Side::Left,
                    outcome: Hit
                }
            );
            assert_eq!(heal.draws, draws);
            assert_eq!(heal.after.health.navis, [after, hp - 50]);
        }
    }
}

#[test]
fn roll_heals_on_both_sides_of_the_accuracy_cutoff_against_barrier() {
    use NaviOutcome::{Absorbed, Miss};
    let cat = catalog(500);
    let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
    // IceMan takes rolls through 83 and ElecMan through 91. A miss
    // preserves the shield, but neither outcome cancels Roll's recovery.
    for (id, hit, miss, hp, wounded, healed) in [
        (208, 0x000a, 0x0009, 500, 340, 390),
        (210, 0x0014, 0x0046, 450, 380, 400),
    ] {
        let rival = Deck::default()
            .replacing(&cat, 0, id)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 2, 145)
            .unwrap();
        for (seed, outcome) in [(hit, Absorbed), (miss, Miss)] {
            let mut battle = Battle::preview(&cat, [rival, roll], seed, 0).unwrap();
            let reply = advance_events(&mut battle, 3);
            assert_eq!(reply.before.health.navis, [hp, wounded]);
            assert_eq!(
                reply.action,
                Action::Navi {
                    side: Side::Right,
                    outcome
                }
            );
            assert_eq!(reply.draws, 4);
            assert_eq!(reply.after.health.navis, [hp, healed]);
            assert_eq!(reply.after.barriers, [outcome == Miss, false]);
        }
    }
}

#[test]
fn elemental_navis_act_before_normal_navi_without_weakness_damage() {
    let cat = catalog(500);
    let deck = |id| Deck::default().replacing(&cat, 0, id).unwrap();
    let normal = deck(239);
    // Normal Navi has 50 SP, more than IceMan, FireMan and WoodMan.
    // Only Normal Navi rolls accuracy. The seeds give the last hit and first miss.
    for (id, hp, damage, hit, miss) in [
        (208, 500, 60, 0x0079, 0x0085),
        (209, 500, 60, 0x005e, 0x006b),
        (210, 450, 20, 0x0027, 0x00f7),
        (211, 600, 80, 0x0058, 0x001b),
    ] {
        for (decks, side) in [
            ([deck(id), normal], Side::Left),
            ([normal, deck(id)], Side::Right),
        ] {
            for (seed, outcome) in [(hit, NaviOutcome::Hit), (miss, NaviOutcome::Miss)] {
                let mut battle = Battle::preview(&cat, decks, seed, 0).unwrap();
                let first = battle.advance().unwrap();
                assert_eq!(
                    first.action,
                    Action::Navi {
                        side,
                        outcome: NaviOutcome::Hit
                    }
                );
                assert_eq!(first.draws, 3);
                let mut expected = [500; 2];
                expected[side as usize] = hp;
                expected[1 - side as usize] -= damage;
                assert_eq!(first.after.health.navis, expected);
                let reply = battle.advance().unwrap();
                assert!(
                    matches!(reply.action, Action::Navi {side: actor, outcome: result} if actor != side && result == outcome)
                );
                assert_eq!(reply.draws, 4);
                if outcome == NaviOutcome::Hit {
                    expected[side as usize] -= 30;
                }
                assert_eq!(reply.after.health.navis, expected);
            }
        }
    }
}

#[test]
fn elecman_hits_both_spent_chips_after_the_variable_swords_consume_barrier() {
    let cat = catalog(500);
    let deck = |id| {
        Deck::default()
            .replacing(&cat, 0, id)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 3, 38)
            .unwrap()
    };
    // The right sword wins its tie. ElecMan still acts first in the Navi phase.
    let mut battle = Battle::preview(&cat, [deck(210), deck(239)], 0xe2ea, 0).unwrap();
    let shields = advance_events(&mut battle, 2);
    assert_eq!(shields.after.barriers, [true; 2]);
    for side in [Side::Right, Side::Left] {
        let cut = battle.advance().unwrap();
        assert!(
            matches!(cut.action, Action::Program(a, Impact::Absorbed) if a.side == side && a.chip == 38)
        );
    }
    let hit = battle.advance().unwrap();
    assert_eq!(hit.before.barriers, [false; 2]);
    assert!(hit.before.spent[1][1] && hit.before.spent[1][3]);
    assert_eq!((hit.draws, hit.after.word), (3, Some(0x19bb)));
    assert_eq!(hit.after.health.navis, [450, 480]);
    assert_eq!(hit.after.health.programs[1], [100, 140, 0]);
    // Normal Navi rolls 87 against a limit of 82.
    let reply = battle.advance().unwrap();
    assert_eq!(
        reply.action,
        Action::Navi {
            side: Side::Right,
            outcome: NaviOutcome::Miss
        }
    );
    assert_eq!((reply.draws, reply.after.word), (4, Some(0x3a58)));
    assert_eq!(reply.after.health, hit.after.health);
}

#[test]
fn normal_navi_rolls_first_then_roll_and_blues_skip_accuracy() {
    use NaviOutcome::{Hit, Miss};
    let cat = catalog(500);
    let normal = Deck::default().replacing(&cat, 0, 239).unwrap();
    // Normal rolls 75/76 against Roll and 77/78 against Blues.
    for (id, seed, outcome, hp, draws, word, final_hp) in [
        (201, 0x001d, Hit, 370, 3, 0xfae0, [400, 450]),
        (201, 0x008d, Miss, 400, 3, 0xff79, [400, 450]),
        (203, 0x0045, Hit, 520, 4, 0x8e82, [520, 440]),
        (203, 0x0084, Miss, 550, 4, 0x1398, [550, 440]),
    ] {
        let deck = Deck::default().replacing(&cat, 0, id).unwrap();
        let mut battle = Battle::preview(&cat, [deck, normal], seed, 0).unwrap();
        let first = battle.advance().unwrap();
        assert_eq!(
            first.action,
            Action::Navi {
                side: Side::Right,
                outcome
            }
        );
        assert_eq!((first.draws, first.after.health.navis), (4, [hp, 500]));
        let reply = battle.advance().unwrap();
        assert_eq!(
            reply.action,
            Action::Navi {
                side: Side::Left,
                outcome: Hit
            }
        );
        assert_eq!((reply.draws, reply.after.word), (draws, Some(word)));
        assert_eq!(reply.after.health.navis, final_hp);
    }
}

#[test]
fn blues_fourth_draw_targets_the_normal_navis_original_path() {
    let cat = catalog(500);
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    let mut normal = Deck::default().replacing(&cat, 0, 239).unwrap();
    for slot in [1, 3, 6] {
        normal = normal.replacing(&cat, slot, 7).unwrap();
    }
    let gap = normal.replacing(&cat, 6, 0).unwrap();
    for (deck, steps, word, hp) in [
        (normal, 5, 0x8c5d, [150, 150, 90]),
        (gap, 4, 0xeb88, [150, 150, 0]),
    ] {
        let mut battle = Battle::preview(&cat, [deck, blues], 0x006f, 0).unwrap();
        let hit = advance_events(&mut battle, steps);
        assert_eq!(hit.before.paths[0], [1, 3, 6]);
        assert_eq!(hit.before.spent[0][6], steps == 5);
        assert_eq!((hit.draws, hit.after.word), (4, Some(word)));
        assert_eq!(hit.after.health.navis[0], 440);
        assert_eq!(hit.after.health.programs[0], hp);
    }
}

#[test]
fn simultaneous_misses_expire_both_shields_in_one_field_draw() {
    let cat = catalog(500);
    let decks = [201, 203].map(|id| {
        Deck::default()
            .replacing(&cat, 0, id)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 2, 145)
            .unwrap()
    });
    let mut battle = Battle::preview(&cat, decks, 0x62d3, 0).unwrap();
    advance_events(&mut battle, 2);
    for side in [Side::Right, Side::Left] {
        let miss = battle.advance().unwrap();
        assert_eq!(
            miss.action,
            Action::Navi {
                side,
                outcome: NaviOutcome::Miss
            }
        );
        assert_eq!((miss.draws, miss.after.barriers), (4, [true; 2]));
    }
    let expiry = battle.advance().unwrap();
    assert_eq!((expiry.action, expiry.draws), (Action::Field, 1));
    assert_eq!(
        (expiry.after.barriers, expiry.after.word),
        ([false; 2], Some(0x4a37))
    );
    let restore = battle.advance().unwrap();
    assert_eq!((restore.action, restore.draws), (Action::Restore, 0));
}

#[test]
fn blues_targets_rolls_original_path_including_spent_and_empty_slots() {
    let cat = catalog(500);
    let blues = Deck::default().replacing(&cat, 0, 203).unwrap();
    let mut roll = Deck::default().replacing(&cat, 0, 201).unwrap();
    for slot in [1, 3, 6] {
        roll = roll.replacing(&cat, slot, 7).unwrap();
    }
    for (seed, word, hp) in [
        (0x0081, 0x7a3d, [90, 150, 150]),
        (0x006d, 0x0661, [150, 90, 150]),
        (0x01ab, 0x7ff4, [150, 150, 90]),
    ] {
        let mut battle = Battle::preview(&cat, [blues, roll], seed, 0).unwrap();
        let hit = advance_events(&mut battle, 4);
        assert_eq!(hit.before.paths[1], [1, 3, 6]);
        assert!(
            hit.before.paths[1]
                .iter()
                .all(|&slot| hit.before.spent[1][slot])
        );
        assert_eq!((hit.draws, hit.after.word), (5, Some(word)));
        assert_eq!(hit.after.health.programs[1], hp);
    }
    let gap = roll.replacing(&cat, 3, 0).unwrap();
    let mut battle = Battle::preview(&cat, [blues, gap], 0x0077, 0).unwrap();
    let hit = advance_events(&mut battle, 3);
    assert_eq!((hit.draws, hit.after.word), (5, Some(0xad38)));
    assert_eq!(hit.after.health.navis[1], 340);
    assert_eq!(hit.after.health.programs[1], [150, 0, 150]);
}

#[test]
fn blues_draws_from_the_original_path_even_with_empty_slots() {
    let cat = catalog(500);
    let rock = socket_deck(&cat, 0, 0);
    let blues = rock.replacing(&cat, 0, 203).unwrap();
    let mut battle = Battle::preview(&cat, [blues, rock], 0x428d, 0).unwrap();
    for (steps, word, target) in [
        (5, 0xe669, Some(2)),
        (7, 0x3c2e, Some(1)),
        (6, 0x2185, None),
    ] {
        let e = advance_events(&mut battle, steps);
        assert_eq!(
            e.action,
            Action::Navi {
                side: Side::Left,
                outcome: NaviOutcome::Hit
            }
        );
        assert_eq!((e.draws, e.after.word), (5, Some(word)));
        assert_eq!(e.before.health.navis[1] - e.after.health.navis[1], 60);
        let mut expected = e.before.health.programs;
        if let Some(j) = target {
            expected[1][j] -= 60;
        }
        assert_eq!(e.after.health.programs, expected);
    }
}

#[test]
fn normal_navi_sword_keeps_spent_and_empty_targets_on_the_path() {
    let cat = catalog(500);
    let normal = Deck::default().replacing(&cat, 0, 239).unwrap();
    let sword = normal.replacing(&cat, 6, 36).unwrap();
    let mut defender = normal;
    for slot in [1, 3, 6] {
        defender = defender.replacing(&cat, slot, 4).unwrap();
    }
    let gap = normal
        .replacing(&cat, 1, 7)
        .unwrap()
        .replacing(&cat, 3, 7)
        .unwrap();
    for (deck, step, word, hp) in [
        (defender, 4, 0xb168, [40, 40, 10]),
        (gap, 3, 0x5429, [150, 150, 0]),
    ] {
        let mut battle = Battle::preview(&cat, [sword, deck], 0x006d, 0).unwrap();
        let hit = advance_events(&mut battle, step);
        assert_eq!(hit.before.paths[1], [1, 3, 6]);
        assert_eq!(hit.before.spent[1][6], step == 4);
        assert!(
            matches!(hit.action, Action::Program(a, Impact::Hit { slot: 6, .. }) if a.chip == 36)
        );
        assert_eq!((hit.draws, hit.after.word), (3, Some(word)));
        assert_eq!(hit.after.health.navis[1], 470);
        assert_eq!(hit.after.health.programs[1], hp);
    }
}

#[test]
fn sword_scales_by_turn_and_can_hit_the_middle_position() {
    let cat = catalog(500);
    let rock = socket_deck(&cat, 0, 0);
    let sword = Deck::default().replacing(&cat, 1, 36).unwrap();
    let mut battle = Battle::preview(&cat, [sword, rock], 0x428d, 0).unwrap();
    battle.advance().unwrap();
    let e = battle.advance().unwrap();
    assert!(matches!(
        e.action,
        Action::Program(
            _,
            Impact::Hit {
                slot: 3,
                before: 150,
                after: 120
            }
        )
    ));
    assert_eq!((e.draws, e.after.word), (3, Some(0xf55c)));
    battle = Battle::preview(&cat, [sword, Deck::default()], 0xe2ea, 0).unwrap();
    let e = advance_events(&mut battle, 14);
    assert_eq!(e.after.turn, 4);
    assert_eq!(
        (e.before.health.navis[1], e.after.health.navis[1]),
        (320, 200)
    );
}

#[test]
fn swords_can_expose_a_navi_to_weakness_or_base_damage() {
    let cat = catalog(500);
    let deck = |id, chip| {
        Deck::default()
            .replacing(&cat, 0, id)
            .unwrap()
            .replacing(&cat, 1, chip)
            .unwrap()
    };
    // The first four pairs use elemental priority. The other two use SP.
    // The seeds roll exactly the sword's hit limit, then one above it.
    for (first, second, hit, miss, loss, draws) in [
        (208, 209, 0x0b05, 0x006d, 100, 3),
        (209, 211, 0x01c5, 0x0026, 100, 3),
        (211, 210, 0x0091, 0x0153, 130, 4),
        (210, 208, 0x0756, 0x002e, 40, 4),
        (208, 211, 0x01c5, 0x0026, 60, 3),
        (210, 209, 0x0a76, 0x006d, 20, 3),
    ] {
        let sword = deck(first, 36);
        let shield = deck(second, 145);
        for (seed, cut, outcome, damage) in [
            (hit, Impact::Absorbed, NaviOutcome::Hit, loss),
            (miss, Impact::Miss, NaviOutcome::Absorbed, 0),
        ] {
            for (decks, side) in [
                ([sword, shield], Side::Left),
                ([shield, sword], Side::Right),
            ] {
                let mut battle = Battle::preview(&cat, decks, seed, 0).unwrap();
                let target = 1 - side as usize;
                let strike = advance_events(&mut battle, 2);
                assert!(
                    matches!(strike.action, Action::Program(a, impact) if a.chip == 36 && impact == cut)
                );
                assert_eq!(strike.after.barriers[target], cut == Impact::Miss);
                assert_eq!(strike.after.health, strike.before.health);
                let attack = battle.advance().unwrap();
                assert_eq!(attack.action, Action::Navi { side, outcome });
                assert_eq!(attack.draws, draws);
                assert_eq!(attack.after.barriers, [false; 2]);
                let mut expected = attack.before.health;
                expected.navis[target] -= damage;
                if first == 210 {
                    expected.programs[target][0] -= damage;
                }
                assert_eq!(attack.after.health, expected);
            }
        }
    }
}

#[test]
fn muramasa_uses_missing_hp_before_woodmans_weakness_hit() {
    let cat = catalog(500);
    let deck = |id| {
        Deck::default()
            .replacing(&cat, 0, id)
            .unwrap()
            .replacing(&cat, 1, 1)
            .unwrap()
            .replacing(&cat, 3, 37)
            .unwrap()
    };
    let mut battle = Battle::preview(&cat, [deck(211), deck(210)], 0xe2ea, 0).unwrap();
    // Both Cannons hit. The neutral swords deal 60 and then 120.
    let cut = advance_events(&mut battle, 3);
    assert_eq!(cut.before.health.navis, [540, 390]);
    assert_eq!(cut.after.health.navis, [540, 330]);
    assert_eq!(cut.after.health.programs[1][0], 0);
    let reply = battle.advance().unwrap();
    assert_eq!(reply.after.health.navis, [420, 330]);
    // SP 10 beats SP 160. WoodMan's own attack gets the weakness bonus.
    let attack = battle.advance().unwrap();
    assert_eq!(attack.after.health.navis, [420, 200]);
    assert_eq!((attack.draws, attack.after.word), (4, Some(0x387c)));
}

#[test]
fn variable_sword_skips_accuracy_on_the_180_damage_branch_against_woodman() {
    let cat = catalog(500);
    let sword = Deck::default().replacing(&cat, 6, 38).unwrap();
    let mut wood = Deck::default().replacing(&cat, 0, 211).unwrap();
    for slot in [1, 3, 6] {
        wood = wood.replacing(&cat, slot, 4).unwrap();
    }
    // Against defense 73 the limits are 92, 99, 99 and 101.
    // In every case draws three and four would select different slots.
    for (seed, hp, draws, word, target) in [
        (0x026d, 530, 4, 0xe3b4, 6),
        (0x006d, 520, 4, 0xec3a, 1),
        (0x0099, 510, 4, 0x1e68, 6),
        (0x008f, 420, 3, 0x2f94, 1),
    ] {
        let mut battle = Battle::preview(&cat, [sword, wood], seed, 0).unwrap();
        let hit = advance_events(&mut battle, 4);
        assert_eq!(hit.before.paths[1], [1, 3, 6]);
        assert!(hit.before.spent[1][target]);
        assert!(
            matches!(hit.action, Action::Program(a, Impact::Hit {slot, before: 40, after: 0})
            if a.chip == 38 && slot == target)
        );
        assert_eq!((hit.draws, hit.after.word), (draws, Some(word)));
        assert_eq!(hit.after.health.navis, [410, hp]);
        // WoodMan acts before MegaMan despite having only 10 SP to MegaMan's 30.
        let first = battle.advance().unwrap();
        assert!(matches!(
            first.action,
            Action::Navi {
                side: Side::Right,
                ..
            }
        ));
        assert_eq!(first.draws, 4);
    }
}

#[test]
fn elecmans_sword_can_expose_both_megaman_and_the_spent_barrier() {
    let cat = catalog(500);
    let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
    let sword = Deck::default()
        .replacing(&cat, 0, 210)
        .unwrap()
        .replacing(&cat, 1, 36)
        .unwrap();
    // The sword rolls 81 and 82. ElecMan's subsequent attack passes accuracy in both cases.
    for (seed, impact, outcome, hp, chip_hp, word) in [
        (0x0145, Impact::Absorbed, NaviOutcome::Hit, 480, 100, 0xbdda),
        (
            0x0091,
            Impact::Miss,
            NaviOutcome::Absorbed,
            500,
            120,
            0x2b0e,
        ),
    ] {
        let mut battle = Battle::preview(&cat, [shield, sword], seed, 0).unwrap();
        let cut = advance_events(&mut battle, 2);
        assert!(
            matches!(cut.action, Action::Program(a, result) if a.chip == 36 && result == impact)
        );
        assert_eq!(cut.after.barriers[0], impact == Impact::Miss);
        let attack = battle.advance().unwrap();
        assert_eq!(
            attack.action,
            Action::Navi {
                side: Side::Right,
                outcome
            }
        );
        assert_eq!((attack.draws, attack.after.word), (4, Some(word)));
        assert_eq!(attack.after.barriers, [false; 2]);
        assert_eq!(attack.after.health.navis, [hp, 450]);
        assert_eq!(attack.after.health.programs[0][0], chip_hp);
    }
}

#[test]
fn variable_sword_checks_the_chosen_accuracy_before_targeting() {
    let cat = catalog(500);
    let sword = Deck::default().replacing(&cat, 1, 38).unwrap();
    // Each pair rolls exactly the branch cutoff, then one point above it.
    for (hit, miss, damage, hit_word, miss_word) in [
        (0x00fa, 0x007e, 70, 0xfb6d, 0x6475),
        (0x01c6, 0x04fd, 80, 0x91db, 0x65a5),
        (0x1211, 0x0161, 90, 0xad3a, 0x86e7),
        (0x07a2, 0x021f, 180, 0x9d37, 0x17ec),
    ] {
        for (seed, word) in [(hit, hit_word), (miss, miss_word)] {
            let mut b = Battle::preview(&cat, [sword, Deck::default()], seed, 0).unwrap();
            let e = b.advance().unwrap();
            assert_eq!(e.after.word, Some(word));
            assert!(e.after.spent[0][1]);
            if seed == hit {
                assert!(matches!(
                    e.action,
                    Action::Program(_, Impact::Hit { before: 0, .. })
                ));
                assert_eq!((e.draws, e.after.health.navis), (4, [500, 500 - damage]));
            } else {
                assert!(matches!(e.action, Action::Program(_, Impact::Miss)));
                assert_eq!((e.draws, e.after.health), (3, e.before.health));
            }
        }
    }
}

#[test]
fn swords_use_current_hp_and_the_original_path_after_cannon_fires() {
    let cat = catalog(500);
    let foe = socket_deck(&cat, 0, 0);
    for (id, slot, before, hp, draws, word) in
        [(37, 1, 60, 440, 3, 0xe33d), (38, 3, 150, 320, 4, 0x1534)]
    {
        let sword = Deck::default().replacing(&cat, 1, id).unwrap();
        let mut battle = Battle::preview(&cat, [sword, foe], 0xe2ea, 0).unwrap();
        let e = advance_events(&mut battle, 2);
        assert!(e.before.spent[1][1]);
        assert_eq!(e.before.health.navis, [440, 500]);
        assert_eq!(e.after.health.navis, [440, hp]);
        assert!(matches!(e.action, Action::Program(_, impact)
            if impact == Impact::Hit { slot, before, after: 0 }));
        assert_eq!((e.draws, e.after.word), (draws, Some(word)));
    }
}

fn fixture_opening(cat: &Catalog, case: &serde_json::Value) -> Battle {
    let decks = ["left", "right"].map(|side| {
        let ids: [u8; 10] = serde_json::from_value(case[side].clone()).unwrap();
        ids.into_iter()
            .enumerate()
            .fold(Deck::default(), |deck, (slot, id)| {
                deck.replacing(cat, slot, id).unwrap()
            })
    });
    let seed = u16::from_str_radix(case["seed"].as_str().unwrap(), 16).unwrap();
    Battle::preview(cat, decks, seed, 0).unwrap()
}

fn check_special_openings(fixture: &str, expected: (usize, usize, usize)) {
    let cat = catalog(500);
    let cases: Vec<serde_json::Value> = serde_json::from_str(fixture).unwrap();
    let mut records = cases.len(); // Opening selections
    let mut decisions = 0;
    for case in &cases {
        let mut battle = fixture_opening(&cat, case);
        let name = case["id"].as_str().unwrap();
        assert_eq!(battle.state().gauges, Some([0, 0]), "{name}");
        for step in 1..=100 {
            match battle.advance() {
                Ok(_) => records += 1,
                Err(Stop::KnockedOut(_)) => break,
                Err(Stop::Decided(_)) => {
                    decisions += 1;
                    break;
                }
                Err(err) => panic!("{name} step {step}: {err:?}"),
            }
            assert!(step < 100, "{name} exceeded the event budget");
        }
        if name == "mixed-200-203-620A" {
            // Right-side Muramasa uses ProtoMan's 550 max HP and KOs the left Navi.
            let end = battle.state();
            assert_eq!(end.health.navis, [0, 250]);
            assert_eq!(end.word, Some(0x5690));
        }
    }
    assert_eq!((cases.len(), records, decisions), expected);
}

#[test]
fn r22_special_openings_reach_ko_or_a_decision() {
    check_special_openings(
        include_str!("fixtures/exegp-r22-special.json"),
        (46, 1368, 11),
    );
}

#[test]
fn r24_shielded_openings_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r24.json"), (49, 2155, 13));
}

#[test]
fn r25_roll_sword_openings_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r25.json"), (82, 3478, 26));
}

#[test]
fn r26_roll_vs_blues_openings_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r26.json"), (100, 4229, 49));
}

#[test]
fn r27_roll_and_blues_mirrors_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r27.json"), (102, 4511, 60));
}

#[test]
fn r28_roll_and_blues_against_normal_navi_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r28.json"), (116, 4654, 32));
}

#[test]
fn r29_normal_navi_swords_and_barriers_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r29.json"), (177, 7241, 47));
}

#[test]
fn r30_elemental_sword_openings_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r30.json"), (304, 11200, 22));
}

#[test]
fn r31_swords_between_elemental_navis_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r31.json"), (414, 12899, 20));
}

#[test]
fn r32_elemental_mirrors_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r32.json"), (300, 12508, 107));
}

#[test]
fn r33_normal_navi_against_elemental_navis_reaches_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r33.json"), (360, 14017, 96));
}

#[test]
fn r34_roll_against_elemental_navis_reaches_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r34.json"), (440, 19527, 207));
}

#[test]
fn r35_blues_against_elemental_navis_reaches_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r35.json"), (272, 9935, 44));
}

#[test]
fn r36_empty_grids_reach_ko_or_a_decision() {
    check_special_openings(include_str!("fixtures/exegp-r36.json"), (127, 3892, 7));
}

#[test]
fn r22_sword_and_blues_previews_cover_both_grids() {
    let cat = catalog(500);
    let cases: Vec<serde_json::Value> =
        serde_json::from_str(include_str!("fixtures/exegp-r22.json")).unwrap();
    let mut slots = [[false; 9]; 2];
    let mut records = 0;
    for case in &cases {
        let mut battle = fixture_opening(&cat, case);
        let name = case["id"].as_str().unwrap();
        assert_eq!(battle.state().gauges, Some([0, 0]), "{name}");
        records += 1; // Opening selection
        for step in 1..=100 {
            let event = match battle.advance() {
                Ok(e) => e,
                Err(Stop::KnockedOut(_)) => break,
                Err(err) => panic!("{name} step {step}: {err:?}"),
            };
            records += 1;
            if let Action::Program(a, _) = event.action
                && a.chip == 36
            {
                slots[a.side as usize][a.slot - 1] = true;
            }
            match (name, step) {
                ("mirrors-6209", 1 | 2) => {
                    // Equal speed costs one extra draw only for the first attack.
                    let (side, draws, word, slot) = if step == 1 {
                        (Side::Left, 4, 0xc5aa, 3)
                    } else {
                        (Side::Right, 3, 0x0ddc, 6)
                    };
                    assert!(
                        matches!(event.action, Action::Program(a, Impact::Hit {slot: target, ..})
                        if a.side == side && a.slot == 1 && target == slot)
                    );
                    assert_eq!((event.draws, event.after.word), (draws, Some(word)));
                }
                ("sword-right-9", 6) => {
                    assert!(
                        matches!(event.action, Action::Program(a, Impact::Hit { slot: 7, before: 30, after: 0 })
                        if a.side == Side::Right && a.slot == 9 && a.chip == 36)
                    );
                    assert_eq!((event.draws, event.after.word), (3, Some(0x99b9)));
                }
                ("blues-1-0-6209", 7) => {
                    assert_eq!(
                        event.action,
                        Action::Navi {
                            side: Side::Right,
                            outcome: NaviOutcome::Hit
                        }
                    );
                    assert!(event.before.spent[0][6]);
                    assert_eq!(event.after.paths[0][2], 6);
                    assert_eq!(event.before.health.programs[0][2], 110);
                    assert_eq!(event.after.health.programs[0][2], 50);
                    assert_eq!((event.draws, event.after.word), (5, Some(0x2819)));
                }
                _ => {}
            }
        }
        assert!(battle.state().health.navis.contains(&0), "{name}");
    }
    assert_eq!(slots, [[true; 9]; 2]);
    assert_eq!((cases.len(), records), (36, 870));
}

#[test]
fn special_previews_support_all_valid_stages_and_reject_stage_seven() {
    let cat = catalog(500);
    let rock = Deck::default();
    let other = rock.replacing(&cat, 0, 239).unwrap();
    let socket = rock.replacing(&cat, exegp_compat::R, 16).unwrap();
    let barrier = rock.replacing(&cat, 1, 145).unwrap();
    let extra = rock.replacing(&cat, 3, 33).unwrap();
    let roll = rock.replacing(&cat, 0, 201).unwrap();
    let blues = rock.replacing(&cat, 0, 203).unwrap();
    let sword = rock.replacing(&cat, 1, 36).unwrap();
    let mixed = blues.replacing(&cat, 9, 36).unwrap();
    let muramasa = rock.replacing(&cat, 1, 37).unwrap();
    let variable = rock.replacing(&cat, 1, 38).unwrap();
    let roll_sword = roll.replacing(&cat, 1, 37).unwrap();
    let accept_pair = |deck, opponent| {
        for stage in [0, 1, 5] {
            for decks in [[deck, opponent], [opponent, deck]] {
                let mut b = Battle::preview(&cat, decks, 0xe2ea, stage).unwrap();
                assert_eq!(b.state().gauges, Some([0, 0]));
                assert!(b.advance().is_ok());
            }
        }
    };
    for deck in [roll, blues, sword, mixed, muramasa, variable, roll_sword] {
        for opponent in [
            rock.replacing(&cat, exegp_compat::R, 120).unwrap(),
            barrier.replacing(&cat, exegp_compat::R, 145).unwrap(),
            barrier.replacing(&cat, exegp_compat::R, 184).unwrap(),
            extra,
            rock.replacing(&cat, exegp_compat::L, 36).unwrap(),
        ] {
            accept_pair(deck, opponent);
        }
        assert_eq!(
            Battle::preview(&cat, [deck, rock], 0xe2ea, 7).unwrap_err(),
            Error::UnsupportedStage(7)
        );
    }
    let bad_socket = socket.replacing(&cat, exegp_compat::L, 120).unwrap();
    accept_pair(other, bad_socket);
}

#[test]
fn fields_setters_clearing_and_hole_rules_work_continuously() {
    let cat = catalog(500);

    // 1. FireMan Navi (209) vs WoodMan (211) on Grass (3): 2.2x damage (140) and clears Grass -> 0,
    //    so end-of-turn combines into Restore (1 draw) instead of a separate Action::Field.
    let fire = Deck::default().replacing(&cat, 0, 209).unwrap();
    let wood = Deck::default().replacing(&cat, 0, 211).unwrap();
    let mut b = Battle::preview(&cat, [fire, wood], 0xe2ea, 3).unwrap();
    let fire_hit = b.advance().unwrap();
    assert_eq!(fire_hit.after.health.navis, [500, 460]);
    assert_eq!(fire_hit.after.stage, 0);
    let wood_hit = b.advance().unwrap();
    assert_eq!(wood_hit.after.health.navis, [420, 460]);
    let restore = b.advance().unwrap();
    assert_eq!((restore.action, restore.draws), (Action::Restore, 1));

    // 2. Full-HP WoodMan on Grass (3) still emits a separate Action::Field (1 draw) before Restore (0).
    let wood_bar = wood.replacing(&cat, 1, 145).unwrap();
    let rock_bar = Deck::default().replacing(&cat, 1, 145).unwrap();
    let mut b_grass = Battle::preview(&cat, [wood_bar, rock_bar], 0xe2ea, 3).unwrap();
    // Both barriers + both Navis (absorbed) -> no barriers left, WoodMan at 600/600 HP.
    for _ in 0..4 {
        b_grass.advance().unwrap();
    }
    assert_eq!(b_grass.state().barriers, [false; 2]);
    assert_eq!(b_grass.state().health.navis[0], 600);
    let field_ev = b_grass.advance().unwrap();
    assert_eq!((field_ev.action, field_ev.draws), (Action::Field, 1));
    assert_eq!(field_ev.after.health.navis[0], 600);
    let rest_ev = b_grass.advance().unwrap();
    assert_eq!((rest_ev.action, rest_ev.draws), (Action::Restore, 0));

    // 3. FireMan mirror on Lava (1) skips separate Action::Field and combines into Restore (1 draw).
    let mut b_lava = Battle::preview(&cat, [fire, fire], 0xe2ea, 1).unwrap();
    b_lava.advance().unwrap();
    b_lava.advance().unwrap();
    let lava_rest = b_lava.advance().unwrap();
    assert_eq!((lava_rest.action, lava_rest.draws), (Action::Restore, 1));

    // 4. ElecMan chip 68 on Ice (2) vs IceMan: 2.8x (170 dmg), then Navi 2.2x (50 dmg).
    let elec68 = Deck::default()
        .replacing(&cat, 0, 210)
        .unwrap()
        .replacing(&cat, 1, 68)
        .unwrap();
    let ice19 = Deck::default()
        .replacing(&cat, 0, 208)
        .unwrap()
        .replacing(&cat, 1, 19)
        .unwrap();
    let mut b_ice = Battle::preview(&cat, [elec68, ice19], 0xe2ea, 2).unwrap();
    let zap = b_ice.advance().unwrap();
    assert_eq!(zap.after.health.navis, [450, 330]);
    assert_eq!(zap.after.health.programs[1][0], 130);

    // 5. Hole (5): Variable Sword (38) and Silver Fist (85) are blocked in 1 draw (no % 4 roll),
    //    and AI skips hole-blocked R=23 to fall through to L=1 at gauge >= 70.
    let swords = [(1, 36), (3, 37), (6, 38)]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| {
            d.replacing(&cat, s, id).unwrap()
        });
    let mut b_hole = Battle::preview(&cat, [swords, Deck::default()], 0xe2ea, 5).unwrap();
    for chip in [36, 37, 38] {
        let ev = b_hole.advance().unwrap();
        assert!(matches!(
            ev.action,
            Action::Program(a, Impact::Blocked) if a.chip == chip
        ));
        assert_eq!(ev.draws, 1);
    }
    let opp_fallback = Deck::default()
        .replacing(&cat, 0, 239)
        .unwrap()
        .replacing(&cat, exegp_compat::R, 23)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 1)
        .unwrap();
    let mut b_ai = Battle::preview(&cat, [Deck::default(), opp_fallback], 0x000f, 5).unwrap();
    let mut saw_l = false;
    while let Ok(ev) = b_ai.advance() {
        if let Action::SlotIn {
            side: Side::Right,
            slot,
            ..
        } = ev.action
        {
            assert_eq!(slot, Socket::L);
            saw_l = true;
            break;
        }
    }
    assert!(saw_l);

    // 6. Field setter 188 (Poison) sets stage 6 and triggers separate Action::Field without touching R/L.
    let poison_set = Deck::default()
        .replacing(&cat, 1, 188)
        .unwrap()
        .replacing(&cat, exegp_compat::R, 16)
        .unwrap();
    let mut b_p = Battle::preview(&cat, [poison_set, Deck::default()], 0xe2ea, 0).unwrap();
    let set_ev = b_p.advance().unwrap();
    assert!(matches!(
        set_ev.action,
        Action::Program(_, Impact::Field(6))
    ));
    assert_eq!(set_ev.after.stage, 6);
    b_p.advance().unwrap();
    b_p.advance().unwrap();
    let tick = b_p.advance().unwrap();
    assert_eq!((tick.action, tick.draws), (Action::Field, 1));
    assert_eq!(tick.after.player_socket_hp, [120, 0]);
}

#[test]
fn recovery_and_multihit_work_across_navis_and_sockets() {
    let cat = catalog(500);

    // Recovery clamps to Navi max HP, preserves opponent Barrier, and rejects R/L sockets.
    let healer = Deck::default()
        .replacing(&cat, 0, 201)
        .unwrap()
        .replacing(&cat, 1, 124)
        .unwrap()
        .replacing(&cat, 3, 37)
        .unwrap();
    let shielded = Deck::default()
        .replacing(&cat, 0, 200)
        .unwrap()
        .replacing(&cat, 1, 145)
        .unwrap()
        .replacing(&cat, 3, 3)
        .unwrap();
    let mut b = Battle::preview(&cat, [healer, shielded], 0xe2ea, 0).unwrap();
    let bar = b.advance().unwrap();
    assert!(matches!(bar.action, Action::Program(_, Impact::Barrier)));
    let rec = b.advance().unwrap();
    assert!(matches!(rec.action, Action::Program(_, Impact::Recover)));
    assert_eq!(rec.after.health.navis, [400, 500]);
    assert!(rec.after.barriers[1]);
    assert_eq!(rec.after.gauges, Some([10, 10]));
    // Recovery in R/L socket is now supported across Navis and multi-hit mirrors.
    let multi_rock = Deck::default().replacing(&cat, 1, 52).unwrap();
    let rec_sock = Deck::default()
        .replacing(&cat, exegp_compat::L, 120)
        .unwrap();
    for decks in [
        [
            healer,
            shielded.replacing(&cat, exegp_compat::L, 120).unwrap(),
        ],
        [multi_rock, rec_sock],
    ] {
        let mut b_rec = Battle::preview(&cat, decks, 0x0004, 0).unwrap();
        assert_eq!(b_rec.state().gauges, Some([0, 0]));
        assert!(b_rec.advance().is_ok());
    }

    // Multi-hit in ordinary slot: Barrier absorbs all hits at once; unblocked deals AP * hits and +5 gauge once.
    let multi = Deck::default()
        .replacing(&cat, 1, 52)
        .unwrap()
        .replacing(&cat, 3, 77)
        .unwrap();
    let bar_only = Deck::default().replacing(&cat, 1, 145).unwrap();
    let mut b2 = Battle::preview(&cat, [multi, bar_only], 0xe2ea, 0).unwrap();
    assert!(matches!(
        b2.advance().unwrap().action,
        Action::Program(_, Impact::Barrier)
    ));
    let absorbed = b2.advance().unwrap();
    assert!(matches!(
        absorbed.action,
        Action::Program(_, Impact::Absorbed)
    ));
    assert_eq!(absorbed.after.health.navis, [500, 500]);
    assert_eq!(absorbed.after.barriers, [false; 2]);
    let hit = b2.advance().unwrap();
    assert!(matches!(hit.action, Action::Program(_, Impact::Multi(3))));
    assert_eq!(hit.after.health.navis, [500, 350]);
    assert_eq!(hit.after.gauges, Some([15, 15]));

    // Multi-hit in manual R/L socket: chip 53 (4 x 20 = 80) deals 80 damage to Navi only.
    let sock_multi = Deck::default()
        .replacing(&cat, exegp_compat::L, 53)
        .unwrap();
    let target = Deck::default().replacing(&cat, 1, 19).unwrap();
    let mut b3 = Battle::preview(&cat, [sock_multi, target], 0xe2ea, 0).unwrap();
    while b3.state().gauges != Some([50, 50]) {
        b3.advance().unwrap();
    }
    let before_hp = b3.state().health.navis[1];
    let entry = b3.press(Socket::L).unwrap();
    assert_eq!(
        entry.action,
        Action::SlotIn {
            side: Side::Left,
            slot: Socket::L,
            outcome: SlotOutcome::Insert,
        }
    );
    let satk = b3.advance().unwrap();
    assert!(matches!(
        satk.action,
        Action::SlotAttack {
            side: Side::Left,
            slot: Socket::L,
            chip: 53,
            impact: Impact::Multi(4),
        }
    ));
    assert_eq!(satk.after.health.navis[1], before_hp - 80);
}

#[test]
fn elemental_single_hit_programs_and_sockets_scale_additively_across_navis() {
    let cat = catalog(500);

    // 2.2x (same-element + weakness): ElecMan uses ZapRing3 (68, AP 60, Elec, Rear) vs IceMan.
    let elec = Deck::default()
        .replacing(&cat, 0, 210)
        .unwrap()
        .replacing(&cat, 1, 68)
        .unwrap();
    let ice_targets = [(0, 208), (1, 19), (3, 19), (6, 19), (7, 19)]
        .into_iter()
        .fold(Deck::default(), |d, (s, id)| {
            d.replacing(&cat, s, id).unwrap()
        });
    let mut b = Battle::preview(&cat, [elec, ice_targets], 0xe2ea, 0).unwrap();
    let hit = b.advance().unwrap();
    assert_eq!(hit.after.health.navis, [450, 360]);
    assert_eq!(hit.after.health.programs[1], [300, 300, 160]);

    // 1.6x (same-element only): ElecMan uses ZapRing3 (68) vs WoodMan -> 100 damage.
    let wood_targets = ice_targets.replacing(&cat, 0, 211).unwrap();
    let mut b2 = Battle::preview(&cat, [elec, wood_targets], 0xe2ea, 0).unwrap();
    let hit2 = b2.advance().unwrap();
    assert_eq!(hit2.after.health.navis, [450, 500]);
    assert_eq!(hit2.after.health.programs[1], [300, 300, 200]);

    // 1.6x (weakness only): Roll uses Water chip 8 (AP 20, Water, Rear) vs FireMan -> 40 damage.
    let roll_w = Deck::default()
        .replacing(&cat, 0, 201)
        .unwrap()
        .replacing(&cat, 1, 8)
        .unwrap();
    let fire_targets = ice_targets.replacing(&cat, 0, 209).unwrap();
    let mut b3 = Battle::preview(&cat, [roll_w, fire_targets], 0xe2ea, 0).unwrap();
    let hit3 = b3.advance().unwrap();
    assert_eq!(hit3.after.health.navis, [400, 460]);
    assert_eq!(hit3.after.health.programs[1], [300, 300, 260]);

    // 2.2x in R/L socket: ElecMan L = 68 pressed after turn-6 selection (gauge 50) against IceMan -> 140 damage.
    let elec_sock = Deck::default()
        .replacing(&cat, 0, 210)
        .unwrap()
        .replacing(&cat, exegp_compat::L, 68)
        .unwrap();
    let ice_empty = Deck::default().replacing(&cat, 0, 208).unwrap();
    let mut b4 = Battle::preview(&cat, [elec_sock, ice_empty], 0xe2ea, 0).unwrap();
    while b4.state().gauges != Some([50, 50]) {
        b4.advance().unwrap();
    }
    let before_hp = b4.state().health.navis[1];
    let entry = b4.press(Socket::L).unwrap();
    assert_eq!(
        entry.action,
        Action::SlotIn {
            side: Side::Left,
            slot: Socket::L,
            outcome: SlotOutcome::Insert,
        }
    );
    let satk = b4.advance().unwrap();
    assert!(matches!(
        satk.action,
        Action::SlotAttack {
            side: Side::Left,
            slot: Socket::L,
            chip: 68,
            ..
        }
    ));
    assert_eq!(satk.after.health.navis[1], before_hp - 140);
}

#[test]
#[ignore = "local GP ROM"]
fn r43_through_r46_cover_all_190_chips_and_49_navis() {
    let cat = Catalog::read(
        &std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap(),
    )
    .unwrap();
    let mut saw_badmed = false;
    let mut saw_deleted = false;
    let mut saw_jealousy = false;
    let mut saw_mindcontrol = false;
    let mut saw_buff = false;
    let mut saw_gauge = false;
    let mut saw_evasion = false;
    let mut saw_wind = false;
    let mut saw_defense_set = false;
    let mut saw_defense_hit = false;
    let mut saw_countered = false;
    let mut saw_paralyzed = false;
    let mut saw_slot6 = false;
    let mut saw_ai_slotin = false;
    let mut seen_navis = std::collections::BTreeSet::new();

    for fixture in [
        include_str!("fixtures/exegp-r43.json"),
        include_str!("fixtures/exegp-r44.json"),
        include_str!("fixtures/exegp-r45.json"),
        include_str!("fixtures/exegp-r46.json"),
    ] {
        let rows: Vec<serde_json::Value> = serde_json::from_str(fixture).unwrap();
        for row in rows {
            let decks = ["left", "right"].map(|key| {
                let ids: Vec<u8> = serde_json::from_value(row[key].clone()).unwrap();
                seen_navis.insert(ids[0]);
                ids.into_iter()
                    .enumerate()
                    .fold(Deck::default(), |d, (s, id)| d.replacing(&cat, s, id).unwrap())
            });
            let seed = u16::from_str_radix(row["seed"].as_str().unwrap(), 16).unwrap();
            let field = row.get("field").and_then(|v| v.as_u64()).unwrap_or(0) as u8;
            let mut b = Battle::preview(&cat, decks, seed, field).unwrap();
            let stop = loop {
                match b.advance() {
                    Ok(ev) => match ev.action {
                        Action::Program(_, impact) | Action::SlotAttack { impact, .. } => {
                            match impact {
                                Impact::BadMed => saw_badmed = true,
                                Impact::Deleted { slot: Some(_) } => saw_deleted = true,
                                Impact::Jealousy { destroyed } if destroyed > 0 => {
                                    saw_jealousy = true
                                }
                                Impact::MindControl => saw_mindcontrol = true,
                                Impact::Buff { .. } => saw_buff = true,
                                Impact::Gauge { .. } => saw_gauge = true,
                                Impact::Evasion { .. } => saw_evasion = true,
                                Impact::Wind { blown: true } => saw_wind = true,
                                Impact::DefenseSet => saw_defense_set = true,
                                Impact::DefenseHit { .. } => saw_defense_hit = true,
                                Impact::Countered => saw_countered = true,
                                Impact::Paralyzed => saw_paralyzed = true,
                                _ => {}
                            }
                        }
                        Action::Defense { .. } => saw_slot6 = true,
                        Action::Navi {
                            outcome: NaviOutcome::Paralyzed,
                            ..
                        } => saw_paralyzed = true,
                        Action::Navi {
                            outcome: NaviOutcome::Countered,
                            ..
                        } => saw_countered = true,
                        Action::SlotIn {
                            side: Side::Right,
                            outcome: SlotOutcome::Insert,
                            ..
                        } => saw_ai_slotin = true,
                        _ => {}
                    },
                    Err(stop) => break stop,
                }
            };
            assert!(
                matches!(stop, Stop::KnockedOut(_) | Stop::Decided(_)),
                "case {} stopped unexpectedly: {stop:?}",
                row["id"]
            );
        }
    }
    assert!(seen_navis.len() >= 42);
    let missing: Vec<&str> = [
        ("badmed", saw_badmed),
        ("deleted", saw_deleted),
        ("jealousy", saw_jealousy),
        ("mindcontrol", saw_mindcontrol),
        ("buff", saw_buff),
        ("gauge", saw_gauge),
        ("evasion", saw_evasion),
        ("wind", saw_wind),
        ("defense_set", saw_defense_set),
        ("defense_hit", saw_defense_hit),
        ("countered", saw_countered),
        ("paralyzed", saw_paralyzed),
        ("slot6", saw_slot6),
        ("ai_slotin", saw_ai_slotin),
    ]
    .into_iter()
    .filter_map(|(name, ok)| (!ok).then_some(name))
    .collect();
    assert!(missing.is_empty(), "missing mechanics in R43-R46: {missing:?}");
}

#[test]
fn pvp_mode_disables_ai_slot_in_and_allows_both_sides_manual_presses() {
    let cat = catalog(500);
    let left = socket_deck(&cat, 4, 9);
    let right = socket_deck(&cat, 16, 1);

    // In PvP mode, the right side never auto-triggers AI Slot-In even at 100% gauge.
    let mut passive = Battle::preview_pvp(&cat, [left, right], 0xe2ea, 0).unwrap();
    assert_eq!(passive.state().gauges, Some([0, 0]));
    while let Ok(ev) = passive.advance() {
        assert!(
            !matches!(ev.action, Action::SlotIn { .. }),
            "PvP mode must not auto-trigger AI Slot-In"
        );
    }

    // Both Left and Right can manually Slot-In independently and simultaneously.
    let mut pvp = Battle::preview_pvp(&cat, [left, right], 0xe2ea, 0).unwrap();
    // Advance until both sides reach gauge >= 60.
    while pvp.state().gauges.unwrap()[0] < 60 {
        pvp.advance().unwrap();
    }
    assert!(pvp.can_press_side(Side::Left, Socket::R));
    assert!(pvp.can_press_side(Side::Right, Socket::L));

    // Right side manually presses L first!
    let r_entry = pvp.press_side(Side::Right, Socket::L).unwrap();
    assert!(matches!(
        r_entry.action,
        Action::SlotIn {
            side: Side::Right,
            slot: Socket::L,
            ..
        }
    ));
    assert_eq!(r_entry.after.gauges.unwrap()[1], 0);
    // Left side can simultaneously press R before resolving!
    assert!(pvp.can_press_side(Side::Left, Socket::R));
    let l_entry = pvp.press_side(Side::Left, Socket::R).unwrap();
    assert!(matches!(
        l_entry.action,
        Action::SlotIn {
            side: Side::Left,
            slot: Socket::R,
            ..
        }
    ));
    assert_eq!(l_entry.after.gauges.unwrap()[0], 0);
    // Subsequent advance resolves the queued Slot-In attack(s) cleanly to KO/Decision.
    let mut saw_slot_attack = false;
    loop {
        match pvp.advance() {
            Ok(ev) => {
                if matches!(ev.action, Action::SlotAttack { .. }) {
                    saw_slot_attack = true;
                }
            }
            Err(Stop::KnockedOut(_)) | Err(Stop::Decided(_)) => break,
            Err(other) => panic!("unexpected PvP stop: {other:?}"),
        }
    }
    assert!(saw_slot_attack || matches!(r_entry.action, Action::SlotIn { outcome: SlotOutcome::Short, .. }));
}

#[test]
fn pvp_tie_break_uses_single_draw_and_press_both_is_left_first() {
    let cat = catalog(500);

    // P1-1: MegaMan empty mirror, PvP, seed 0000 -> turn 10 tie word 4EA9 draws once to 314D (odd => Right wins).
    let mut b = Battle::preview_pvp(&cat, [Deck::default(); 2], 0x0000, 0).unwrap();
    let stop = loop {
        match b.advance() {
            Ok(_) => {}
            Err(stop) => break stop,
        }
    };
    assert_eq!(stop, Stop::KnockedOut(Side::Left));

    // P1-2: Simultaneous PvP press_both evaluates Left first (matching A89J 0x08028E1C).
    let r4 = Deck::default().replacing(&cat, exegp_compat::R, 4).unwrap();
    let mut sim = Battle::preview_pvp(&cat, [r4; 2], 0xe2ea, 0).unwrap();
    while sim.state().gauges != Some([20, 20]) {
        sim.advance().unwrap();
    }
    assert_eq!(sim.state().word, Some(0x1534));
    let [first, second] = sim.press_both(Socket::R, Socket::R).unwrap();
    assert_eq!(
        first.action,
        Action::SlotIn {
            side: Side::Left,
            slot: Socket::R,
            outcome: SlotOutcome::Short
        }
    );
    assert_eq!(
        second.action,
        Action::SlotIn {
            side: Side::Right,
            slot: Socket::R,
            outcome: SlotOutcome::Insert
        }
    );
}

#[test]
fn legacy_try_predict_barrier_protects_mirror_navi() {
    use exegp_compat::battle::turn::Turn;
    let cat = catalog(500);
    let left = Deck::default().replacing(&cat, 1, 145).unwrap();
    let turn = Turn::neutral_preview(&cat, [left, Deck::default()], 0xe2ea)
        .unwrap()
        .unwrap();
    let after_bar = turn.try_predict().unwrap().next;
    assert!(after_bar.barrier_active(Side::Left));
    assert_eq!(after_bar.active_defense_chip(Side::Left), Some(145));
    let (after_navi, side, impact, _) = after_bar.mirror_navi([false; 2]).unwrap();
    assert_eq!(side, Side::Right);
    assert_eq!(impact, Impact::Absorbed);
    assert_eq!(after_navi.hp()[0], 500);
    assert!(!after_navi.barrier_active(Side::Left));
}

#[test]
#[ignore = "local GP ROM"]
fn slot6_resets_when_a_second_timebomb_is_inserted_via_slot_in() {
    let cat = Catalog::read(
        &std::fs::read(std::env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap(),
    )
    .unwrap();
    let left = Deck::default()
        .replacing(&cat, 1, 97)
        .unwrap()
        .replacing(&cat, exegp_compat::R, 95)
        .unwrap();
    let mut b = Battle::preview(&cat, [left, Deck::default()], 0x0010, 0).unwrap();
    // Advance until first TimeBomb (97) fires at Slot-6.
    loop {
        let ev = b.advance().unwrap();
        if matches!(ev.action, Action::Defense { chip: 97, .. }) {
            break;
        }
    }
    assert_eq!(b.state().gauges.unwrap()[0], 20);
    assert_eq!(b.state().word, Some(0x0a6b));
    let entry = b.press(Socket::R).unwrap();
    assert_eq!(
        entry.action,
        Action::SlotIn {
            side: Side::Left,
            slot: Socket::R,
            outcome: SlotOutcome::Insert
        }
    );
    let install = b.advance().unwrap();
    assert!(matches!(
        install.action,
        Action::SlotAttack {
            chip: 95,
            impact: Impact::DefenseSet,
            ..
        }
    ));
    let trigger = b.advance().unwrap();
    assert!(
        matches!(trigger.action, Action::Defense { chip: 95, .. }),
        "second TimeBomb must fire instead of being swallowed by slot6_done: {:?}",
        trigger.action
    );
}
