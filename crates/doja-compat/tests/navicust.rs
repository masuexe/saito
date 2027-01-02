use doja_compat::{
    Game, ScratchPad,
    animation::AnimationBank,
    pon::{
        session::{Build, Control, Rules},
        wire::LEGACY_BUILD_LEN,
    },
};

#[test]
#[ignore = "requires SAITO_PON_SP and SAITO_LON_SP"]
fn mobile_programs_follow_each_titles_table() {
    for (game, var, badge, hp, attack, shirt) in [
        (Game::Pon, "SAITO_PON_SP", 22, 23, 16, 8),
        (Game::Lon, "SAITO_LON_SP", 18, 25, 19, 9),
    ] {
        let bytes = std::fs::read(std::env::var_os(var).unwrap()).unwrap();
        let sp = ScratchPad::open(&bytes).unwrap();
        let rules = Rules::read(&sp, &AnimationBank::read(&sp).unwrap()).unwrap();
        let table = &rules.navicust;
        let base = Build {
            folder: rules.catalog().starter().unwrap(),
            hp: 501,
            attack_level: 2,
            navicust: Default::default(),
        };
        assert_eq!(base.stored().len(), LEGACY_BUILD_LEN);
        assert_eq!(Build::decode(&rules, &base.stored()), Some(base.clone()));
        let equip = |ids: &[usize]| {
            ids.iter()
                .fold(base.navicust, |v, &id| table.equip(v, id).unwrap())
        };
        let gear = equip(&[badge, hp, shirt]);
        assert!(table.equip(gear, shirt).is_none());
        let e = table.effects(gear).unwrap();
        assert_eq!((e.used, e.hp(501), e.limits.mega, e.hand), (12, 300, 6, 6));
        assert_eq!(gear.without(hp), Some(equip(&[badge, shirt])));
        assert_eq!(table.cost(13), None);
        let custom = table.effects(equip(&[1, 1])).unwrap();
        assert_eq!(custom.hand, if game == Game::Lon { 8 } else { 9 });
        let e = table
            .effects(equip(&[attack, attack, attack + 1, attack + 1]))
            .unwrap();
        assert_eq!((e.attack(2), e.charge), (4, 3));
        let e = table.effects(equip(&[2, 4])).unwrap();
        assert_eq!((e.limits.mega, e.limits.giga), (6, 2));
        let a = Build {
            navicust: gear,
            ..base.clone()
        };
        assert_eq!(Build::decode(&rules, &a.stored()), Some(a.clone()));
        for tail in [[0, 1, 0], [255, 0, 0], [2, 2, 2], [14, 0, 0]] {
            let mut bad = base.encode();
            bad[LEGACY_BUILD_LEN..][..3].copy_from_slice(&tail);
            assert!(Build::decode(&rules, &bad).is_none());
        }
        let b = Build {
            navicust: equip(&[attack + 3, if game == Game::Pon { 15 } else { 24 }]),
            ..base.clone()
        };
        let mut session = rules.start([a, b], [721, 722]).unwrap();
        assert_eq!(session.duel().hp(), [300, 501]);
        assert_eq!(session.duel().forms()[1].charge_ticks(), 18);
        assert_eq!(session.selections()[0].hand.slots().len(), 6);
        assert_eq!(session.selections()[1].can_add(), game == Game::Pon);
        let before = session.selections()[1].hand.clone();
        session.step([Control::Wait, Control::Add]);
        assert_eq!(before == session.selections()[1].hand, game == Game::Lon);
        assert!(!session.selections()[1].can_add());
        assert!(!session.selections()[1].ready());
    }
}
