use saito_gp_battle::{
    Action, Battle, Catalog, Deck, Error, Health, Impact, PredictionError, Side, Stop, TurnError,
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
    let mut rom = vec![0; 0x800000];
    rom[0xac..0xb0].copy_from_slice(b"A89J");
    for id in 0..249 {
        let addr = 0x2a6248 + 4 * id;
        rom[addr..addr + 4].copy_from_slice(&0x08140000u32.to_le_bytes());
    }
    rom[0x140000..0x140004].copy_from_slice(&[11, 0, 1, 0x80]);
    for (id, hp, sp, ap, effect, accuracy, defense) in [
        (200, 500, 30, 50, 0x10, 97, 89),
        (239, right_hp, 50, 30, 0, 70, 75),
        (4, 40, 180, 30, 0x10, 112, 0),
        (5, 70, 100, 50, 0x10, 115, 0),
        (8, 40, 160, 20, 0x2010, 112, 0),
        (30, 130, 90, 90, 0x2030, 69, 0),
        (184, 10, 60, 0, 0xe1, 100, 0),
        (31, 130, 90, 90, 0x4030, 68, 0),
        (52, 120, 160, 20, 10, 89, 0),
        (68, 120, 100, 60, 0x4010, 85, 0),
        (119, 80, 130, 50, 0xd0, 100, 0),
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
    let unknown = left.replacing(&cat, 1, 52).unwrap();
    let lethal = left.replacing(&cat, 1, 4).unwrap();
    for (cat, decks, reason) in [
        (
            cat.clone(),
            [unknown, right],
            PredictionError::Battle(Error::UnsupportedChip(52)),
        ),
        (
            catalog(30),
            [lethal, right],
            PredictionError::LethalHit(Side::Right),
        ),
        (
            cat,
            [lethal, Deck::default()],
            PredictionError::NoLivingTarget(Side::Right),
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
            hit: false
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
