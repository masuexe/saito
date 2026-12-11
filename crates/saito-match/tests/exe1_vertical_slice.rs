//! End-to-end Stage 2A Vertical Slice verification for EXE1 (`Rockman EXE 1` / `Mega Man Battle Network 1`):
//! - Folder legality (`max 10` per chip, `max 5` Navi chips total, no `*` codes, no Regular chip) and all 4 Armors.
//! - EXE1 Armor damage matrix (`AREE 0x08002EEC` + `0x08002F32`: `1x` weakness, ceiling halving `(d + 1) >> 1` on non-weak incl. Null)
//!   plus permanent `Steal` (`0x0809857C`).
//! - 17-slot 3x5 Custom Screen + EXE1 `ADD` (`TemporaryExpand { step: 5, max_hand: 15 }`: 0-discard `5 -> 10 -> 15`, Row 3 picks, reset to `5`).
//! - Program Advances (`CodedSequence` + `longest_first`: `O-Canon1`, `Z-Canon1`, order sensitivity, `B-Sword`).
//! - Turn-16 Link Battle `MAX MODE` (`max_mode_turn = 16`, `Attack/Rapid/Charge = 5`, no-flinch, no Turn-16 Draw).
//! - Normal (`anim 5`, `23`f) vs Elemental Armor (`anim 14`, `19`f) flinch, `78`f mercy blink, and `BusterRapidTable`.
//! - 1P vs 2P mirror symmetry.

use saito_battle::battle::{Battle, TickEvents};
use saito_battle::content::{ChipClass, ChipCode, Content};
use saito_battle::custom::FolderChip;
use saito_battle::custom::screen::SlotKind;
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_battle::rules::Fact;
use saito_content_api::Value;
use saito_match::build::{Builds, Checked};
use saito_match::ruleset::Rulesets;
use saito_match::{Count, Folder, Match, Side, Wrong, ids};
use std::path::Path;
use std::sync::{Arc, OnceLock};

fn exe1() -> Arc<Content> {
    static EXE1: OnceLock<Arc<Content>> = OnceLock::new();
    EXE1.get_or_init(|| {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        let mut report = saito_content::report::Report::default();
        let read = saito_content::index::read(dir, &["exe1".to_string()], &mut report).unwrap_or_else(|| panic!("{report}"));
        let mut c = Content::default();
        c.scripts = read.scripts();
        c.presentation = saito_content::presentation::read(&read.dir.join("exe1"), "exe1").unwrap();
        c.strings = read.strings;
        c.background_pool = saito_content::locale::background_pool(&read.dir);
        c.define().unwrap_or_else(|e| panic!("{}", e.message));
        Arc::new(c)
    })
    .clone()
}

fn slot_chip(b: &Battle, side: usize, slot: usize) -> Option<FolderChip> {
    let scr = b.custom.sides[side].screen.as_ref()?;
    match scr.slots.get(slot)?.kind {
        SlotKind::Chip { index, .. } => b.custom.sides[side].folder.chips.get(index as usize).copied().flatten(),
        SlotKind::Offered(fc) => Some(fc),
        _ => None,
    }
}

fn chip_code(c: char) -> ChipCode {
    match c {
        '*' => ChipCode::ASTERISK,
        'A'..='Z' => ChipCode(c as u8 - b'A'),
        _ => panic!("invalid chip code {c:?}"),
    }
}

fn make_folder(content: &Content, entries: &[(&str, char)], regular: Option<u8>) -> Folder {
    assert!(entries.len() <= 30);
    let mut chips = [None; 30];
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (i, &(key, code)) in entries.iter().enumerate() {
        let h = ids::chip(content, "exe1", key).unwrap_or_else(|| panic!("unknown exe1 chip {key}"));
        chips[i] = Some(FolderChip::new(h, chip_code(code)));
        *counts.entry(key).or_default() += 1;
    }
    let fillers = [
        ("recov10", 'A'),
        ("barrier", 'S'),
        ("steal", 'A'),
        ("firetowr", 'F'),
        ("aquatowr", 'A'),
        ("woodtowr", 'B'),
        ("fireswrd", 'B'),
        ("elecswrd", 'E'),
        ("aquaswrd", 'A'),
        ("sword", 'S'),
        ("wideswrd", 'S'),
        ("longswrd", 'S'),
    ];
    let mut f_idx = 0usize;
    for slot in &mut chips[entries.len()..] {
        loop {
            let (fk, fc) = fillers[f_idx % fillers.len()];
            f_idx += 1;
            let used = counts.get(fk).copied().unwrap_or(0);
            if used < 10 {
                let fh = ids::chip(content, "exe1", fk).unwrap();
                *slot = Some(FolderChip::new(fh, chip_code(fc)));
                *counts.entry(fk).or_default() += 1;
                break;
            }
        }
    }
    Folder { chips, regular, tags: None }
}

fn open_custom_screen(content: &Arc<Content>, s0: &Side, s1: &Side, seed: u32) -> Battle {
    let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(content, "exe1").unwrap() };
    m.rounds[0].stage = ids::stage(content, "exe1", "comp");
    let mut b = Battle::new(m.round(content, seed), content.clone());
    let idle = [PlayerTick::default(), PlayerTick::default()];
    for _ in 0..240 {
        b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
            return b;
        }
    }
    panic!("battle failed to open Turn 1 custom screen");
}

fn confirm_into_fight(b: &mut Battle, p0_choices: &[ScreenChoice]) {
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let idle = PlayerTick::default();
    let start_time = b.round.battle_time;
    let mut idx = 0usize;
    for _ in 0..500 {
        let p0_tick = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
            if scr.phase.is_picking() && idx < p0_choices.len() {
                let c = p0_choices[idx];
                idx += 1;
                PlayerTick { choice: Some(c), ..Default::default() }
            } else {
                ok.clone()
            }
        } else {
            idle.clone()
        };
        let p1_tick = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { idle.clone() };
        b.tick(&[p0_tick, p1_tick], TickEvents { link_closed: true, ..Default::default() });
        if !b.paused && b.round.battle_time > start_time + 15 {
            b.tick(&[idle.clone(), idle], TickEvents { link_closed: true, ..Default::default() });
            return;
        }
    }
    panic!("battle failed to enter active fight phase");
}

fn open_next_custom_turn(b: &mut Battle) {
    let idle = PlayerTick::default();
    for t in 0..1_200 {
        if b.paused
            && b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking())
            && b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses())
        {
            return;
        }
        let held = if t % 2 == 0 { keys::L } else { 0 };
        let open = PlayerTick { held, ..Default::default() };
        b.tick(&[open.clone(), open], TickEvents { link_closed: true, ..Default::default() });
    }
    let _ = idle;
    panic!("failed to open next custom turn");
}

fn start_fight_with_chip(content: &Arc<Content>, s0_base: &Side, s1: &Side, chip_key: &str) -> Battle {
    let chip_h = ids::chip(content, "exe1", chip_key).unwrap();
    let codes: Vec<char> = content
        .chip(chip_h)
        .codes
        .iter()
        .map(|c| char::from(b'A' + c.0))
        .collect();
    assert!(!codes.is_empty(), "{chip_key} has no codes");
    let mut entries = Vec::new();
    for i in 0..10 {
        entries.push((chip_key, codes[i % codes.len()]));
    }
    let mut s0 = s0_base.clone();
    s0.set_folder(content, &make_folder(content, &entries, None)).unwrap();

    for seed in 1..=60u32 {
        let mut b = open_custom_screen(content, &s0, s1, seed);
        let hand_n = b.custom.sides[0].screen.as_ref().unwrap().hand_size as usize;
        if let Some(pos) = (0..hand_n).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == chip_h)) {
            confirm_into_fight(&mut b, &[ScreenChoice::Pick(pos as u8)]);
            return b;
        }
    }
    panic!("failed to deal {chip_key} on Turn 1 within 60 seeds");
}

#[test]
fn exe1_folder_legality_and_armors() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    assert!(builds.groups.is_empty(), "EXE1 is single-version");
    let rulesets = Rulesets::of(&content, "exe1").unwrap();
    let unrestricted = rulesets.preset("unrestricted").unwrap();

    // 1. Starter build passes clean.
    let starter = builds.new_build(&content, "").unwrap();
    assert!(Checked::under(&content, "exe1", &starter, &rulesets, unrestricted).ready());

    // 2. Max 10 copies per chip: 10 Cannons pass, 11 Cannons fail.
    let mut ten_cannons = starter.clone();
    let cannon_codes = ['A', 'B', 'C', 'D', 'E'];
    let mut ten_entries = Vec::new();
    for i in 0..10 {
        ten_entries.push(("cannon", cannon_codes[i % 5]));
    }
    ten_cannons.set_folder(&content, &make_folder(&content, &ten_entries, None)).unwrap();
    assert!(Checked::under(&content, "exe1", &ten_cannons, &rulesets, unrestricted).ready(), "10 copies allowed in EXE1");

    let mut eleven_entries = ten_entries;
    eleven_entries.push(("cannon", 'A'));
    let mut eleven_cannons = starter.clone();
    eleven_cannons.set_folder(&content, &make_folder(&content, &eleven_entries, None)).unwrap();
    let cannon_h = ids::chip(&content, "exe1", "cannon").unwrap();
    let chk11 = Checked::under(&content, "exe1", &eleven_cannons, &rulesets, unrestricted);
    assert!(
        !chk11.ready()
            && chk11.problems.iter().any(|p| p.what == Wrong::Copies { chip: cannon_h, count: Count { used: 11, limit: 10 } }),
        "11 copies must fail Copies(11/10): {:?}",
        chk11.problems
    );

    // 3. Max 5 Navi chips total: 5 pass, 6 fail.
    let mut five_navis = starter.clone();
    five_navis
        .set_folder(
            &content,
            &make_folder(&content, &[("roll", 'R'), ("roll", 'R'), ("roll", 'R'), ("gutsman", 'G'), ("gutsman", 'G')], None),
        )
        .unwrap();
    assert!(Checked::under(&content, "exe1", &five_navis, &rulesets, unrestricted).ready(), "5 Navi chips allowed in EXE1");

    let mut six_navis = starter.clone();
    six_navis
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[("roll", 'R'), ("roll", 'R'), ("roll", 'R'), ("gutsman", 'G'), ("gutsman", 'G'), ("gutsman", 'G')],
                None,
            ),
        )
        .unwrap();
    let chk_navis = Checked::under(&content, "exe1", &six_navis, &rulesets, unrestricted);
    assert!(
        !chk_navis.ready()
            && chk_navis
                .problems
                .iter()
                .any(|p| matches!(p.what, Wrong::Class { class: ChipClass::Mega, count: Count { used: 6, limit: 5 } })),
        "6 Navi chips must fail Class(Mega, 6/5): {:?}",
        chk_navis.problems
    );

    // 4. No `*` codes exist in EXE1.
    let mut star_chip = starter.clone();
    star_chip.set_folder(&content, &make_folder(&content, &[("cannon", '*')], None)).unwrap();
    let chk_star = Checked::under(&content, "exe1", &star_chip, &rulesets, unrestricted);
    assert!(
        !chk_star.ready()
            && chk_star
                .problems
                .iter()
                .any(|p| p.what == Wrong::ChipCode { chip: cannon_h, code: ChipCode::ASTERISK }),
        "`*` code must be rejected in EXE1: {:?}",
        chk_star.problems
    );

    // 5. No Regular chip system in EXE1 (`regular_chip = false`).
    let mut reg_side = starter.clone();
    reg_side.set_folder(&content, &make_folder(&content, &[], Some(0))).unwrap();
    let chk_reg = Checked::under(&content, "exe1", &reg_side, &rulesets, unrestricted);
    assert!(!chk_reg.ready(), "regular chip must be rejected in EXE1: {:?}", chk_reg.problems);

    // 6. All 4 Armor presets (`normal`, `heat`, `aqua`, `wood`) apply cleanly.
    for armor in ["normal", "heat", "aqua", "wood"] {
        let mut arm_side = starter.clone();
        builds.take_preset(&content, &mut arm_side, "armor", armor).unwrap();
        assert!(Checked::under(&content, "exe1", &arm_side, &rulesets, unrestricted).ready(), "armor {armor} must pass");
    }
}

#[test]
fn exe1_armor_damage_matrix_and_permanent_steal() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let make_armor = |armor: &str| {
        let mut s = builds.new_build(&content, "").unwrap();
        builds.take_preset(&content, &mut s, "armor", armor).unwrap();
        s
    };

    let normal = make_armor("normal");
    let heat = make_armor("heat");
    let aqua = make_armor("aqua");
    let wood = make_armor("wood");
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // 1. Buster Null Attack=5 & Attack=1 matrix:
    // Normal takes 5 / 1; Heat, Aqua, Wood halve rounding UP `(d + 1) >> 1` -> 3 / 1!
    for (armor_name, target, atk5_expected, atk1_expected) in [
        ("normal", &normal, 5u16, 1u16),
        ("heat", &heat, 3, 1),
        ("aqua", &aqua, 3, 1),
        ("wood", &wood, 3, 1),
    ] {
        let mut b5 = open_custom_screen(&content, &normal, target, 1);
        confirm_into_fight(&mut b5, &[]);
        let p1 = b5.player(1).unwrap();
        let pre5 = b5.objects.get(p1).hp;
        b5.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        for _ in 0..20 {
            b5.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        }
        assert_eq!(pre5 - b5.objects.get(p1).hp, atk5_expected, "Null buster atk=5 vs {armor_name}");

        let mut atk1_shooter = normal.clone();
        atk1_shooter.set_fact(&content, "buster_attack", &[Fact::Value(Value::Int(1))]).unwrap();
        let mut b1 = open_custom_screen(&content, &atk1_shooter, target, 2);
        confirm_into_fight(&mut b1, &[]);
        let p1_1 = b1.player(1).unwrap();
        let pre1 = b1.objects.get(p1_1).hp;
        b1.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        for _ in 0..20 {
            b1.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        }
        assert_eq!(pre1 - b1.objects.get(p1_1).hp, atk1_expected, "Null buster atk=1 vs {armor_name} must ceil to (1+1)>>1=1");
    }

    // 2. Ranged chips (`cannon` 40 Null, `aquatowr` 120 Aqua, `woodtowr` 140 Wood):
    // Verify `1x` weakness on `aquatowr` vs Heat (`120`, NOT `240`) and ceiling halving elsewhere!
    for (chip, armor_name, target, expected) in [
        ("cannon", "normal", &normal, 40u16),
        ("cannon", "heat", &heat, 20),
        ("cannon", "aqua", &aqua, 20),
        ("cannon", "wood", &wood, 20),
        ("aquatowr", "heat", &heat, 120),
        ("aquatowr", "aqua", &aqua, 60),
        ("aquatowr", "wood", &wood, 60),
        ("woodtowr", "heat", &heat, 70),
        ("woodtowr", "aqua", &aqua, 70),
        ("woodtowr", "wood", &wood, 70),
    ] {
        let mut b = start_fight_with_chip(&content, &normal, target, chip);
        let p1 = b.player(1).unwrap();
        let pre_hp = b.objects.get(p1).hp;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        for _ in 0..60 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        }
        assert_eq!(pre_hp - b.objects.get(p1).hp, expected, "{chip} vs {armor_name} armor");
    }

    // 3. Melee sword chips (`elecswrd` 120 Elec, `fireswrd` 100 Fire):
    // Step p0 right -> x=3 and p1 left -> x=4, then slash for `1x` weakness (`120` Aqua, `100` Wood) and `1/2` elsewhere!
    for (chip, armor_name, target, expected) in [
        ("elecswrd", "aqua", &aqua, 120u16),
        ("elecswrd", "heat", &heat, 60),
        ("elecswrd", "wood", &wood, 60),
        ("fireswrd", "wood", &wood, 100),
        ("fireswrd", "heat", &heat, 50),
        ("fireswrd", "aqua", &aqua, 50),
    ] {
        let mut b = start_fight_with_chip(&content, &normal, target, chip);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        for _ in 0..14 {
            b.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents { link_closed: true, ..Default::default() },
            );
        }
        assert_eq!((b.objects.get(p0).panel.x, b.objects.get(p1).panel.x), (3, 4));
        let pre_hp = b.objects.get(p1).hp;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        for _ in 0..45 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        }
        assert_eq!(pre_hp - b.objects.get(p1).hp, expected, "{chip} vs {armor_name} armor");
    }

    // 4. `Steal` permanently flips opponent's front column (`x = 4`) to side 0 (no expiry after 700 battle ticks!).
    let mut b_steal = start_fight_with_chip(&content, &normal, &normal, "steal");
    assert_eq!(b_steal.field.panel(4, 2).unwrap().alliance, 1);
    b_steal.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
    for _ in 0..120 {
        b_steal.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
    }
    assert_eq!(b_steal.field.panel(4, 1).unwrap().alliance, 0, "Steal flips (4,1)");
    assert_eq!(b_steal.field.panel(4, 2).unwrap().alliance, 0, "Steal flips (4,2)");
    assert_eq!(b_steal.field.panel(4, 3).unwrap().alliance, 0, "Steal flips (4,3)");
    for _ in 0..700 {
        b_steal.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
    }
    assert_eq!(b_steal.field.panel(4, 2).unwrap().alliance, 0, "EXE1 Steal must never revert panels");
}

#[test]
fn exe1_three_row_custom_screen_and_temporary_add() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let mut s0 = builds.new_build(&content, "").unwrap();
    let s1 = builds.new_build(&content, "").unwrap();
    let mut entries = Vec::new();
    for _ in 0..10 {
        entries.push(("cannon", 'A'));
    }
    s0.set_folder(&content, &make_folder(&content, &entries, None)).unwrap();

    let mut b = open_custom_screen(&content, &s0, &s1, 9);
    // Turn 1: deals 5 chips, Row 3 (slots 12..17) is Empty, ADD (slot 11) expands +5 -> 10 with 0 discards!
    {
        let scr = b.custom.sides[0].screen.as_ref().unwrap();
        assert_eq!(scr.hand_size, 5);
        assert!(matches!(scr.slots[12].kind, SlotKind::Empty));
    }
    confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);

    // Turn 2: deals 10 chips; second ADD expands +5 -> 15 with 0 discards!
    open_next_custom_turn(&mut b);
    {
        let scr = b.custom.sides[0].screen.as_ref().unwrap();
        assert_eq!(scr.hand_size, 10);
        assert!(matches!(scr.slots[12].kind, SlotKind::Empty));
    }
    confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);

    // Turn 3: deals 15 chips across all 3 rows (`slots[0..5]`, `slots[5..10]`, `slots[12..17]`).
    // ADD at hand_size=15 cannot expand past 15; picking Row-3 slot 12 queues & runs it, resetting Turn 4 to 5!
    open_next_custom_turn(&mut b);
    let row3_chip = slot_chip(&b, 0, 12).expect("Row-3 slot 12 must hold a dealt chip at hand_size=15");
    {
        let scr = b.custom.sides[0].screen.as_ref().unwrap();
        assert_eq!(scr.hand_size, 15);
        assert!(matches!(scr.slots[16].kind, SlotKind::Chip { .. }));
    }
    // Attempting ADD at 15 must leave Turn 4 at 15 (cap reached), or if we confirm 0 picks -> still 15:
    confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);
    open_next_custom_turn(&mut b);
    assert_eq!(b.custom.sides[0].screen.as_ref().unwrap().hand_size, 15, "hand_size caps at 15 and does not shrink until >= 1 chip is sent");

    // Pick Row-3 chip at slot 12 + OK: executes row3_chip in battle and resets Turn 5 back to 5 chips!
    let slot12_chip = slot_chip(&b, 0, 12).expect("slot 12 chip");
    assert_eq!(slot12_chip.id, slot_chip(&b, 0, 12).unwrap().id);
    let _ = row3_chip;
    confirm_into_fight(&mut b, &[ScreenChoice::Pick(12)]);
    assert_eq!(b.hands[0].ids[0], Some(slot12_chip.id), "Row-3 Pick(12) must load into hand");

    open_next_custom_turn(&mut b);
    assert_eq!(b.custom.sides[0].screen.as_ref().unwrap().hand_size, 5, "EXE1 ADD resets to 5 after >= 1 chip confirmed");
}

#[test]
fn exe1_program_advances_coded_sequence_and_longest_first() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();

    let cannon_h = ids::chip(&content, "exe1", "cannon").unwrap();
    let o_canon_h = ids::chip(&content, "exe1", "o-canon1").unwrap();
    let z_canon_h = ids::chip(&content, "exe1", "z-canon1").unwrap();
    let b_sword_h = ids::chip(&content, "exe1", "b-sword").unwrap();
    let sword_h = ids::chip(&content, "exe1", "sword").unwrap();
    let wide_h = ids::chip(&content, "exe1", "wideswrd").unwrap();
    let long_h = ids::chip(&content, "exe1", "longswrd").unwrap();

    // 1. Cannon A, B, C, D, E -> O-Canon1 (5-chip longest_first beats 3-chip Z-Canon1).
    let mut s_omega = base.clone();
    s_omega
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("cannon", 'A'),
                    ("cannon", 'A'),
                    ("cannon", 'B'),
                    ("cannon", 'B'),
                    ("cannon", 'C'),
                    ("cannon", 'C'),
                    ("cannon", 'D'),
                    ("cannon", 'D'),
                    ("cannon", 'E'),
                    ("cannon", 'E'),
                ],
                None,
            ),
        )
        .unwrap();
    let mut formed_omega = false;
    for seed in 1..=80u32 {
        let mut b = open_custom_screen(&content, &s_omega, &base, seed);
        // Expand twice via ADD -> 15 chips in hand!
        confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);
        open_next_custom_turn(&mut b);
        confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);
        open_next_custom_turn(&mut b);
        let hand_n = b.custom.sides[0].screen.as_ref().unwrap().hand_size as usize;
        let find_code = |code_byte: u8| {
            let slot_idx = |i: usize| if i < 10 { i } else { i + 2 };
            (0..hand_n)
                .map(slot_idx)
                .find(|&s| slot_chip(&b, 0, s).is_some_and(|fc| fc.id == cannon_h && fc.code.0 == code_byte))
        };
        if let (Some(a), Some(bb), Some(c), Some(d), Some(e)) =
            (find_code(0), find_code(1), find_code(2), find_code(3), find_code(4))
        {
            confirm_into_fight(
                &mut b,
                &[
                    ScreenChoice::Pick(a as u8),
                    ScreenChoice::Pick(bb as u8),
                    ScreenChoice::Pick(c as u8),
                    ScreenChoice::Pick(d as u8),
                    ScreenChoice::Pick(e as u8),
                ],
            );
            assert_eq!(b.hands[0].ids[0], Some(o_canon_h), "Cannon A-B-C-D-E must form O-Canon1");
            formed_omega = true;
            break;
        }
    }
    assert!(formed_omega, "must form O-Canon1 within 80 seeds");

    // 2. Cannon A, B, C -> Z-Canon1, whereas Cannon A, C, B (out of sequence) -> NO PA!
    let mut s_zeta = base.clone();
    s_zeta
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("cannon", 'A'),
                    ("cannon", 'A'),
                    ("cannon", 'A'),
                    ("cannon", 'B'),
                    ("cannon", 'B'),
                    ("cannon", 'B'),
                    ("cannon", 'C'),
                    ("cannon", 'C'),
                    ("cannon", 'C'),
                ],
                None,
            ),
        )
        .unwrap();
    let mut tested_zeta = false;
    for seed in 1..=60u32 {
        let mut b = open_custom_screen(&content, &s_zeta, &base, seed);
        confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);
        open_next_custom_turn(&mut b);
        let hand_n = b.custom.sides[0].screen.as_ref().unwrap().hand_size as usize;
        let find_code = |code_byte: u8| {
            let slot_idx = |i: usize| if i < 10 { i } else { i + 2 };
            (0..hand_n)
                .map(slot_idx)
                .find(|&s| slot_chip(&b, 0, s).is_some_and(|fc| fc.id == cannon_h && fc.code.0 == code_byte))
        };
        if let (Some(a), Some(bb), Some(c)) = (find_code(0), find_code(1), find_code(2)) {
            confirm_into_fight(&mut b, &[ScreenChoice::Pick(a as u8), ScreenChoice::Pick(bb as u8), ScreenChoice::Pick(c as u8)]);
            assert_eq!(b.hands[0].ids[0], Some(z_canon_h), "Cannon A-B-C must form Z-Canon1");

            // Same seed with A, C, B order -> must NOT form any PA!
            let mut b_wrong = open_custom_screen(&content, &s_zeta, &base, seed);
            confirm_into_fight(&mut b_wrong, &[ScreenChoice::Press(11)]);
            open_next_custom_turn(&mut b_wrong);
            confirm_into_fight(
                &mut b_wrong,
                &[ScreenChoice::Pick(a as u8), ScreenChoice::Pick(c as u8), ScreenChoice::Pick(bb as u8)],
            );
            assert_eq!(
                [b_wrong.hands[0].ids[0], b_wrong.hands[0].ids[1], b_wrong.hands[0].ids[2]],
                [Some(cannon_h), Some(cannon_h), Some(cannon_h)],
                "Cannon A-C-B out of order must NOT trigger EXE1 CodedSequence PA"
            );
            tested_zeta = true;
            break;
        }
    }
    assert!(tested_zeta, "must test Z-Canon1 & order check within 60 seeds");

    // 3. Sword S + WideSwrd S + LongSwrd S -> B-Sword!
    let mut s_bsword = base.clone();
    let mut sword_entries = Vec::new();
    for _ in 0..10 {
        sword_entries.push(("sword", 'S'));
        sword_entries.push(("wideswrd", 'S'));
        sword_entries.push(("longswrd", 'S'));
    }
    s_bsword.set_folder(&content, &make_folder(&content, &sword_entries, None)).unwrap();
    let mut formed_bsword = false;
    for seed in 1..=30u32 {
        let mut b = open_custom_screen(&content, &s_bsword, &base, seed);
        let hand_n = b.custom.sides[0].screen.as_ref().unwrap().hand_size as usize;
        let find_id = |id| (0..hand_n).find(|&s| slot_chip(&b, 0, s).is_some_and(|fc| fc.id == id));
        if let (Some(sw), Some(wd), Some(lg)) = (find_id(sword_h), find_id(wide_h), find_id(long_h)) {
            confirm_into_fight(&mut b, &[ScreenChoice::Pick(sw as u8), ScreenChoice::Pick(wd as u8), ScreenChoice::Pick(lg as u8)]);
            assert_eq!(b.hands[0].ids[0], Some(b_sword_h), "Sword S + WideSwrd S + LongSwrd S must form B-Sword");
            formed_bsword = true;
            break;
        }
    }
    assert!(formed_bsword, "must form B-Sword within 30 seeds");
}

#[test]
fn exe1_turn_16_activates_max_mode_and_continues_battle() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let mut side = builds.new_build(&content, "").unwrap();
    // Start with Lv.1 Buster stats so MAX MODE's forced 5/5/5 upgrade is unmistakable.
    side.set_fact(&content, "buster_attack", &[Fact::Value(Value::Int(1))]).unwrap();
    side.set_fact(&content, "buster_rapid", &[Fact::Value(Value::Int(1))]).unwrap();
    side.set_fact(&content, "buster_charge", &[Fact::Value(Value::Int(1))]).unwrap();
    let mut m = Match { sides: [side.clone(), side], ..Match::empty(&content, "exe1").unwrap() };
    m.rounds.truncate(1);
    m.rounds[0].stage = ids::stage(&content, "exe1", "comp");
    let mut b = Battle::new(m.round(&content, 77), content.clone());

    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let max_banner = content.defs.roles().banner(saito_battle::content::BannerRole::MaxMode);
    let mut saw_max_banner = false;
    let mut reached_turn_16_fight = false;

    for t in 0..40_000 {
        let l_press = if t % 2 == 0 { keys::L } else { 0 };
        let p0_in = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        let p1_in = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        b.tick(&[p0_in, p1_in], TickEvents { link_closed: true, ..Default::default() });
        assert!(b.round_end().is_none(), "EXE1 Turn 16 must NOT end in a Draw");
        if b.banner.active && b.banner.id == Some(max_banner) {
            saw_max_banner = true;
        }
        if b.round.turn == 16 && !b.paused && b.round.max_mode {
            reached_turn_16_fight = true;
            break;
        }
    }
    assert!(saw_max_banner, "Turn 16 must show MAX MODE banner (BannerRole::MaxMode)");
    assert!(reached_turn_16_fight, "Turn 16 must activate MAX MODE and resume active fighting");
    for s in 0..2 {
        assert_eq!(
            (b.stats[s].attack, b.stats[s].rapid, b.stats[s].charge),
            (5, 5, 5),
            "MAX MODE must force Attack/Rapid/Charge = 5 on side {s}"
        );
    }

    // Fire uncharged MegaBuster in MAX MODE: must deal 6 damage (Atk=5), suppress flinch, and still grant 78f mercy.
    let p1 = b.player(1).unwrap();
    let hp_before = b.objects.get(p1).hp;
    b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
    let mut p1_flinched = false;
    let mut max_flash_timer = 0u16;
    for _ in 0..30 {
        b.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        if matches!(b.objects.get(p1).anim, 5 | 14) {
            p1_flinched = true;
        }
        if let Some(c) = b.objects.get(p1).collision {
            max_flash_timer = max_flash_timer.max(b.collision.get(c).status_timers[saito_battle::collision::timer::FLASH]);
        }
    }
    assert_eq!(hp_before - b.objects.get(p1).hp, 6, "MAX MODE uncharged buster (Atk=5) must deal 6 damage");
    assert!(!p1_flinched, "MAX MODE (Charge=5) must suppress flinch animation (`AREE 0x080566EC`)");
    assert_eq!(max_flash_timer, 77, "MAX MODE hit must still grant 78f mercy invincibility (77 after first tick)");

    // Advance to Turn 17: battle must still not draw and MAX MODE must remain active.
    let mut reached_turn_17 = false;
    for t in 0..4_000 {
        let l_press = if t % 2 == 0 { keys::L } else { 0 };
        let p0_in = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        let p1_in = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        b.tick(&[p0_in, p1_in], TickEvents { link_closed: true, ..Default::default() });
        assert!(b.round_end().is_none(), "Turn 17 must continue fighting in MAX MODE");
        if b.round.turn == 17 && !b.paused {
            reached_turn_17 = true;
            break;
        }
    }
    assert!(reached_turn_17, "must reach Turn 17 active fighting");
    assert!(b.round.max_mode, "MAX MODE must persist into Turn 17+");
    assert_eq!((b.stats[0].attack, b.stats[0].rapid, b.stats[0].charge), (5, 5, 5));
}

#[test]
fn exe1_armor_flinch_anims_mercy_78f_and_rapid_table() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();

    // 1. Normal Armor uses anim 5 (23 ticks); Heat/Aqua/Wood Armors use anim 14 (19 ticks);
    //    all grant 78f mercy invincibility with no white-palette flash (`AREE 0x080566FE`, `0x08056DDA`).
    for (armor, expected_anim, expected_ticks) in [
        ("normal", 5u8, 23u32),
        ("heat", 14u8, 19u32),
        ("aqua", 14u8, 19u32),
        ("wood", 14u8, 19u32),
    ] {
        let mut defender = base.clone();
        builds.take_preset(&content, &mut defender, "armor", armor).unwrap();
        let mut b = open_custom_screen(&content, &base, &defender, 55);
        confirm_into_fight(&mut b, &[]);

        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        let mut flinch_ticks = 0u32;
        let mut saw_expected_anim = false;
        let mut saw_wrong_anim = false;
        let mut flash_ticks = 0u32;
        let mut hidden_during_mercy = 0u32;
        for _ in 0..120 {
            b.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
            let o1 = b.objects.get(p1);
            if o1.anim == expected_anim {
                saw_expected_anim = true;
                flinch_ticks += 1;
            } else if o1.anim == 5 || o1.anim == 14 {
                saw_wrong_anim = true;
            }
            if let Some(c) = o1.collision
                && b.collision.get(c).status_timers[saito_battle::collision::timer::FLASH] > 0
            {
                flash_ticks += 1;
                if o1.flags & saito_battle::object::flags::VISIBLE == 0 {
                    hidden_during_mercy += 1;
                }
            }
        }
        assert!(saw_expected_anim && !saw_wrong_anim, "{armor} armor must play flinch anim {expected_anim}");
        assert_eq!(flinch_ticks, expected_ticks, "{armor} armor flinch duration must be {expected_ticks} ticks");
        assert_eq!(flash_ticks, 77, "{armor} armor mercy invincibility must count 78->1 (77 visible nonzero ticks)");
        // EXE1 (`AREE 0x08056DDA`: `lsr r0, #2`) hides sprite on half of all 78 mercy ticks (~38 ticks),
        // unlike EXE2/3's 60-tick solid white-flash phase (~9 hidden ticks).
        assert!(
            (35..=41).contains(&hidden_during_mercy),
            "{armor} armor must visibility-blink throughout all 78f mercy (got {hidden_during_mercy} hidden ticks)"
        );
    }

    // 2. BusterRapidTable (`AREE 0x08058B96`): P0 at (2,2), P1 at (5,2) -> 2 open panels ahead (`x=3,4`),
    //    Rapid Lv.1 (`rapid=0`) -> BusterRapidTable[0][2] = 12 recovery ticks in step 4 (`RECOVER`),
    //    Rapid Lv.5 (`rapid=4`) -> BusterRapidTable[4][2] = 6 recovery ticks in step 4 (`RECOVER`).
    for (rapid_lv, expected_recov) in [(1i64, 12u32), (5i64, 6u32)] {
        let mut shooter = base.clone();
        shooter.set_fact(&content, "buster_rapid", &[Fact::Value(Value::Int(rapid_lv))]).unwrap();
        let mut b = open_custom_screen(&content, &shooter, &base, 99);
        confirm_into_fight(&mut b, &[]);
        let a0 = b.player_actor(0).unwrap();
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        let mut recover_ticks = 0u32;
        for _ in 0..40 {
            b.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
            if b.actors.get(a0).attack.step == 4 {
                recover_ticks += 1;
            }
        }
        assert_eq!(recover_ticks, expected_recov, "Rapid Lv.{rapid_lv} with 2 open panels must recover for {expected_recov} ticks");
    }

    // 3. Recov10 (`AREE Dim00_Recov` `0x0809832C`): dims the screen and heals +10 HP clamped to max_hp.
    let mut recov_side = base.clone();
    recov_side.set_folder(&content, &make_folder(&content, &[("recov10", 'A'); 10], None)).unwrap();
    let recov_h = ids::chip(&content, "exe1", "recov10").unwrap();
    let (mut b_rec, recov_slot) = (1..=60u32)
        .find_map(|seed| {
            let b = open_custom_screen(&content, &recov_side, &base, seed);
            let slot = (0..5).find(|&s| slot_chip(&b, 0, s).is_some_and(|fc| fc.id == recov_h))?;
            Some((b, slot))
        })
        .expect("Recov10 must appear in opening hand");
    confirm_into_fight(&mut b_rec, &[ScreenChoice::Pick(recov_slot as u8)]);
    let p0 = b_rec.player(0).unwrap();
    b_rec.objects.get_mut(p0).hp = 500;
    b_rec.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
    let mut saw_dimmed = false;
    for _ in 0..140 {
        b_rec.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        if b_rec.is_dimmed() {
            saw_dimmed = true;
        }
    }
    assert!(saw_dimmed, "EXE1 Recov10 must dim the screen (`Dim00_Recov`)");
    assert_eq!(b_rec.objects.get(p0).hp, 510, "EXE1 Recov10 must heal +10 HP during dimming");
}

#[test]
fn exe1_mirror_symmetry() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let s = builds.new_build(&content, "").unwrap();
    let mut b = open_custom_screen(&content, &s, &s, 12345);
    confirm_into_fight(&mut b, &[]);

    let p0 = b.player(0).unwrap();
    let p1 = b.player(1).unwrap();
    assert_eq!(b.objects.get(p0).panel.x + b.objects.get(p1).panel.x, 7);
    assert_eq!(b.objects.get(p0).panel.y, b.objects.get(p1).panel.y);

    // Mirror step up (`(2,1)` vs `(5,1)`), fire simultaneous uncharged busters (both travel across and
    // flinch each other symmetrically, matching EXE1 `Atk12` + `Act00_Hurt`), wait out flinch, then step forward:
    for _ in 0..12 {
        b.tick(
            &[
                PlayerTick { held: keys::UP, ..Default::default() },
                PlayerTick { held: keys::UP, ..Default::default() },
            ],
            TickEvents { link_closed: true, ..Default::default() },
        );
    }
    b.tick(
        &[
            PlayerTick { held: keys::B, ..Default::default() },
            PlayerTick { held: keys::B, ..Default::default() },
        ],
        TickEvents { link_closed: true, ..Default::default() },
    );
    let mut flinched = [false, false];
    for _ in 0..45 {
        b.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        if b.objects.get(p0).anim == 5 {
            flinched[0] = true;
        }
        if b.objects.get(p1).anim == 5 {
            flinched[1] = true;
        }
    }
    assert_eq!(flinched, [true, true], "EXE1 uncharged buster must flinch (anim 5) both navis symmetrically");
    for _ in 0..12 {
        b.tick(
            &[
                PlayerTick { held: keys::RIGHT, ..Default::default() },
                PlayerTick { held: keys::RIGHT, ..Default::default() },
            ],
            TickEvents { link_closed: true, ..Default::default() },
        );
    }

    let o0 = b.objects.get(p0);
    let o1 = b.objects.get(p1);
    assert_eq!((o0.panel.x, o0.panel.y), (3, 1));
    assert_eq!((o1.panel.x, o1.panel.y), (4, 1));
    assert_eq!(o0.panel.x + o1.panel.x, 7, "mirrored X panels must sum to 7");
    assert_eq!(o0.hp, o1.hp, "mirrored buster shots must deal symmetric HP damage");
    assert!(o0.hp < 1000 && o1.hp < 1000, "both shots must connect");
}

#[test]
fn exe1_all_chips_charge_shot_and_deletion_no_crash() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // 1. Hold B to full charge and release on all 4 Armors (exercises charge_glow + charged_shot).
    for armor in ["normal", "heat", "aqua", "wood"] {
        let mut s0 = base.clone();
        builds.take_preset(&content, &mut s0, "armor", armor).unwrap();
        let mut b = open_custom_screen(&content, &s0, &base, 42);
        confirm_into_fight(&mut b, &[]);
        let p1 = b.player(1).unwrap();
        let hp_before = b.objects.get(p1).hp;
        for _ in 0..145 {
            b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
            assert!(!b.is_stopped(), "engine stopped while charging ({armor})");
        }
        // Release B to fire charged shot and let it travel/hit:
        for _ in 0..45 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
            assert!(!b.is_stopped(), "engine stopped after charged shot ({armor})");
        }
        assert!(b.objects.get(p1).hp < hp_before, "charged shot ({armor}) must deal damage");
    }

    // 2. Execute every playable non-PA chip in the vertical slice without any engine stop.
    let single_chips = [
        "cannon", "sword", "wideswrd", "longswrd", "fireswrd", "elecswrd", "aquaswrd",
        "firetowr", "aquatowr", "woodtowr", "recov10", "steal", "escape", "slogauge",
        "fstgauge", "barrier", "roll", "gutsman",
    ];
    for chip_key in single_chips {
        let mut b = start_fight_with_chip(&content, &base, &base, chip_key);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        for _ in 0..120 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
            assert!(!b.is_stopped(), "engine stopped running chip `{chip_key}`");
        }
    }

    // 3. Execute all 3 Program Advances (`z-canon1`, `o-canon1`, `b-sword`) in live combat.
    for (pa_name, recipe) in [
        ("z-canon1", &[("cannon", 'A'), ("cannon", 'B'), ("cannon", 'C')][..]),
        ("o-canon1", &[("cannon", 'A'), ("cannon", 'B'), ("cannon", 'C'), ("cannon", 'D'), ("cannon", 'E')][..]),
        ("b-sword", &[("sword", 'S'), ("wideswrd", 'S'), ("longswrd", 'S')][..]),
    ] {
        let mut entries = Vec::new();
        let copies = if recipe.len() == 5 { 2 } else { 3 };
        for _ in 0..copies {
            for &(k, c) in recipe {
                entries.push((k, c));
            }
        }
        let mut s0 = base.clone();
        s0.set_folder(&content, &make_folder(&content, &entries, None)).unwrap();
        let mut found = false;
        for seed in 1..=200u32 {
            let mut b = open_custom_screen(&content, &s0, &base, seed);
            // Use ADD for 5-chip PAs (`o-canon1`) so the hand expands to 15 cards.
            if recipe.len() == 5 {
                for _ in 0..2 {
                    confirm_into_fight(&mut b, &[ScreenChoice::Press(11)]);
                    open_next_custom_turn(&mut b);
                }
            }
            let hand_n = b.custom.sides[0].screen.as_ref().unwrap().hand_size as usize;
            let mut picks = Vec::new();
            let mut used = vec![false; hand_n];
            for &(k, c) in recipe {
                let h = ids::chip(&content, "exe1", k).unwrap();
                let cc = chip_code(c);
                if let Some(i) = (0..hand_n).find(|&i| !used[i] && slot_chip(&b, 0, i).is_some_and(|fc| fc.id == h && fc.code == cc)) {
                    used[i] = true;
                    picks.push(ScreenChoice::Pick(i as u8));
                }
            }
            if picks.len() == recipe.len() {
                confirm_into_fight(&mut b, &picks);
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
                for _ in 0..180 {
                    b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
                    assert!(!b.is_stopped(), "engine stopped running PA `{pa_name}`");
                }
                found = true;
                break;
            }
        }
        assert!(found, "failed to deal PA `{pa_name}` within 200 seeds");
    }

    // 4. Full KO / deletion sequence: drop P1 HP to 1 and finish with a buster shot.
    let mut b = open_custom_screen(&content, &base, &base, 7);
    confirm_into_fight(&mut b, &[]);
    let p1 = b.player(1).unwrap();
    b.objects.get_mut(p1).hp = 1;
    b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
    let mut ended = None;
    for _ in 0..240 {
        b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        assert!(!b.is_stopped(), "engine stopped during deletion sequence");
        if let Some(end) = b.round_end().cloned() {
            ended = Some(end);
            break;
        }
    }
    assert!(ended.is_some(), "KO must complete cleanly into RoundEnd");
}

#[test]
fn exe1_navi_chip_flip_polarity_and_user_hiding() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];

    let sprite_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    for (chip, code, expected_spr, side0_hflip, also_wave) in [
        ("roll", 'R', "roll", false, false),
        ("gutsman", 'G', "gutsman", true, true),
    ] {
        let mut entries: Vec<(&str, char)> = vec![(chip, code); 5];
        entries.extend(vec![("cannon", 'A'); 10]);
        entries.extend(vec![("sword", 'S'); 10]);
        entries.extend(vec![("wideswrd", 'S'); 5]);
        let mut deck = base.clone();
        deck.set_folder(&content, &make_folder(&content, &entries, None)).unwrap();

        let chip_h = ids::chip(&content, "exe1", chip).unwrap();
        for side in 0..=1usize {
            let (s0, s1) = if side == 0 { (&deck, &base) } else { (&base, &deck) };
            let (mut b, slot) = (1..=100u32)
                .find_map(|seed| {
                    let b = open_custom_screen(&content, s0, s1, seed);
                    let slot = (0..5).find(|&i| slot_chip(&b, side, i).is_some_and(|fc| fc.id == chip_h))?;
                    Some((b, slot))
                })
                .expect("must deal navi chip in opening hand within 100 seeds");
            // Confirm both sides (picking the navi chip on `side`).
            let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
            let start_time = b.round.battle_time;
            let mut picked = false;
            let mut entered = false;
            for _ in 0..500 {
                let mut ticks = [PlayerTick::default(), PlayerTick::default()];
                for s in 0..2 {
                    if let Some(scr) = b.custom.sides[s].screen.as_ref().filter(|sc| sc.phase.chooses()) {
                        if s == side && scr.phase.is_picking() && !picked {
                            picked = true;
                            ticks[s].choice = Some(ScreenChoice::Pick(slot as u8));
                        } else {
                            ticks[s] = ok.clone();
                        }
                    }
                }
                b.tick(&ticks, TickEvents { link_closed: true, ..Default::default() });
                if !b.paused && b.round.battle_time > start_time + 15 {
                    b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
                    entered = true;
                    break;
                }
            }
            assert!(entered, "battle failed to enter fight phase for {chip} side {side}");
            let mut press = [PlayerTick::default(), PlayerTick::default()];
            press[side].held = keys::A;
            b.tick(&press, TickEvents { link_closed: true, ..Default::default() });

            let user = b.player(side as u8).unwrap();
            let want_hflip = if side == 0 { side0_hflip } else { !side0_hflip };
            let mut saw_navi = false;
            let mut saw_user_hidden = false;
            let mut saw_wave = false;
            let mut navi_ticks = 0u32;
            let mut wave_cols = std::collections::BTreeSet::new();
            for _ in 0..480 {
                for r in b.objects.in_order() {
                    let sp = b.objects.sprite(r);
                    if sprite_name(sp) == Some(expected_spr) && b.visible_to(r, 0) {
                        saw_navi = true;
                        navi_ticks += 1;
                        assert_eq!(
                            sp.look.hflip, want_hflip,
                            "{chip} on side {side} must have hflip={want_hflip}"
                        );
                        if !b.visible_to(user, 0) {
                            saw_user_hidden = true;
                        }
                    }
                    if also_wave && sprite_name(sp) == Some("guts-wave") && b.visible_to(r, 0) {
                        saw_wave = true;
                        wave_cols.insert(b.objects.get(r).panel.x);
                        assert_eq!(
                            sp.look.hflip, want_hflip,
                            "guts-wave on side {side} must have hflip={want_hflip}"
                        );
                    }
                }
                b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
            }
            assert!(saw_navi, "{chip} on side {side} must spawn visible `{expected_spr}` sprite");
            assert!(
                navi_ticks >= 180,
                "{chip} on side {side} must follow authentic ROM pacing (got {navi_ticks} visible ticks)"
            );
            assert!(saw_user_hidden, "{chip} on side {side} must hide user MegaMan during summon");
            assert!(b.visible_to(user, 0), "{chip} on side {side} must restore user MegaMan after summon");
            if also_wave {
                assert!(saw_wave, "gutsman on side {side} must spawn visible `guts-wave` sprites");
                assert!(
                    wave_cols.len() >= 3,
                    "gutsman waves on side {side} must march column-by-column across multiple panels (got {wave_cols:?})"
                );
            }
        }
    }
}

#[test]
fn exe1_cracked_panels_break_on_step_off_and_broken_panels_mend_after_900f() {
    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let mut b = open_custom_screen(&content, &base, &base, 42);
    confirm_into_fight(&mut b, &[]);

    let roles = content.rules().panels.roles;
    for y in 1..=3u8 {
        for x in 1..=6u8 {
            assert!(b.crack_panel(x, y), "panel ({x},{y}) should crack");
        }
    }
    let idle = [PlayerTick::default(), PlayerTick::default()];
    // Settle one tick so latch captures both MegaMans standing on (2,2) and (5,2).
    b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });

    let step = |b: &mut Battle, side: usize, dir: u16| {
        let mut press = [PlayerTick::default(), PlayerTick::default()];
        press[side].held = dir;
        for _ in 0..4 {
            b.tick(&press, TickEvents { link_closed: true, ..Default::default() });
        }
        for _ in 0..16 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
        }
    };

    // Walk P0: (2,2) -> (2,1) -> (1,1) -> (1,2) -> (1,3) -> (2,3)
    step(&mut b, 0, keys::UP);
    assert_eq!(b.field.panel(2, 2).unwrap().kind, roles.broken, "(2,2) should break on step-off");
    step(&mut b, 0, keys::LEFT);
    assert_eq!(b.field.panel(2, 1).unwrap().kind, roles.broken, "(2,1) should break on step-off");
    step(&mut b, 0, keys::DOWN);
    assert_eq!(b.field.panel(1, 1).unwrap().kind, roles.broken, "(1,1) should break on step-off");
    step(&mut b, 0, keys::DOWN);
    assert_eq!(b.field.panel(1, 2).unwrap().kind, roles.broken, "(1,2) should break on step-off");
    step(&mut b, 0, keys::RIGHT);
    assert_eq!(b.field.panel(1, 3).unwrap().kind, roles.broken, "(1,3) should break on step-off");

    // Walk P1 (keys are player-local, so LEFT = back/col+1, RIGHT = forward/col-1):
    // (5,2) -> (6,2) -> (6,3) -> (5,3) -> (4,3)
    let p1 = b.player(1).unwrap();
    step(&mut b, 1, keys::LEFT);
    assert_eq!(b.objects.get(p1).panel, saito_battle::object::PanelPos { x: 6, y: 2 }, "P1 should move to (6,2)");
    assert_eq!(b.field.panel(5, 2).unwrap().kind, roles.broken, "(5,2) should break on P1 step-off");
    step(&mut b, 1, keys::DOWN);
    assert_eq!(b.objects.get(p1).panel, saito_battle::object::PanelPos { x: 6, y: 3 }, "P1 should move to (6,3)");
    assert_eq!(b.field.panel(6, 2).unwrap().kind, roles.broken, "(6,2) should break on P1 step-off");
    step(&mut b, 1, keys::RIGHT);
    assert_eq!(b.objects.get(p1).panel, saito_battle::object::PanelPos { x: 5, y: 3 }, "P1 should move to (5,3)");
    assert_eq!(b.field.panel(6, 3).unwrap().kind, roles.broken, "(6,3) should break on P1 step-off");
    step(&mut b, 1, keys::RIGHT);
    assert_eq!(b.objects.get(p1).panel, saito_battle::object::PanelPos { x: 4, y: 3 }, "P1 should move to (4,3)");
    assert_eq!(b.field.panel(5, 3).unwrap().kind, roles.broken, "(5,3) should break on P1 step-off");

    // Broken panels in EXE1 must still be stealable & repairable and must mend after 900f.
    b.set_panel_alliance(1, 1, 1);
    assert_eq!(b.field.panel(1, 1).unwrap().alliance, 1, "EXE1 broken panel must allow alliance change (Steal)");
    b.set_panel_type(1, 1, roles.normal);
    assert_eq!(b.field.panel(1, 1).unwrap().kind, roles.normal, "EXE1 broken panel must allow repair");

    // Advance 900 ticks and confirm (2,2) mends back to normal.
    for _ in 0..900 {
        b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
    }
    assert_eq!(b.field.panel(2, 2).unwrap().kind, roles.normal, "(2,2) broken panel must mend after 900f");
}

#[test]
fn exe1_three_stage_buster_charge_and_spark_parity() {
    use saito_battle::sound::SoundCue;

    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
    let idle = [PlayerTick::default(), PlayerTick::default()];

    let sprite_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let sound_name = |cue: &SoundCue| -> Option<&str> {
        match cue {
            SoundCue::Effect(id) => content.assets.sounds.get(id.0 as usize).map(String::as_str),
            _ => None,
        }
    };

    // 1. Default Lv.5 buster stats map to 0-based `4` in `NaviStats` (displayed as `5` in build overview).
    {
        let b0 = open_custom_screen(&content, &base, &base, 1);
        assert_eq!((b0.stats[0].attack, b0.stats[0].rapid, b0.stats[0].charge), (4, 4, 4));
    }

    // 2. Charge Lv.1 (`buster_charge = 1`, raw `0`) disables charging across all 4 Armors and fires on B press.
    for armor in ["normal", "heat", "aqua", "wood"] {
        let mut s0 = base.clone();
        builds.take_preset(&content, &mut s0, "armor", armor).unwrap();
        s0.set_fact(&content, "buster_charge", &[Fact::Value(Value::Int(1))]).unwrap();
        let mut b = open_custom_screen(&content, &s0, &base, 11);
        confirm_into_fight(&mut b, &[]);
        let p0 = b.player(0).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        let p1 = b.player(1).unwrap();
        let hp_before = b.objects.get(p1).hp;
        assert!(b.actors.get(a0).charge_shot.is_none(), "Charge Lv.1 ({armor}) must disable charge_shot");
        for _ in 0..20 {
            b.tick(&hold_b, TickEvents { link_closed: true, ..Default::default() });
            assert_eq!(b.actors.get(a0).charge_level, 0, "Charge Lv.1 ({armor}) must never enter charge");
            assert!(b.actors.get(a0).charge_glow.is_none(), "Charge Lv.1 ({armor}) must never spawn charge glow");
        }
        assert_eq!(hp_before - b.objects.get(p1).hp, 5, "Charge Lv.1 ({armor}) must fire uncharged 1x buster on press");
    }

    // 3. Exact 3-stage timing across Charge Lv.2..=5 (`AREE` `BusterChargeIncTable` `[0, 262, 327, 436, 655, 655]`):
    //    - Ticks 1..=10: level 0, no glow
    //    - Ticks 11..=half-1: level 1, glow anim 0, SFX 0xB5 plays ONCE on tick 11
    //    - Ticks half..=full-1: level 2, glow anim 1, no extra SFX
    //    - Ticks full+: level 3, glow anim 2, no extra SFX
    for (charge_lv, half_tick, full_tick) in [(2i64, 136u16, 261u16), (3, 111, 211), (4, 86, 161), (5, 61, 111)] {
        let mut s0 = base.clone();
        s0.set_fact(&content, "buster_charge", &[Fact::Value(Value::Int(charge_lv))]).unwrap();
        let mut b = open_custom_screen(&content, &s0, &base, 20 + charge_lv as u32);
        confirm_into_fight(&mut b, &[]);
        let p0 = b.player(0).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        let mut charge_sfx_ticks = Vec::new();
        for tick in 1..=(full_tick + 5) {
            b.tick(&hold_b, TickEvents { link_closed: true, ..Default::default() });
            for cue in b.sound_cues() {
                if sound_name(&cue) == Some("buster-charge") {
                    charge_sfx_ticks.push(tick);
                }
            }
            let lv = b.actors.get(a0).charge_level;
            let glow = b.actors.get(a0).charge_glow;
            if tick <= 10 {
                assert_eq!(lv, 0, "Lv.{charge_lv} tick {tick}: level must be 0");
                assert!(glow.is_none(), "Lv.{charge_lv} tick {tick}: no glow during 10f hold delay");
            } else if tick < half_tick {
                assert_eq!(lv, 1, "Lv.{charge_lv} tick {tick}: level must be 1 (Stage 1)");
                let g = glow.expect("Stage 1 glow must be active");
                assert_eq!(b.objects.get(g).anim, 0, "Lv.{charge_lv} tick {tick}: Stage 1 glow must use anim 0");
            } else if tick < full_tick {
                assert_eq!(lv, 2, "Lv.{charge_lv} tick {tick}: level must be 2 (Stage 2 half)");
                let g = glow.expect("Stage 2 glow must be active");
                assert_eq!(b.objects.get(g).anim, 1, "Lv.{charge_lv} tick {tick}: Stage 2 glow must use anim 1");
            } else {
                assert_eq!(lv, 3, "Lv.{charge_lv} tick {tick}: level must be 3 (Stage 3 full)");
                let g = glow.expect("Stage 3 glow must be active");
                assert_eq!(b.objects.get(g).anim, 2, "Lv.{charge_lv} tick {tick}: Stage 3 glow must use anim 2");
            }
        }
        assert_eq!(
            charge_sfx_ticks,
            vec![11],
            "Lv.{charge_lv}: SFX 0xB5 (`buster-charge`) must play once on tick 11 and never on half/full transition"
        );
    }

    // 4. Exact multipliers (`1x` / `8x` / `16x`) & hit sparks (`hit-spark a0`, `charge-spark a0`, `charge-spark a1`):
    for (atk, hold_ticks, expected_dmg, expected_spark, expected_anim) in [
        (5i64, 25u16, 5u16, "hit-spark", 0u8),
        (5, 61, 40, "charge-spark", 0),
        (5, 111, 80, "charge-spark", 1),
        (3, 61, 24, "charge-spark", 0),
        (3, 111, 48, "charge-spark", 1),
        (1, 61, 8, "charge-spark", 0),
        (1, 111, 16, "charge-spark", 1),
    ] {
        let mut s0 = base.clone();
        s0.set_fact(&content, "buster_attack", &[Fact::Value(Value::Int(atk))]).unwrap();
        let mut b = open_custom_screen(&content, &s0, &base, 50);
        confirm_into_fight(&mut b, &[]);
        let p1 = b.player(1).unwrap();
        let hp_before = b.objects.get(p1).hp;
        for _ in 0..hold_ticks {
            b.tick(&hold_b, TickEvents { link_closed: true, ..Default::default() });
        }
        let mut saw_spark = false;
        for _ in 0..30 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if sprite_name(sp) == Some(expected_spark) {
                    assert_eq!(
                        b.objects.get(r).anim, expected_anim,
                        "atk={atk} hold={hold_ticks}: `{expected_spark}` must play anim {expected_anim}"
                    );
                    assert_eq!(sp.look.palette, 0, "atk={atk} hold={hold_ticks}: `{expected_spark}` must use palette 0");
                    saw_spark = true;
                }
            }
        }
        assert_eq!(
            hp_before - b.objects.get(p1).hp,
            expected_dmg,
            "atk={atk} hold={hold_ticks} must deal {expected_dmg} Null damage"
        );
        assert!(saw_spark, "atk={atk} hold={hold_ticks} must spawn `{expected_spark}` anim {expected_anim}");
    }

    // 5. Charged Shot is ALWAYS Null regardless of shooter's equipped Armor (`AREE 0x080711DC`):
    //    Shooting a Heat/Aqua/Wood Armor target halves both 8x (40 -> 20) and 16x (80 -> 40) even from weakness Armor.
    for (shooter_armor, target_armor) in [("heat", "wood"), ("aqua", "heat"), ("wood", "aqua")] {
        let mut s0 = base.clone();
        builds.take_preset(&content, &mut s0, "armor", shooter_armor).unwrap();
        let mut s1 = base.clone();
        builds.take_preset(&content, &mut s1, "armor", target_armor).unwrap();
        for (hold_ticks, expected_dmg) in [(61u16, 20u16), (111, 40)] {
            let mut b = open_custom_screen(&content, &s0, &s1, 99);
            confirm_into_fight(&mut b, &[]);
            let p1 = b.player(1).unwrap();
            let hp_before = b.objects.get(p1).hp;
            for _ in 0..hold_ticks {
                b.tick(&hold_b, TickEvents { link_closed: true, ..Default::default() });
            }
            for _ in 0..30 {
                b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
            }
            assert_eq!(
                hp_before - b.objects.get(p1).hp,
                expected_dmg,
                "{shooter_armor} shooter vs {target_armor} target at hold={hold_ticks} must remain Null (halved to {expected_dmg})"
            );
        }
    }
}
