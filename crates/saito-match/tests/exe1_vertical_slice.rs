//! End-to-end Stage 2B verification for EXE1 (`Rockman EXE 1` / `Mega Man Battle Network 1`):
//! - Folder legality (`max 10` per chip, `max 5` Navi chips total, no `*` codes, no Regular chip) and all 4 Armors.
//! - EXE1 Armor damage matrix (`AREE 0x08002EEC` + `0x08002F32`: `1x` weakness, ceiling halving `(d + 1) >> 1` on non-weak incl. Null)
//!   plus permanent `Steal` (`0x0809857C`).
//! - 17-slot 3x5 Custom Screen + EXE1 `ADD` (`TemporaryExpand { step: 5, max_hand: 15 }`: 0-discard `5 -> 10 -> 15`, Row 3 picks, reset to `5`).
//! - All 82 ordered PA recipes, longest match first, timed shots, queued attacks and team attacks.
//! - Bomb arcs, shockwave propagation, Ratton turns and interception, and GutsMan terrain changes.
//! - Recovery limits and the damage, healing and orientation of all three Roll and GutsMan tiers.
//! - Turn-16 Link Battle `MAX MODE` (`max_mode_turn = 16`, `Attack/Rapid/Charge = 5`, no-flinch, no Turn-16 Draw).
//! - Normal (`anim 5`, `23`f) vs Elemental Armor (`anim 14`, `19`f) flinch, `78`f mercy blink, and `BusterRapidTable`.
//! - 1P vs 2P mirror symmetry.

use saito_battle::battle::{Battle, TickEvents};
use saito_battle::content::{ChipClass, ChipCode, Content, StatRole};
use saito_battle::custom::FolderChip;
use saito_battle::custom::screen::SlotKind;
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_battle::rules::Fact;
use saito_content_api::{ChipHandle, FieldValue, Registry, Value};
use saito_match::build::{Builds, Checked};
use saito_match::ruleset::Rulesets;
use saito_match::{Count, Folder, Match, Side, Wrong, ids};
use std::sync::{Arc, OnceLock};

#[allow(dead_code)]
#[path = "support/chip_battle.rs"]
mod chip_battle;

fn exe1_arenas() -> Arc<Content> {
    static EXE1: OnceLock<Arc<Content>> = OnceLock::new();
    EXE1.get_or_init(|| chip_battle::load_content("exe1")).clone()
}

fn exe1() -> Arc<Content> {
    static RANGE: OnceLock<Arc<Content>> = OnceLock::new();
    RANGE.get_or_init(|| {
        let content = exe1_arenas();
        chip_battle::shooting_range(&content, ids::stage(&content, "exe1", "comp").unwrap())
    }).clone()
}

#[test]
fn exe1_simplified_chinese_uses_the_collections_names_in_battle_and_in_folders() {
    let dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
    let zh = saito_content::locale::load_for(dir, &["exe1".into()], "zh-Hans").unwrap().unwrap();
    let c = exe1();
    let mut names = std::collections::HashSet::new();
    for key in c.strings.chips.keys().filter(|k| !matches!(k.as_str(), "zeroed" | "invalid")) {
        let chip = &zh.chips[key];
        let name = chip.name.as_deref().unwrap();
        assert!(!name.trim().is_empty() && names.insert(name), "{key}: {name}");
        assert_eq!(chip.long_name.as_deref(), Some(name), "{key}");
    }
    assert_eq!(names.len(), 176 + 36);
    // EXE1 has a single display name per chip in Vol. 1's Simplified Chinese message table.
    for (key, expected) in [
        ("sword", "剑"),
        ("steal", "区域窃取"),
        ("wave", "海啸"),
        ("pharoman3", "法老王人V3"),
        ("iceman", "冰冻人"),
        ("z-canon1", "赛塔加农炮1"),
        ("o-canon3", "奥米加加农炮3"),
        ("bloodsuk", "血之吸吮"),
        ("lifesavr", "千钧一发"),
        ("2xhero", "双人英雄"),
    ] {
        assert_eq!(zh.chips[key].name.as_deref(), Some(expected), "{key}");
    }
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
    open_on_stage(content, s0, s1, seed, "comp")
}

fn open_on_stage(content: &Arc<Content>, s0: &Side, s1: &Side, seed: u32, stage: &str) -> Battle {
    let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(content, "exe1").unwrap() };
    m.rounds[0].stage = Some(ids::stage(content, "exe1", stage).unwrap());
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
    confirm_picks(b, 0, p0_choices);
}

fn confirm_picks(b: &mut Battle, side: usize, choices: &[ScreenChoice]) {
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let idle = PlayerTick::default();
    let start_time = b.round.battle_time;
    let mut idx = 0usize;
    for _ in 0..500 {
        let mut ticks = [idle.clone(), idle.clone()];
        for (i, tick) in ticks.iter_mut().enumerate() {
            let Some(scr) = b.custom.sides[i].screen.as_ref().filter(|s| s.phase.chooses()) else { continue };
            *tick = if i == side && scr.phase.is_picking() && idx < choices.len() {
                let c = choices[idx];
                idx += 1;
                PlayerTick { choice: Some(c), ..Default::default() }
            } else {
                ok.clone()
            };
        }
        b.tick(&ticks, TickEvents { link_closed: true, ..Default::default() });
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
    start_fight_with_chip_on_side(content, s0_base, s1, chip_key, 0)
}

fn start_fight_with_chip_on_side(content: &Arc<Content>, user: &Side, other: &Side, chip_key: &str, side: usize) -> Battle {
    let chip_h = ids::chip(content, "exe1", chip_key).unwrap();
    let codes: Vec<char> = content
        .chip(chip_h)
        .codes
        .iter()
        .map(|c| char::from(b'A' + c.0))
        .collect();
    assert!(!codes.is_empty(), "{chip_key} has no codes");
    let mut entries = Vec::new();
    let copies = if content.chip(chip_h).class == ChipClass::Mega { 5 } else { 10 };
    for i in 0..copies {
        entries.push((chip_key, codes[i % codes.len()]));
    }
    let mut deck = user.clone();
    deck.set_folder(content, &make_folder(content, &entries, None)).unwrap();
    let (s0, s1) = if side == 0 { (&deck, other) } else { (other, &deck) };

    for seed in 1..=60u32 {
        let mut b = open_custom_screen(content, s0, s1, seed);
        let hand_n = b.custom.sides[side].screen.as_ref().unwrap().hand_size as usize;
        if let Some(pos) = (0..hand_n).find(|&i| slot_chip(&b, side, i).is_some_and(|fc| fc.id == chip_h)) {
            confirm_picks(&mut b, side, &[ScreenChoice::Pick(pos as u8)]);
            return b;
        }
    }
    panic!("failed to deal {chip_key} on Turn 1 within 60 seeds");
}

#[test]
fn exe1_community_rules_limit_names_across_codes_and_only_jp_requires_normal_armor() {
    let c = exe1();
    let rules = Rulesets::of(&c, "exe1").unwrap();
    let mut side = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    let legal = |side: &Side, id| Checked::under(&c, "exe1", side, &rules, rules.preset(id).unwrap()).ready();
    for id in ["jp", "cn"] {
        assert!(legal(&side, id));
    }
    let mut folder = side.folder(&c);
    folder.chips[5] = folder.chips[0];
    side.set_folder(&c, &folder).unwrap();
    assert!(legal(&side, "unrestricted"));
    assert!(!legal(&side, "jp") && !legal(&side, "cn"));
    for pair in [[("interupt", 'F'), ("interupt", 'H')], [("anubis", 'C'), ("anubis", 'L')]] {
        side.set_folder(&c, &make_folder(&c, &pair, None)).unwrap();
        assert!(legal(&side, "cn") && !legal(&side, "jp"));
    }
    side.set_folder(&c, &make_folder(&c, &[("interupt", 'F'), ("anubis", 'C')], None)).unwrap();
    assert!(legal(&side, "jp"));
    for armor in ["heat", "aqua", "wood", "normal"] {
        side.set_fact(&c, "armor", &[Fact::Name(armor)]).unwrap();
        assert!(legal(&side, "cn"));
        assert_eq!(legal(&side, "jp"), armor == "normal");
    }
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

    // 2. Cannon, spread shots and elemental towers against each armor.
    // Verify `1x` weakness on `aquatowr` vs Heat (`120`, NOT `240`) and ceiling halving elsewhere!
    for (chip, armor_name, target, expected) in [
        ("cannon", "normal", &normal, 40u16),
        ("hicannon", "normal", &normal, 80),
        ("m-cannon", "normal", &normal, 120),
        ("cannon", "heat", &heat, 20),
        ("cannon", "aqua", &aqua, 20),
        ("cannon", "wood", &wood, 20),
        ("spreader", "wood", &wood, 15),
        ("bubbler", "heat", &heat, 50),
        ("bubbler", "aqua", &aqua, 25),
        ("heater", "wood", &wood, 70),
        ("heater", "heat", &heat, 35),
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
        for _ in 0..140 {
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

fn fight_tick(b: &mut Battle, held: u16) {
    fight_tick_on_side(b, 0, held);
}

fn fight_tick_on_side(b: &mut Battle, side: usize, held: u16) {
    let mut inputs = [PlayerTick::default(), PlayerTick::default()];
    inputs[side].held = held;
    b.tick(
        &inputs,
        TickEvents { link_closed: true, ..Default::default() },
    );
    assert!(!b.is_stopped(), "battle stopped: {:?}", b.round_end());
}

fn visible_sprites(b: &Battle, name: &str) -> Vec<saito_battle::object::ObjectRef> {
    b.objects.in_order().filter(|&r| {
        let id = b.objects.sprite(r).id;
        b.visible_to(r, 0) && id.is_some_and(|i| b.content.assets.sprites[i.0 as usize] == name)
    }).collect()
}

fn played(b: &Battle, sound: &str) -> bool {
    use saito_battle::sound::SoundCue;
    b.sound_cues().iter().any(|cue| {
        matches!(cue, SoundCue::Effect(id) if b.content.assets.sounds[id.0 as usize] == sound)
    })
}

#[test]
fn exe1_spread_shots_burst_once_on_the_first_target_in_either_direction() {
    use saito_battle::kinds::player::panel_coordinates;
    use std::collections::BTreeSet;

    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (chip, dmg, effect, duration) in [
        ("shotgun", 30, "charge-spark", 12),
        ("crossgun", 30, "charge-spark", 12),
        ("spreader", 30, "charge-spark", 12),
        ("bubbler", 50, "bubbler-burst", 46),
        ("heater", 70, "heater-burst", 36),
    ] {
        for side in 0..=1 {
            let mut b = start_fight_with_chip_on_side(&content, &base, &base, chip, side);
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            let x = b.objects.get(target).panel.x;
            let ahead = if side == 0 { x + 1 } else { x - 1 };
            let mut expected = BTreeSet::new();
            for col in x - 1..=x + 1 {
                for row in 1..=3 {
                    let burst = match chip {
                        "shotgun" => row == 2 && (col == x || col == ahead),
                        "crossgun" => (col == x) == (row == 2),
                        _ => true,
                    };
                    if burst {
                        expected.insert(panel_coordinates(col, row));
                    }
                }
            }
            fight_tick_on_side(&mut b, side, keys::A);
            let (mut flashes, mut bursts, mut shots) = (0, 0, 0);
            for _ in 0..90 {
                shots += usize::from(played(&b, "spreader"));
                for r in visible_sprites(&b, "explosion") {
                    assert_eq!(b.objects.sprite(r).anim, 1);
                    assert_eq!(b.objects.sprite(r).look.palette, 0);
                    flashes += 1;
                }
                let effects = visible_sprites(&b, effect);
                if !effects.is_empty() {
                    let actual: BTreeSet<_> = effects.iter().map(|&r| {
                        let pos = b.objects.get(r).pos;
                        (pos.x, pos.y)
                    }).collect();
                    assert_eq!(actual, expected, "{chip} side {side}");
                    assert_eq!(effects.len(), expected.len(), "{chip} repeated center");
                    bursts += 1;
                }
                fight_tick(&mut b, 0);
            }
            assert_eq!((shots, flashes, bursts), (1, 7, duration), "{chip} side {side}");
            assert_eq!(b.objects.get(target).hp, hp - dmg, "{chip} side {side}");
        }
    }
}

#[test]
fn exe1_spread_shots_miss_empty_rows_and_clip_at_the_field_edge() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (chip, clipped) in [("shotgun", 1), ("crossgun", 2), ("spreader", 4)] {
        for miss in [true, false] {
            let mut b = start_fight_with_chip(&content, &base, &base, chip);
            let target = b.player(1).unwrap();
            let hp = b.objects.get(target).hp;
            for frame in 0..35 {
                let held = match frame {
                    0 => keys::UP,
                    16 => keys::LEFT, // Player two faces left. Move back to the far edge.
                    _ => 0,
                };
                b.tick(
                    &[PlayerTick { held: if miss { 0 } else { held & keys::UP }, ..Default::default() },
                      PlayerTick { held, ..Default::default() }],
                    TickEvents { link_closed: true, ..Default::default() },
                );
            }
            let panel = b.objects.get(target).panel;
            assert_eq!((panel.x, panel.y), (6, 1));
            let mut count = 0;
            for f in 0..55 {
                fight_tick(&mut b, if f == 0 { keys::A } else { 0 });
                count = count.max(visible_sprites(&b, "charge-spark").len());
            }
            assert_eq!(count, if miss { 0 } else { clipped }, "{chip}");
            assert_eq!(b.objects.get(target).hp, if miss { hp } else { hp - 30 });
        }
    }
}

#[test]
fn exe1_bombs_follow_the_arc_and_blast_only_their_pattern_from_either_side() {
    use saito_battle::kinds::player::panel_coordinates;
    use std::collections::BTreeSet;
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (chip, damage) in [("minibomb", 50), ("lilbomb", 50), ("crosbomb", 70), ("bigbomb", 90)] {
        for side in 0..=1 {
            let mut b = start_fight_with_chip_on_side(&content, &base, &base, chip, side);
            let user = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            let start = b.objects.get(user).pos;
            let hp = b.objects.get(target).hp;
            let x = b.objects.get(target).panel.x;
            let dir = if side == 0 { 1 } else { -1 };
            let mut expected = BTreeSet::new();
            for col in x - 1..=x + 1 {
                for row in 1..=3 {
                    let hit = match chip {
                        "minibomb" => col == x && row == 2,
                        "lilbomb" => col == x,
                        "crosbomb" => col == x || row == 2,
                        _ => true,
                    };
                    if hit {
                        expected.insert(panel_coordinates(col, row));
                    }
                }
            }
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..5 {
                if b.objects.get(user).anim == 10 {
                    break;
                }
                fight_tick(&mut b, 0);
            }
            for frame in 0..90 {
                assert_eq!(b.objects.get(user).anim == 10, frame < 22, "{chip} pose at {frame}");
                assert_eq!(played(&b, "minibomb-throw"), frame == 7, "{chip} throw at {frame}");
                assert_eq!(played(&b, "hit-bomb"), frame == 49, "{chip} impact at {frame}");
                let bombs = visible_sprites(&b, "bomb");
                assert_eq!(bombs.len(), usize::from(frame <= 48), "{chip} at {frame}");
                if let Some(&r) = bombs.first() {
                    let sp = b.objects.sprite(r);
                    assert_eq!(sp.look.hflip, side == 1);
                    assert_eq!(sp.look.shadow, saito_battle::object::sprite::Shadow::WithSprite);
                    assert_eq!(sp.anim, u8::from(frame >= 8));
                    let pos = b.objects.get(r).pos;
                    if frame < 8 {
                        assert_eq!(pos, start);
                    } else {
                        let t = frame - 8;
                        let dx = (4 << 16) + t * 0x2e666;
                        let z = (48 << 16) + t * 0x20666 - t * (t + 1) / 2 * 0x2800;
                        assert_eq!((pos.x, pos.y, pos.z), (start.x + dir * dx, start.y, start.z + z));
                    }
                }
                let blasts = visible_sprites(&b, "bomb-blast");
                if (49..77).contains(&frame) {
                    let actual: BTreeSet<_> = blasts.iter().map(|&r| {
                        let pos = b.objects.get(r).pos;
                        (pos.x, pos.y)
                    }).collect();
                    assert_eq!(actual, expected, "{chip} side {side} frame {frame}");
                    assert_eq!(blasts.len(), expected.len());
                } else {
                    assert!(blasts.is_empty(), "{chip} unexpected blast at {frame}");
                }
                if frame < 49 {
                    assert_eq!(b.objects.get(target).hp, hp);
                }
                // Move during flight. The original row and landing column must be retained.
                fight_tick_on_side(&mut b, side, if frame == 25 { keys::UP } else { 0 });
            }
            assert_eq!(b.objects.get(user).panel.y, 1);
            assert_eq!(b.objects.get(target).hp, hp - damage, "{chip} side {side}");
            assert_eq!(b.field.panel(x, 2).unwrap().kind, b.content.rules().panels.roles.normal);
        }
    }
}

#[test]
fn exe1_bomb_checks_the_landing_panel_then_each_neighbor_at_impact() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (hole, count) in [(Some((5, 2)), 0), (Some((4, 3)), 8), (None, 9)] {
        let mut b = start_fight_with_chip(&content, &base, &base, "bigbomb");
        let target = b.player(1).unwrap();
        let hp = b.objects.get(target).hp;
        fight_tick(&mut b, keys::A);
        let mut maximum = 0;
        let mut sounds = 0;
        for frame in 0..95 {
            fight_tick_on_side(&mut b, 1, if frame == 2 { keys::UP } else { 0 });
            if frame == 28 && let Some((x, y)) = hole {
                assert!(b.break_empty_panel(x, y));
            }
            maximum = maximum.max(visible_sprites(&b, "bomb-blast").len());
            sounds += usize::from(played(&b, "hit-bomb"));
        }
        assert_eq!(b.objects.get(target).panel.y, 1);
        assert_eq!((maximum, sounds), (count, usize::from(count > 0)), "{hole:?}");
        assert_eq!(b.objects.get(target).hp, if count == 0 { hp } else { hp - 90 });
    }
    // At (6,1) four panels are valid. A throw from stolen ground to
    // (7,1) misses entirely, even though the burst would overlap column 6.
    for (steps, launch_x, count) in [
        (&[keys::RIGHT, keys::UP][..], 3, 4),
        (&[keys::RIGHT, keys::UP, keys::RIGHT][..], 4, 0),
    ] {
        let mut b = start_fight_with_chip(&content, &base, &base, "bigbomb");
        b.set_panel_alliance(4, 1, 0);
        for &key in steps {
            fight_tick(&mut b, key);
            for _ in 0..15 {
                fight_tick(&mut b, 0);
            }
        }
        let user = b.objects.get(b.player(0).unwrap());
        assert_eq!((user.panel.x, user.panel.y), (launch_x, 1));
        let mut maximum = 0;
        for frame in 0..90 {
            fight_tick(&mut b, if frame == 0 { keys::A } else { 0 });
            maximum = maximum.max(visible_sprites(&b, "bomb-blast").len());
            if count == 0 {
                assert!(!played(&b, "hit-bomb"));
            }
        }
        assert_eq!(maximum, count);
    }
}

// Deal the ingredients through the Custom Screen, including the third ADD row.
#[test]
fn exe1_shockwaves_advance_past_the_target_and_hit_once_per_panel() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (chip, delay, damage) in [("shokwave", 15, 60), ("soniwave", 10, 80), ("dynawave", 6, 100)] {
        for side in 0..=1 {
            let mut b = start_fight_with_chip_on_side(&content, &base, &base, chip, side);
            let user = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..5 {
                if b.objects.get(user).anim == 12 {
                    break;
                }
                fight_tick(&mut b, 0);
            }
            for frame in 0..100 {
                let pose = b.objects.get(user).anim;
                assert_eq!(pose == 12, frame < 32, "{chip} windup at {frame}");
                assert_eq!(pose == 13, (32..37).contains(&frame), "{chip} recovery at {frame}");
                let arms = visible_sprites(&b, "wave-arm");
                assert_eq!(arms.len(), usize::from(frame < 37), "{chip} arm at {frame}");
                if let Some(&r) = arms.first() {
                    assert_eq!(b.objects.sprite(r).anim, u8::from(frame >= 32));
                }
                let mut cols = Vec::new();
                for r in visible_sprites(&b, "guts-wave") {
                    assert_eq!(b.objects.sprite(r).look.hflip, side == 0);
                    let panel = b.objects.get(r).panel;
                    assert_eq!(panel.y, 2);
                    cols.push(if side == 0 { panel.x } else { 7 - panel.x });
                }
                cols.sort_unstable();
                let starts = [20, 20 + delay, 20 + 2 * delay, 20 + 3 * delay];
                let expected: Vec<_> = (3..=6).zip(starts).filter_map(|(col, start)| {
                    (start..start + 24).contains(&frame).then_some(col)
                }).collect();
                assert_eq!(cols, expected, "{chip} side {side} at {frame}");
                assert_eq!(played(&b, "shockwave"), starts.contains(&frame), "{chip} sound at {frame}");
                fight_tick(&mut b, 0);
            }
            assert_eq!(b.objects.get(target).hp, hp - damage, "{chip} side {side}");
        }
    }
}

#[test]
fn exe1_shockwaves_stop_at_a_hole_even_if_the_panel_breaks_during_propagation() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (hole, when, expected) in [(3, 0, 0), (4, 0, 1), (3, 27, 1), (4, 27, 1)] {
        let mut b = start_fight_with_chip(&content, &base, &base, "shokwave");
        let target = b.player(1).unwrap();
        let hp = b.objects.get(target).hp;
        let mut sounds = 0;
        for frame in 0..90 {
            if frame == when {
                assert!(b.break_empty_panel(hole, 2));
            }
            fight_tick(&mut b, if frame == 0 { keys::A } else { 0 });
            sounds += usize::from(played(&b, "shockwave"));
        }
        assert_eq!(sounds, expected, "hole at {hole} on frame {when}");
        assert_eq!(b.collision.masks[2 * 8 + hole as usize], 0, "wave left a hitbox on the hole");
        assert_eq!(b.objects.get(target).hp, hp);
    }
}

#[test]
fn exe1_rattons_turn_once_at_the_column_center_on_either_side() {
    use saito_battle::kinds::player::panel_coordinates;
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for (tier, chip) in ["ratton1", "ratton2", "ratton3"].into_iter().enumerate() {
        for side in 0..=1 {
            let mut b = start_fight_with_chip_on_side(&content, &base, &base, chip, side);
            let user = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            let dir = if side == 0 { 1 } else { -1 };
            let (start, row) = panel_coordinates(if side == 0 { 3 } else { 4 }, 2);
            let speed = if tier == 2 { 0x38000 } else { 0x28000 };
            let turn = if tier == 2 { 23 } else { 32 };
            fight_tick_on_side(&mut b, 1 - side, if side == 0 { keys::UP } else { keys::DOWN });
            for _ in 0..15 {
                fight_tick(&mut b, 0);
            }
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..5 {
                if b.objects.get(user).anim == 35 {
                    break;
                }
                fight_tick(&mut b, 0);
            }
            let mut impacts = 0;
            let mut saw_turn = false;
            for frame in 0..80 {
                assert_eq!(b.objects.get(user).anim == 35, frame < 34);
                assert_eq!(played(&b, "ratton-launch"), frame == 13);
                impacts += usize::from(played(&b, "hit-bomb"));
                let rats = visible_sprites(&b, "ratton");
                if frame <= 13 + turn {
                    assert_eq!(rats.len(), usize::from(frame >= 13), "{chip} side {side} frame {frame}");
                }
                if let Some(&r) = rats.first() {
                    let t = frame - 13;
                    let sp = b.objects.sprite(r);
                    assert_eq!((sp.anim, sp.look.palette, sp.look.hflip), (0, tier as u8, side == 0));
                    let rat = b.objects.get(r);
                    assert_eq!(rat.hp, 20 + 10 * tier as u16);
                    let x = start + dir * if t < turn { t * speed } else { 80 << 16 };
                    let y = row - dir * (t - turn).max(0) * speed;
                    assert_eq!((rat.pos.x, rat.pos.y), (x, y), "{chip} side {side} frame {frame}");
                    saw_turn |= t > turn;
                }
                fight_tick(&mut b, 0);
            }
            assert!(saw_turn);
            assert_eq!(impacts, 1);
            assert_eq!(hp - b.objects.get(target).hp, 80 + 20 * tier as u16);
        }
    }
}

#[test]
fn exe1_ratton_falls_into_holes_and_can_be_shot_down() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for side in 0..=1 {
        for hole in [Some(3), Some(4), None] {
            let mut b = start_fight_with_chip_on_side(&content, &base, &base, "ratton2", side);
            let shooter = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            if let Some(x) = hole {
                assert!(b.break_empty_panel(if side == 0 { x } else { 7 - x }, 2));
            } else {
                let cannon = ids::chip(&content, "exe1", "cannon").unwrap();
                b.hands[1 - side].ids[0] = Some(cannon);
                b.hands[1 - side].damage[0] = 40;
                b.objects.get_mut(target).chips_held = 1;
                b.objects.get_mut(target).chip = Some(cannon);
            }
            fight_tick_on_side(&mut b, side, keys::A);
            let mut exploded = false;
            let mut fell = false;
            for frame in 0..90 {
                let fire = hole.is_none() && frame == 12;
                fight_tick_on_side(&mut b, 1 - side, if fire { keys::A } else { 0 });
                exploded |= played(&b, "hit-bomb") && !visible_sprites(&b, "deletion").is_empty();
                fell |= visible_sprites(&b, "warp-beam").iter().any(|&r| b.objects.sprite(r).anim == 4);
            }
            assert_eq!((exploded, fell), (hole.is_none(), hole.is_some()), "side {side}, hole {hole:?}");
            assert_eq!(b.objects.get(target).hp, hp, "side {side}, hole {hole:?}");
            assert_eq!(b.objects.get(shooter).hp, hp, "intercepted shot must stop at Ratton");
            assert!(visible_sprites(&b, "ratton").is_empty());
        }
    }
}

#[test]
fn exe1_ratton_survives_a_buster_hit_and_keeps_its_damage() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for side in 0..=1 {
        let mut b = start_fight_with_chip_on_side(&content, &base, &base, "ratton1", side);
        let target = b.player(1 - side as u8).unwrap();
        let hp = b.objects.get(target).hp;
        fight_tick_on_side(&mut b, side, keys::A);
        let mut remaining = None;
        for frame in 0..80 {
            fight_tick_on_side(&mut b, 1 - side, if frame == 17 { keys::B } else { 0 });
            if let Some(&r) = visible_sprites(&b, "ratton").first() {
                remaining = Some(b.objects.get(r).hp);
            }
        }
        assert_eq!(remaining, Some(15), "one 5-damage shot on side {side}");
        assert_eq!(b.objects.get(target).hp, hp - 80);
    }
}

fn fight_with_pa(name: &str, recipe: &[(&str, char)]) -> Battle {
    fight_with_pa_on_side(name, recipe, 0)
}

fn fight_with_pa_on_side(name: &str, recipe: &[(&str, char)], side: usize) -> Battle {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    let mut deck = base.clone();
    deck.set_folder(&content, &make_folder(&content, &recipe.repeat(10 / recipe.len()), None)).unwrap();
    let (left, right) = if side == 0 { (&deck, &base) } else { (&base, &deck) };
    for seed in 1..=100 {
        let mut b = open_custom_screen(&content, left, right, seed);
        for _ in 0..2 {
            confirm_picks(&mut b, side, &[ScreenChoice::Press(11)]);
            open_next_custom_turn(&mut b);
        }
        // Sigma recipes can use two or three copies of the same chip and code.
        let mut picked = [false; 17];
        let picks: Option<Vec<_>> = recipe.iter().map(|&(chip, code)| {
            let id = ids::chip(&content, "exe1", chip).unwrap();
            let slot = (0..17).find(|&s| {
                !picked[s] && slot_chip(&b, side, s).is_some_and(|fc| fc.id == id && fc.code == chip_code(code))
            })?;
            picked[slot] = true;
            Some(ScreenChoice::Pick(slot as u8))
        }).collect();
        if let Some(picks) = picks {
            confirm_picks(&mut b, side, &picks);
            assert_eq!(b.hands[side].next_chip(), Some(ids::chip(&content, "exe1", name).unwrap()), "{name}");
            return b;
        }
    }
    panic!("failed to deal {name}");
}

fn activate_pa(b: &mut Battle) {
    let mut dimmed = false;
    let mut flash_frames = 0;
    let user = b.player(0).unwrap();
    for _ in 0..180 {
        fight_tick(b, keys::A);
        if b.is_dimmed() {
            dimmed = true;
            for r in b.objects.in_order() {
                let sprite = b.objects.sprite(r);
                let name = sprite.id.map(|id| b.content.assets.sprites[id.0 as usize].as_str());
                if name == Some("max-mode") && b.visible_to(r, 0) {
                    assert_eq!(b.objects.get(r).pos, b.objects.get(user).pos);
                    flash_frames += 1;
                }
            }
        } else if dimmed {
            assert_eq!(flash_frames, 12);
            return;
        }
    }
    panic!("PA must dim and return to play");
}

#[test]
fn exe1_pwr_canon_charges_and_fires_once_during_dimming() {
    let recipe = [("shotgun", 'K'), ("crossgun", 'K'), ("spreader", 'K'), ("m-cannon", 'K')];
    for side in 0..=1 {
        let mut b = fight_with_pa_on_side("pwr-canon", &recipe, side);
        let user = b.player(side as u8).unwrap();
        let target = b.player(1 - side as u8).unwrap();
        let hp = b.objects.get(target).hp;
        let mut pose = 0;
        let mut sounds = Vec::new();
        let mut impact = 0;
        for tick in 0..380 {
            fight_tick_on_side(&mut b, side, if tick == 0 { keys::A } else { 0 });
            let arm = visible_sprites(&b, "pwr-canon");
            if !arm.is_empty() {
                assert!(b.is_dimmed() && !b.visible_to(user, 0));
                assert!(visible_sprites(&b, "megaman").iter().any(|&r| b.objects.sprite(r).anim == 16));
                assert_eq!(b.objects.sprite(arm[0]).look.hflip, side == 1);
                pose += 1;
            }
            for sound in ["pwr-canon-charge", "cannon"] {
                if played(&b, sound) {
                    sounds.push((sound, pose));
                }
            }
            if b.is_dimmed() {
                if impact == 0 && !visible_sprites(&b, "sword-spark").is_empty() {
                    assert_eq!(pose, 84, "three panels ahead");
                }
                impact = impact.max(visible_sprites(&b, "sword-spark").len());
                assert_eq!(b.objects.get(target).hp, hp, "damage before time resumes");
            }
        }
        assert_eq!(sounds, [("pwr-canon-charge", 26), ("cannon", 81)]);
        assert_eq!(pose, 134);
        assert_eq!(impact, 9);
        assert_eq!(b.objects.get(target).hp, hp - 200);
        assert!(b.visible_to(user, 0) && !b.is_dimmed());
        assert_eq!(b.stat(side as u8, StatRole::PaChip), Some(FieldValue::Ref(None)));
        assert_eq!(b.hands[side].cursor, 1);
    }
}

#[test]
fn exe1_timed_pas_require_fresh_presses_and_expire() {
    use saito_battle::collision::{f1, timer};
    for (family, chip, codes, damage) in [
        ("canon1", "cannon", "ABCDE", 40),
        ("canon2", "hicannon", "FGHIJ", 80),
        ("canon3", "m-cannon", "KLMNO", 120),
        ("spread", "spreader", "HIJKL", 30),
        ("raton1", "ratton1", "ABCDE", 80),
        ("raton2", "ratton2", "FGHIJ", 100),
        ("raton3", "ratton3", "KLMNO", 120),
        ("arrow", "triarrow", "ABCDE", 120),
        ("spear", "trispear", "FGHIJ", 150),
        ("lance", "trilance", "KLMNO", 180),
    ] {
        // The two later three-code windows also form Zeta.
        for first in 1..=2 {
            let recipe: Vec<_> = codes.chars().skip(first).take(3).map(|code| (chip, code)).collect();
            fight_with_pa(&format!("z-{family}"), &recipe);
        }
        for (prefix, len, ticks) in [("z", 3, 300), ("o", 5, 600)] {
            let name = format!("{prefix}-{family}");
            let recipe: Vec<_> = codes.chars().take(len).map(|code| (chip, code)).collect();
            let mut b = fight_with_pa(&name, &recipe);
            let user = b.player(0).unwrap();
            let target = b.player(1).unwrap();
            let coll = b.objects.get(user).collision.unwrap();
            let hp = b.objects.get(target).hp;
            activate_pa(&mut b);
            assert_eq!(b.collision.get(coll).status_timers[timer::FLASH], ticks, "{name}");
            let id = ids::chip(&b.content, "exe1", chip).unwrap();
            assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(Some((Registry::Chip, id.0)))));
            assert_eq!(b.stat(0, StatRole::PaDuration), Some(FieldValue::U16(ticks)));
            assert_eq!(b.stat(1, StatRole::PaTicks), Some(FieldValue::U16(0)));
            for _ in 0..50 {
                fight_tick(&mut b, keys::A);
            }
            assert_eq!(b.objects.get(target).hp, hp, "{name} fired on hold");
            fight_tick(&mut b, 0);
            for _ in 0..100 {
                fight_tick(&mut b, keys::A);
            }
            // TriArrow/TriSpear/TriLance grant 78f mercy frames (hit_mod = 2), so one burst deals
            // 1 hit to MegaMan instead of 3.
            let per_cast = if chip.starts_with("tri") { damage / 3 } else { damage };
            assert_eq!(b.objects.get(target).hp, hp - per_cast, "{name} must fire exactly once");
            assert_ne!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
            fight_tick(&mut b, 0);
            fight_tick(&mut b, keys::A);
            for _ in 153..ticks - 1 {
                fight_tick(&mut b, 0);
            }
            assert_eq!(b.objects.get(target).hp, hp - 2 * per_cast, "{name} second tap");
            assert_eq!(b.collision.get(coll).status_timers[timer::FLASH], 1);
            assert_eq!(b.stat(0, StatRole::PaTicks), Some(FieldValue::U16(1)));
            fight_tick(&mut b, 0);
            assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(None)));
            assert_eq!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
            fight_tick(&mut b, keys::A);
            for _ in 0..50 {
                fight_tick(&mut b, 0);
            }
            assert_eq!(b.objects.get(target).hp, hp - 2 * per_cast, "{name} fired after expiry");
        }
    }
}

#[test]
fn exe1_timed_pas_pause_during_opponent_dimming_and_resume_independently() {
    use saito_battle::collision::timer;
    let mut b = fight_with_pa("z-canon1", &[("cannon", 'A'), ("cannon", 'B'), ("cannon", 'C')]);
    activate_pa(&mut b);
    let user = b.player(0).unwrap();
    let coll = b.objects.get(user).collision.unwrap();
    let opponent = b.player(1).unwrap();
    let omega = ids::chip(&b.content, "exe1", "o-canon3").unwrap();
    b.hands[1].ids[0] = Some(omega);
    b.objects.get_mut(opponent).chips_held = 1;
    b.objects.get_mut(opponent).chip = Some(omega);
    b.tick(
        &[PlayerTick::default(), PlayerTick { held: keys::A, ..Default::default() }],
        TickEvents { link_closed: true, ..Default::default() },
    );
    for _ in 0..30 {
        if b.is_dimmed() {
            break;
        }
        fight_tick(&mut b, 0);
    }
    assert!(b.is_dimmed());
    let left = b.collision.get(coll).status_timers[timer::FLASH];
    for _ in 0..180 {
        fight_tick(&mut b, 0);
        if !b.is_dimmed() {
            break;
        }
        assert_eq!(b.collision.get(coll).status_timers[timer::FLASH], left);
        assert_eq!(b.stat(0, StatRole::PaTicks), Some(FieldValue::U16(left)));
    }
    assert!(!b.is_dimmed());
    for _ in 0..left {
        fight_tick(&mut b, 0);
    }
    assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(None)));
    assert_eq!(b.stat(1, StatRole::PaTicks), Some(FieldValue::U16(600 - left)));
    let cannon = ids::chip(&b.content, "exe1", "m-cannon").unwrap();
    assert_eq!(b.stat(1, StatRole::PaChip), Some(FieldValue::Ref(Some((Registry::Chip, cannon.0)))));
}

#[test]
fn exe1_pa_buffers_one_press_during_recovery() {
    for (name, recipe, anim, cycle) in [
        ("z-canon1", [("cannon", 'A'), ("cannon", 'B'), ("cannon", 'C')], 8, 32),
        ("z-spread", [("spreader", 'H'), ("spreader", 'I'), ("spreader", 'J')], 4, 62),
        ("b-bomb", [("lilbomb", 'B'), ("crosbomb", 'B'), ("bigbomb", 'B')], 10, 82),
        ("z-raton1", [("ratton1", 'A'), ("ratton1", 'B'), ("ratton1", 'C')], 35, 64),
        ("b-wave", [("shokwave", 'C'), ("soniwave", 'C'), ("dynawave", 'C')], 12, 97),
        ("b-sword", [("sword", 'S'), ("wideswrd", 'S'), ("longswrd", 'S')], 6, 29),
    ] {
        let mut b = fight_with_pa(name, &recipe);
        activate_pa(&mut b);
        let user = b.player(0).unwrap();
        let mut starts = Vec::new();
        for frame in 0..cycle + 15 {
            let before = b.objects.get(user).anim;
            fight_tick(&mut b, if matches!(frame, 1 | 10 | 15) { keys::A } else { 0 });
            if before != anim && b.objects.get(user).anim == anim {
                starts.push(frame);
            }
        }
        assert_eq!(starts.len(), 2, "{name} {starts:?}");
        assert_eq!(starts[1] - starts[0], cycle, "{name}");
    }
}

#[test]
fn exe1_bomb_wave_and_quake_pas_select_the_longest_recipe_and_use_one_press_per_attack() {
    check_queued_pas("bomb", ["lilbomb", "crosbomb", "bigbomb"], 'B', [50, 70, 90], 10);
    check_queued_pas("quake", ["quake1", "quake2", "quake3"], 'Q', [90, 120, 150], 10);
    check_queued_pas("wave", ["shokwave", "soniwave", "dynawave"], 'C', [60, 80, 100], 12);
}

fn check_queued_pas(family: &str, tiers: [&str; 3], code: char, damage: [u16; 3], anim: u8) {
    use saito_battle::collision::f1;
    let follow_up = match code {
        'B' => "sword",
        'Q' => "slogauge",
        _ => "wideswrd",
    };
    let beta = format!("b-{family}");
    let sigma_name = format!("s-{family}");
    let sigma = [
        [0, 0, 1, 1, 2], [0, 0, 1, 2, 2], [0, 1, 1, 2, 2],
        [0, 0, 0, 1, 2], [0, 1, 1, 1, 2], [0, 1, 2, 2, 2],
    ];
    for order in sigma {
        let recipe = order.map(|i| (tiers[i], code));
        let b = fight_with_pa(&sigma_name, &recipe);
        assert!(b.hands[0].ids[1].is_none(), "the entire five-chip recipe must fold");
    }
    let mixed = [0, 2, 1, 0, 2].map(|i| (tiers[i], code));
    let uncombined = fight_with_pa(tiers[0], &mixed);
    assert!(uncombined.hands[0].ids[4].is_some(), "out-of-order ingredients must stay separate");
    for (name, repeats, recipe) in [
        (&beta, 2, vec![(tiers[0], code), (tiers[1], code), (tiers[2], code), (follow_up, code)]),
        (&sigma_name, 3, sigma[5].map(|i| (tiers[i], code)).to_vec()),
    ] {
        let mut b = fight_with_pa(name, &recipe);
        let user = b.player(0).unwrap();
        let target = b.player(1).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        // A full Sigma Quake deals 1080 damage before the queue empties.
        b.objects.get_mut(target).hp = 1500;
        b.objects.get_mut(target).max_hp = 1500;
        let mut hp = b.objects.get(target).hp;
        activate_pa(&mut b);
        assert_eq!(b.collision.get(coll).f1 & (f1::INVISIBLE | f1::INVULNERABLE), 0);
        for _ in 0..90 {
            fight_tick(&mut b, keys::A);
            assert_ne!(b.objects.get(user).anim, anim, "holding activation must not attack");
        }
        for i in 0..3 * repeats {
            let tier = i / repeats;
            let chip = ids::chip(&b.content, "exe1", tiers[tier]).unwrap();
            assert_eq!(b.stat(0, StatRole::PaUses), Some(FieldValue::U8((3 * repeats - i) as u8)));
            assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(Some((Registry::Chip, chip.0)))));
            fight_tick(&mut b, 0);
            for _ in 0..105 {
                fight_tick(&mut b, keys::A);
            }
            hp -= damage[tier];
            assert_eq!(b.objects.get(target).hp, hp, "{name} attack {i}");
            assert_eq!(b.hands[0].cursor, 1);
        }
        assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(None)));
        assert_eq!(b.stat(0, StatRole::PaUses), Some(FieldValue::U8(0)));
        fight_tick(&mut b, 0);
        fight_tick(&mut b, keys::A);
        for _ in 0..60 {
            fight_tick(&mut b, 0);
        }
        assert_eq!(b.hands[0].cursor, if repeats == 2 { 2 } else { 1 });
        assert_eq!(b.objects.get(target).hp, hp);
    }
}

#[test]
fn exe1_beta_sword_consumes_six_manual_swings_before_the_next_chip() {
    use saito_battle::collision::f1;
    let mut b = fight_with_pa("b-sword", &[("sword", 'S'), ("wideswrd", 'S'), ("longswrd", 'S'), ("steal", 'S')]);
    let user = b.player(0).unwrap();
    let target = b.player(1).unwrap();
    let coll = b.objects.get(user).collision.unwrap();
    let hp = b.objects.get(target).hp;
    activate_pa(&mut b);
    assert_eq!(b.collision.get(coll).f1 & (f1::INVISIBLE | f1::INVULNERABLE), 0);
    for _ in 0..60 {
        fight_tick(&mut b, keys::A);
        assert_ne!(b.objects.get(user).anim, 6, "no automatic slashes");
    }
    // At x=3 against x=5, only the last two swings reach the target.
    for _ in 0..15 {
        fight_tick(&mut b, keys::RIGHT);
    }
    assert_eq!(b.objects.get(user).panel.x, 3);
    for (i, chip) in ["sword", "sword", "wideswrd", "wideswrd", "longswrd", "longswrd"].iter().enumerate() {
        let id = ids::chip(&b.content, "exe1", chip).unwrap();
        assert_eq!(b.stat(0, StatRole::PaUses), Some(FieldValue::U8(6 - i as u8)));
        assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(Some((Registry::Chip, id.0)))));
        fight_tick(&mut b, keys::A);
        let actor = b.player_actor(0).unwrap();
        assert_eq!(b.actors.get(actor).attack.chip, Some(id), "swing {i}");
        for _ in 0..90 {
            fight_tick(&mut b, 0);
        }
        assert_eq!(b.hands[0].cursor, 1);
        assert_eq!(b.objects.get(target).hp, hp - 80 * (i as u16 + 1).saturating_sub(4));
    }
    assert_eq!(b.stat(0, StatRole::PaChip), Some(FieldValue::Ref(None)));
    fight_tick(&mut b, keys::A);
    for _ in 0..15 {
        fight_tick(&mut b, 0);
    }
    assert_eq!(b.hands[0].cursor, 2);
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
}

#[test]
fn exe1_recov_chips_dim_and_clamp_hp() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    for amount in [10, 30, 50, 80, 120, 150, 200, 300] {
        let name = format!("recov{amount}");
        for hp in [500u16, 995] {
            let mut b = start_fight_with_chip(&content, &base, &base, &name);
            let user = b.player(0).unwrap();
            b.objects.get_mut(user).hp = hp;
            fight_tick(&mut b, keys::A);
            let mut healed_while_dimmed = false;
            // The OSS name and recovery hold finish at tick 165.
            for _ in 0..165 {
                fight_tick(&mut b, 0);
                healed_while_dimmed |= b.is_dimmed() && b.objects.get(user).hp > hp;
            }
            assert!(healed_while_dimmed && !b.is_dimmed(), "{name}");
            assert_eq!(b.objects.get(user).hp, (hp + amount).min(1000), "{name}");
        }
    }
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

    // Every coded chip must run, including new entries in the registry.
    for chip in (0..content.defs.chips.len() as u16).map(ChipHandle) {
        if content.chip(chip).codes.is_empty() {
            continue;
        }
        let chip_key = ids::local(&content.defs.chip(chip).key);
        let mut b = start_fight_with_chip(&content, &base, &base, chip_key);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        for _ in 0..120 {
            b.tick(&idle, TickEvents { link_closed: true, ..Default::default() });
            assert!(!b.is_stopped(), "engine stopped running chip `{chip_key}`");
        }
    }

    // 3. Full KO / deletion sequence: drop P1 HP to 1 and finish with a buster shot.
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

    for (chip, code, expected_spr, damage, heal) in [
        ("roll", 'R', "roll", 60, 30),
        ("roll2", 'R', "roll", 80, 50),
        ("roll3", 'R', "roll", 100, 80),
        ("gutsman", 'G', "gutsman", 40, 0),
        ("gutsman2", 'G', "gutsman", 70, 0),
        ("gutsman3", 'G', "gutsman", 100, 0),
    ] {
        let also_wave = expected_spr == "gutsman";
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
            let target = b.player(1 - side as u8).unwrap();
            let target_hp = b.objects.get(target).hp;
            b.objects.get_mut(user).hp = 500;
            let want_hflip = (side == 0) == also_wave;
            let mut saw_navi = false;
            let mut saw_user_hidden = false;
            let mut saw_wave = false;
            let mut navi_ticks = 0u32;
            let mut wave_cols = std::collections::BTreeSet::new();
            for _ in 0..480 {
                if b.is_dimmed() {
                    assert_eq!(b.objects.get(target).hp, target_hp, "{chip} must wait for the dim to end");
                }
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
            assert_eq!(b.objects.get(user).hp, 500 + heal, "{chip} heal on side {side}");
            assert_eq!(target_hp - b.objects.get(target).hp, damage, "{chip} damage on side {side}");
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
fn exe1_gutsman_slams_from_the_frontmost_owned_floor_and_cracks_by_ownership() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    let roles = content.rules().panels.roles;
    for side in 0..=1 {
        let col = |x: u8| if side == 0 { x } else { 7 - x };
        for (chip, stolen, hole, front, damage) in [
            ("gutsman", false, None, 3, 40),
            ("gutsman", false, Some(4), 3, 0),
            ("gutsman2", false, Some(3), 2, 0),
            ("gutsman2", true, None, 4, 70),
            ("gutsman3", true, Some(4), 3, 0),
        ] {
            let mut b = start_fight_with_chip_on_side(&content, &base, &base, chip, side);
            let target = b.player(1 - side as u8).unwrap();
            let hp = b.objects.get(target).hp;
            if stolen {
                // Two panels of the same column have changed hands.
                for y in 2..=3 {
                    b.set_panel_alliance(col(4), y, side as u8);
                }
            }
            if let Some(x) = hole {
                assert!(b.break_empty_panel(col(x), 2));
            }
            let mut summon = None;
            let mut first_wave = None;
            let mut smashes = 0;
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..450 {
                fight_tick(&mut b, 0);
                if let Some(&r) = visible_sprites(&b, "gutsman").first() {
                    summon = Some(b.objects.get(r).panel.x);
                }
                if let Some(&r) = visible_sprites(&b, "guts-wave").first() {
                    first_wave.get_or_insert(b.objects.get(r).panel.x);
                }
                smashes += usize::from(played(&b, "gutsman-smash"));
            }
            assert_eq!(smashes, usize::from(hole.is_none()), "{chip} side {side}, hole {hole:?}");
            assert_eq!(summon, Some(col(front)), "{chip} side {side}, hole {hole:?}");
            assert_eq!(first_wave, hole.is_none().then_some(col(front + 1)));
            assert_eq!(hp - b.objects.get(target).hp, damage);
            for x in 1..=6 {
                for y in 1..=3 {
                    let p = b.field.panel(col(x), y).unwrap();
                    let expected = if Some(x) == hole && y == 2 {
                        roles.broken
                    } else if hole.is_none() && x >= 4 && !(stolen && x == 4 && y >= 2) {
                        roles.cracked
                    } else {
                        roles.normal
                    };
                    assert_eq!(p.kind, expected, "{chip} side {side}, panel ({x},{y})");
                }
            }
        }
    }
}

#[test]
fn exe1_gutsman_waves_cross_holes_after_the_slam_and_break_empty_cracks() {
    let content = exe1();
    let base = Builds::of(&content, "exe1").unwrap().new_build(&content, "").unwrap();
    let roles = content.rules().panels.roles;
    for side in 0..=1 {
        let col = |x: u8| if side == 0 { x } else { 7 - x };
        let mut b = start_fight_with_chip_on_side(&content, &base, &base, "gutsman3", side);
        let target = b.player(1 - side as u8).unwrap();
        let hp = b.objects.get(target).hp;
        fight_tick_on_side(&mut b, 1 - side, keys::UP);
        for _ in 0..15 {
            fight_tick(&mut b, 0);
        }
        assert_eq!(b.objects.get(target).panel.y, 1);
        assert!(b.break_empty_panel(col(4), 1));
        assert!(b.crack_panel(col(5), 1));
        assert!(b.crack_panel(col(5), 3));
        fight_tick_on_side(&mut b, side, keys::A);
        for _ in 0..450 {
            fight_tick(&mut b, 0);
        }
        assert_eq!(b.field.panel(col(4), 1).unwrap().kind, roles.broken);
        assert_eq!(b.field.panel(col(5), 1).unwrap().kind, roles.cracked);
        assert_eq!(b.field.panel(col(5), 3).unwrap().kind, roles.broken);
        assert_eq!(b.field.panel(col(6), 1).unwrap().kind, roles.cracked);
        assert_eq!(b.objects.get(target).hp, hp - 100, "target behind a hole on side {side}");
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

#[test]
fn exe1_barrier_blocks_once_but_never_survives_opening_custom() {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    for side in 0..2 {
        let mut shielded = start_fight_with_chip_on_side(&c, &base, &base, "barrier", side);
        let user = shielded.player(side as u8).unwrap();
        let coll = shielded.objects.get(user).collision.unwrap();
        fight_tick_on_side(&mut shielded, side, keys::A);
        for _ in 0..220 {
            fight_tick(&mut shielded, 0);
        }
        assert_eq!(shielded.collision.get(coll).barrier, 4);
        assert_eq!(visible_sprites(&shielded, "barrier").len(), 1);
        let shoot = |b: &mut Battle| {
            fight_tick_on_side(b, 1 - side, keys::B);
            for _ in 0..120 {
                fight_tick(b, 0);
            }
        };
        let mut hit = shielded.clone();
        shoot(&mut hit);
        assert_eq!(hit.objects.get(user).hp, 1000);
        assert_eq!(hit.collision.get(coll).barrier, 0);
        shoot(&mut hit);
        assert_eq!(hit.objects.get(user).hp, 995);

        // Act00_TurnReset only clears BblWrap1..3 (navi+0x0C != 0); Barrier persists across Custom.
        for (requester, choice) in [(side, None), (1 - side, Some(ScreenChoice::Press(11))), (side, Some(ScreenChoice::Pick(0)))] {
            let mut b = shielded.clone();
            for t in 0..700 {
                fight_tick_on_side(&mut b, requester, if t % 2 == 0 { keys::R } else { 0 });
                if b.custom.sides[side].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            assert_eq!(b.round.turn, 2);
            assert_ne!(b.collision.get(coll).barrier, 0);
            assert_eq!(visible_sprites(&b, "barrier").len(), 1);
            confirm_picks(&mut b, side, choice.as_slice());
            shoot(&mut b);
            assert_eq!(b.objects.get(user).hp, 1000);
            assert_eq!(b.collision.get(coll).barrier, 0);
        }
    }
}

#[test]
fn exe1_sigma_sword_takes_all_five_slots_and_lends_nine_manual_swings() {
    let tiers = ["sword", "wideswrd", "longswrd"];
    for side in 0..2 {
        for counts in [[2, 2, 1], [2, 1, 2], [1, 2, 2], [3, 1, 1], [1, 3, 1], [1, 1, 3]] {
            let recipe: Vec<_> = tiers.into_iter().zip(counts)
                .flat_map(|(chip, n)| std::iter::repeat_n((chip, 'S'), n)).collect();
            let mut b = fight_with_pa_on_side("s-sword", &recipe, side);
            assert_eq!(b.hands[side].remaining(), 1);
            let user = b.player(side as u8).unwrap();
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..180 {
                fight_tick_on_side(&mut b, side, keys::A);
            }
            assert_eq!(b.stat(side as u8, StatRole::PaUses), Some(FieldValue::U8(9)));
            for i in 0..9 {
                fight_tick(&mut b, 0);
                fight_tick_on_side(&mut b, side, keys::A);
                let actor = b.objects.get(user).actor.unwrap();
                assert_eq!(b.actors.get(actor).attack.chip, ids::chip(&b.content, "exe1", tiers[i / 3]));
                for _ in 0..45 {
                    fight_tick_on_side(&mut b, side, keys::A);
                }
                assert_eq!(b.stat(side as u8, StatRole::PaUses), Some(FieldValue::U8(8 - i as u8)));
            }
            assert_eq!(b.stat(side as u8, StatRole::PaChip), Some(FieldValue::Ref(None)));
            assert_eq!(b.hands[side].remaining(), 0);
        }
    }
}

fn retail_fight(stage: &str) -> Battle {
    let c = exe1_arenas();
    let side = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    let mut b = open_on_stage(&c, &side, &side, 1, stage);
    confirm_into_fight(&mut b, &[]);
    b
}

fn rocks(b: &Battle) -> Vec<(u8, u8, u16)> {
    visible_sprites(b, "rock")
        .into_iter()
        .filter_map(|r| {
            let obj = b.objects.get(r);
            obj.collision.map(|_| (obj.panel.x, obj.panel.y, obj.hp))
        })
        .collect()
}

#[test]
fn exe1_retail_arenas_place_both_players_and_rocks_in_link_order() {
    // AREE 080050F4 / 08005128, AREJ 080050E4 / 08005118.
    let c = exe1_arenas();
    let pool = &c.rules().link_pick;
    assert_eq!(
        (pool.first_round_stages, pool.stages.len(), pool.match_stages.len()),
        (12, 12, 12)
    );
    type Layout = (&'static str, [u8; 4], &'static [(u8, u8, u16)]);
    let layouts: [Layout; 12] = [
        ("comp", [1, 2, 6, 2], &[(3, 2, 1), (4, 2, 1), (4, 1, 500), (3, 3, 500)]),
        (
            "school-comp",
            [1, 2, 6, 2],
            &[(4, 2, 1), (3, 2, 1), (3, 1, 500), (4, 3, 500)],
        ),
        ("waterworks-comp", [2, 2, 5, 2], &[(3, 2, 500), (4, 2, 500)]),
        ("traffic-comp", [2, 2, 5, 2], &[(4, 2, 500), (3, 2, 500)]),
        (
            "power-plant-comp",
            [2, 3, 5, 1],
            &[(3, 2, 1), (4, 2, 1), (2, 2, 500), (5, 2, 500)],
        ),
        (
            "www-comp",
            [2, 3, 5, 1],
            &[(4, 2, 1), (3, 2, 1), (5, 2, 500), (2, 2, 500)],
        ),
        ("internet", [1, 2, 6, 2], &[(2, 2, 500), (5, 2, 500)]),
        ("lans-pc", [1, 2, 6, 2], &[(5, 2, 500), (2, 2, 500)]),
        ("dexs-pc", [2, 3, 5, 1], &[(2, 1, 500), (5, 3, 500)]),
        ("mayls-pc", [2, 1, 5, 3], &[(5, 1, 500), (2, 3, 500)]),
        (
            "yais-pc",
            [2, 2, 5, 2],
            &[(3, 1, 1), (4, 2, 1), (4, 1, 500), (3, 2, 500)],
        ),
        (
            "rocket-comp",
            [2, 2, 5, 2],
            &[(4, 1, 1), (3, 2, 1), (3, 1, 500), (4, 2, 500)],
        ),
    ];
    for (i, (stage, expected, blocks)) in layouts.into_iter().enumerate() {
        assert_eq!(pool.stages[i], ids::stage(&c, "exe1", stage).unwrap());
        let b = retail_fight(stage);
        let p = |side| b.objects.get(b.player(side).unwrap()).panel;
        assert_eq!([p(0).x, p(0).y, p(1).x, p(1).y], expected, "{stage}");
        assert_eq!(rocks(&b), blocks, "{stage}");
    }
}

#[test]
fn exe1_rocks_block_steps_and_shots_from_either_side_and_restore_on_rollback() {
    for side in 0..2 {
        let tap = |b: &mut Battle, key| {
            fight_tick_on_side(b, side, key);
            for _ in 0..60 {
                fight_tick(b, 0);
            }
        };
        let mut b = retail_fight("waterworks-comp");
        let actor = b.player(side as u8).unwrap();
        let pos = b.objects.get(actor).panel;
        tap(&mut b, keys::RIGHT);
        assert_eq!(b.objects.get(actor).panel, pos);
        tap(&mut b, keys::B);
        assert_eq!(rocks(&b)[side].2, 495);
        assert_eq!(rocks(&b)[1 - side].2, 500);
        let mut b = retail_fight("comp");
        let target = b.player(1 - side as u8).unwrap();
        let state = b.save_state();
        tap(&mut b, keys::B);
        let after = b.digest();
        let left = rocks(&b);
        assert_eq!(left.len(), 3);
        assert_eq!(left[0].0, 4 - side as u8);
        tap(&mut b, keys::B);
        assert_eq!(rocks(&b), [(4, 1, 500), (3, 3, 500)]);
        assert_eq!(b.objects.get(target).hp, 1000);
        tap(&mut b, keys::B);
        assert_eq!(b.objects.get(target).hp, 995);
        b.load_state(&state);
        assert_eq!(rocks(&b).len(), 4);
        tap(&mut b, keys::B);
        assert_eq!(after, b.digest());
    }
}

#[test]
fn exe1_rocks_age_only_during_live_combat_and_release_the_panel() {
    let mut b = retail_fight("waterworks-comp");
    let rock = visible_sprites(&b, "rock")[0];
    let start = b.objects.get(rock).timer;
    assert!((5950..=6000).contains(&start));
    open_next_custom_turn(&mut b);
    let paused = b.objects.get(rock).timer;
    for _ in 0..80 {
        fight_tick(&mut b, 0);
    }
    assert_eq!(b.objects.get(rock).timer, paused);
    confirm_into_fight(&mut b, &[]);
    for _ in 1..b.objects.get(rock).timer {
        fight_tick(&mut b, 0);
    }
    assert_eq!(rocks(&b).len(), 2);
    fight_tick(&mut b, 0);
    assert!(played(&b, "rock-break"));
    for _ in 0..60 {
        fight_tick(&mut b, keys::RIGHT);
    }
    assert!(visible_sprites(&b, "rock").is_empty());
    assert_eq!(b.objects.get(b.player(0).unwrap()).panel.x, 3);
}

#[test]
fn exe1_triple_shots_obey_cadence_hit_three_times_and_stop_on_rocks() {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    for (key, delay, damage) in [("triarrow", 20, 40), ("trispear", 14, 50), ("trilance", 8, 60)] {
        for side in 0..2 {
            let mut b = start_fight_with_chip_on_side(&c, &base, &base, key, side);
            let target = b.player(1 - side as u8).unwrap();
            let user = b.player(side as u8).unwrap();
            let mut start = None;
            let mut shots = Vec::new();
            let mut hits = Vec::new();
            let mut hp = b.objects.get(target).hp;
            let mut columns = Vec::new();
            for t in 0..120 {
                fight_tick_on_side(&mut b, side, if t == 0 { keys::A } else { 0 });
                if b.objects.get(user).anim == 17 {
                    start.get_or_insert(t);
                }
                if played(&b, "spreader") {
                    shots.push(t - start.unwrap());
                }
                if let Some(&p) = visible_sprites(&b, "arrow").first() {
                    let obj = b.objects.get(p);
                    assert_eq!(b.objects.sprite(p).anim, 0);
                    if shots.len() == 1 {
                        columns.push(if side == 0 { obj.panel.x } else { 7 - obj.panel.x });
                    }
                }
                if b.objects.get(target).hp != hp {
                    hp -= damage;
                    assert_eq!(b.objects.get(target).hp, hp);
                    hits.push(t);
                }
            }
            assert_eq!(shots, [24, 24 + delay, 24 + 2 * delay]);
            assert_eq!(columns, [3, 3, 3, 4, 4, 4, 4, 5]);
            // TriArrow/TriSpear/TriLance grant 78f mercy frames on hit (hit_mod = 2), so MegaMan takes 1 hit
            // while rocks (no mercy) still take all 3 hits below.
            assert_eq!(hits.len(), 1);
            assert!(visible_sprites(&b, "arrow").is_empty());
            assert!(visible_sprites(&b, "bow").is_empty());

            let mut blocked = retail_fight("waterworks-comp");
            chip_battle::inject_chip(&mut blocked, &c, side, ids::chip(&c, "exe1", key).unwrap());
            for t in 0..120 {
                fight_tick_on_side(&mut blocked, side, if t == 0 { keys::A } else { 0 });
            }
            assert_eq!(rocks(&blocked)[side].2, 500 - 3 * damage);
            assert_eq!(rocks(&blocked)[1 - side].2, 500);
        }
    }
}

#[test]
fn exe1_quakes_land_three_ahead_and_crack_only_the_center() {
    use saito_battle::kinds::player::panel_coordinates;
    use std::collections::BTreeSet;

    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    let roles = &c.rules().panels.roles;
    for (tier, damage) in [90, 120, 150].into_iter().enumerate() {
        let chip = format!("quake{}", tier + 1);
        for side in 0..2 {
            let mut b = start_fight_with_chip_on_side(&c, &base, &base, &chip, side);
            let user = b.player(side as u8).unwrap();
            let target = b.player(1 - side as u8).unwrap();
            let x = b.objects.get(target).panel.x;
            let mut splash = BTreeSet::new();
            let mut impacts = 0;
            let mut drops = Vec::new();
            for t in 0..200 {
                fight_tick_on_side(&mut b, side, match t {
                    0 => keys::A,
                    36 => keys::UP,
                    _ => 0,
                });
                if let Some(&r) = visible_sprites(&b, "quake-boulder").first() {
                    let sp = b.objects.sprite(r);
                    assert_eq!(sp.anim, 4);
                    assert_eq!(sp.look.hflip, side == 0);
                    let pos = b.objects.get(r).pos;
                    if drops.last() != Some(&pos.z) {
                        drops.push(pos.z);
                    }
                }
                if played(&b, "gutsman-smash") {
                    impacts += 1;
                }
                for r in visible_sprites(&b, "bomb-blast") {
                    let p = b.objects.get(r).pos;
                    splash.insert((p.x, p.y));
                }
            }
            assert_eq!(drops, [48, 40, 32, 24, 16, 8, 0].map(|z| z << 16));
            assert_eq!(impacts, 1);
            assert_eq!(b.objects.get(user).panel.y, 1);
            assert_eq!(b.objects.get(target).hp, 1000 - damage);
            assert!(visible_sprites(&b, "quake-boulder").is_empty());
            assert_eq!(b.field.panel(x, 2).unwrap().kind, roles.cracked);
            let cells = [(x, 1), (x, 3), (x - 1, 2), (x + 1, 2)];
            for (i, (px, py)) in cells.into_iter().enumerate() {
                assert_eq!(splash.contains(&panel_coordinates(px, py)), i < 2 * tier);
                assert_eq!(b.field.panel(px, py).unwrap().kind, roles.normal);
            }
            assert_eq!(splash.len(), tier * 2);
        }
    }
}

#[test]
fn exe1_quake_splash_respects_holes_and_repeated_impacts_break_empty_cracks() {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    for center_hole in [false, true] {
        let mut b = start_fight_with_chip(&c, &base, &base, "quake3");
        let target = b.player(1).unwrap();
        fight_tick(&mut b, keys::A);
        for _ in 0..16 {
            fight_tick_on_side(&mut b, 1, keys::UP);
        }
        assert_eq!(b.objects.get(target).panel.y, 1);
        if center_hole {
            assert!(b.break_empty_panel(5, 2));
        } else {
            assert!(b.crack_panel(5, 2));
        }
        assert!(b.break_empty_panel(6, 2));
        let mut splash = 0;
        for _ in 0..100 {
            fight_tick(&mut b, 0);
            splash = splash.max(visible_sprites(&b, "bomb-blast").len());
        }
        assert_eq!(splash, if center_hole { 0 } else { 3 });
        assert_eq!(b.objects.get(target).hp, if center_hole { 1000 } else { 850 });
        assert_eq!(b.field.panel(5, 2).unwrap().kind, c.rules().panels.roles.broken);
    }
}

fn play_chip(b: &mut Battle, side: usize, name: &str, ticks: usize) {
    let content = b.content.clone();
    let id = ids::chip(&content, "exe1", name).unwrap();
    chip_battle::inject_chip(b, &content, side, id);
    fight_tick_on_side(b, side, keys::A);
    for _ in 1..ticks {
        fight_tick(b, 0);
    }
}

fn shield_fight(side: usize, shield: &str) -> Battle {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    let mut b = start_fight_with_chip_on_side(&c, &base, &base, shield, side);
    fight_tick_on_side(&mut b, side, keys::A);
    for _ in 0..200 {
        fight_tick(&mut b, 0);
    }
    b
}

#[test]
fn exe1_aura_thresholds_absorb_the_breaking_hit_and_cancel_on_custom() {
    for (name, threshold) in [("aquaaura", 10), ("fireaura", 40), ("woodaura", 80), ("lifeaura", 100)] {
        for side in 0..2 {
            let mut b = shield_fight(side, name);
            let user = b.player(side as u8).unwrap();
            let coll = b.objects.get(user).collision.unwrap();
            assert_eq!(b.collision.get(coll).barrier_threshold, threshold);
            assert_eq!(visible_sprites(&b, "aura").len(), 1);
            // Act00_TurnReset only clears BblWrap1..3; all four Auras persist across Custom.
            let mut reset = b.clone();
            open_next_custom_turn(&mut reset);
            assert_ne!(reset.collision.get(coll).barrier, 0);
            assert_eq!(visible_sprites(&reset, "aura").len(), 1);

            for damage in [threshold - 1, threshold - 1, threshold] {
                let c = b.content.clone();
                chip_battle::inject_chip(&mut b, &c, 1 - side, ids::chip(&c, "exe1", "cannon").unwrap());
                b.hands[1 - side].damage[0] = damage;
                fight_tick_on_side(&mut b, 1 - side, keys::A);
                for _ in 0..85 {
                    fight_tick(&mut b, 0);
                }
                assert_eq!(b.objects.get(user).hp, 1000, "{name} {damage}");
                assert_eq!(b.collision.get(coll).barrier != 0, damage < threshold, "{name} {damage}");
                assert_eq!(visible_sprites(&b, "aura").len(), usize::from(damage < threshold));
            }
            play_chip(&mut b, 1 - side, "cannon", 80);
            assert_eq!(b.objects.get(user).hp, 960);
        }
    }
}

#[test]
fn exe1_shields_apply_elemental_weakness_and_leaf_healing() {
    for (name, attack, final_hp) in [
        ("fireaura", "bubbler", 750),
        ("woodaura", "heater", 730),
        ("leafshld", "heater", 730),
        ("leafshld", "bubbler", 850),
        ("leafshld", "m-cannon", 920),
        ("aquaaura", "elecswrd", 680),
        ("bblwrap3", "elecswrd", 680),
    ] {
        for side in 0..2 {
            let mut b = shield_fight(side, name);
            let user = b.player(side as u8).unwrap();
            b.objects.get_mut(user).hp = 800;
            if attack == "elecswrd" {
                for t in 0..22 {
                    let input = PlayerTick { held: if t < 4 { keys::RIGHT } else { 0 }, ..Default::default() };
                    b.tick(&[input.clone(), input], TickEvents::default());
                }
            }
            play_chip(&mut b, 1 - side, attack, 100);
            assert_eq!(b.objects.get(user).hp, final_hp, "{name} vs {attack}");
            let coll = b.objects.get(user).collision.unwrap();
            assert_eq!(b.collision.get(coll).barrier_hp, 0);
        }
    }
}

#[test]
fn exe1_bubble_wrap_regrows_on_schedule_and_is_replaced_by_other_shields() {
    for (name, delay) in [("bblwrap1", 240), ("bblwrap2", 180), ("bblwrap3", 120)] {
        let mut b = shield_fight(0, name);
        let user = b.player(0).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        assert_eq!(b.collision.get(coll).barrier_hp, 1);
        fight_tick_on_side(&mut b, 1, keys::B);
        for _ in 0..30 {
            if b.collision.get(coll).barrier_hp == 0 {
                break;
            }
            fight_tick(&mut b, 0);
        }
        assert_eq!(b.objects.get(user).hp, 1000);
        for i in 0..delay {
            assert_eq!(b.collision.get(coll).barrier_hp, 0, "{name} at {i}");
            fight_tick(&mut b, 0);
        }
        assert_eq!(b.collision.get(coll).barrier_hp, 1);
        // BblWrap itself DOES clear on Custom (Act00_TurnReset checks navi+0x0C != 0).
        let mut custom_bbl = b.clone();
        open_next_custom_turn(&mut custom_bbl);
        assert_eq!(custom_bbl.collision.get(coll).barrier, 0);
        assert!(visible_sprites(&custom_bbl, "bubble-wrap").is_empty());
        // Replacing BblWrap with LifeAura leaves LifeAura active across Custom.
        play_chip(&mut b, 0, "lifeaura", 200);
        assert_eq!(b.collision.get(coll).barrier_threshold, 100);
        assert_eq!(visible_sprites(&b, "aura").len(), 1);
        assert!(visible_sprites(&b, "bubble-wrap").is_empty());
        open_next_custom_turn(&mut b);
        assert_ne!(b.collision.get(coll).barrier, 0);
    }
}

#[test]
fn exe1_invis_pauses_in_custom_survives_next_turn_and_expires() {
    use saito_battle::collision::{f1, timer};
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    for (chip, duration) in [("invis1", 360), ("invis2", 480), ("invis3", 600)] {
        for side in 0..2 {
            let mut b = start_fight_with_chip_on_side(&c, &base, &base, chip, side);
            let user = b.player(side as u8).unwrap();
            let coll = b.objects.get(user).collision.unwrap();
            let remaining = |b: &Battle| b.collision.get(coll).status_timers[timer::FLASH];
            for _ in 0..450 {
                fight_tick(&mut b, 0);
            }
            fight_tick_on_side(&mut b, side, keys::A);
            for _ in 0..150 {
                fight_tick(&mut b, 0);
                if played(&b, "invisible") {
                    break;
                }
            }
            assert_eq!(remaining(&b), duration, "{chip}");
            open_next_custom_turn(&mut b);
            let paused = remaining(&b);
            assert!(paused > 0);
            for _ in 0..70 {
                fight_tick(&mut b, 0);
            }
            assert_eq!(remaining(&b), paused);
            confirm_into_fight(&mut b, &[]);
            assert_ne!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
            play_chip(&mut b, 1 - side, "cannon", 80);
            assert_eq!(b.objects.get(user).hp, 1000);
            let left = remaining(&b);
            assert!(left > 0);
            for _ in 1..left {
                fight_tick(&mut b, 0);
            }
            assert_eq!(remaining(&b), 1);
            fight_tick(&mut b, 0);
            assert_eq!(b.collision.get(coll).f1 & f1::INVISIBLE, 0);
            assert!(played(&b, "appear"));
            play_chip(&mut b, 1 - side, "cannon", 80);
            assert_eq!(b.objects.get(user).hp, 960);
        }
    }
}

#[test]
fn exe1_repair_restores_only_the_original_nine_panels_without_reversing_steal() {
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    let roles = &c.rules().panels.roles;
    for side in 0..2 {
        let mut b = start_fight_with_chip_on_side(&c, &base, &base, "repair", side);
        play_chip(&mut b, 1 - side, "steal", 260);
        let front = if side == 0 { 3 } else { 4 };
        assert_eq!(b.field.panel(front, 1).unwrap().alliance as usize, 1 - side);
        for x in 1..=6 {
            assert!(b.break_empty_panel(x, 1));
            assert!(b.crack_panel(x, 2));
            assert!(b.crack_panel(x, 3));
        }
        fight_tick_on_side(&mut b, side, keys::A);
        for _ in 0..200 {
            fight_tick(&mut b, 0);
        }
        for x in 1..=6 {
            let home = usize::from(x > 3) == side;
            for y in 1..=3 {
                let expected = if home { roles.normal } else if y == 1 { roles.broken } else { roles.cracked };
                assert_eq!(b.field.panel(x, y).unwrap().kind, expected, "({x},{y}) for side {side}");
            }
        }
        assert_eq!(b.field.panel(front, 1).unwrap().alliance as usize, 1 - side);
    }
}

#[test]
fn exe1_metguard_needs_startup_and_blocks_without_counter_until_release_or_timeout() {
    use saito_battle::collision::f1;
    let c = exe1();
    let base = Builds::of(&c, "exe1").unwrap().new_build(&c, "").unwrap();
    for side in 0..2 {
        let mut b = start_fight_with_chip_on_side(&c, &base, &base, "metguard", side);
        let user = b.player(side as u8).unwrap();
        let enemy = b.player(1 - side as u8).unwrap();
        let coll = b.objects.get(user).collision.unwrap();
        let guarded = |b: &Battle| b.collision.get(coll).f1 & f1::GUARD != 0;
        for _ in 0..10 {
            fight_tick_on_side(&mut b, side, keys::A);
            if played(&b, "guard") {
                break;
            }
        }
        assert!(played(&b, "guard"));
        for t in 0..8 {
            assert!(!guarded(&b), "startup {t}");
            fight_tick_on_side(&mut b, side, keys::A);
        }
        assert!(guarded(&b));
        let mut cancel = b.clone();
        fight_tick(&mut cancel, 0);
        assert!(!guarded(&cancel));
        play_chip(&mut cancel, 1 - side, "cannon", 80);
        assert_eq!(cancel.objects.get(user).hp, 960);

        let mut flash = false;
        let mut white_flash = false;
        for t in 0..180 {
            assert!(guarded(&b), "guard tick {t}");
            let mut input = [PlayerTick::default(), PlayerTick::default()];
            input[side].held = if t < 90 { keys::A } else { keys::B };
            input[1 - side].held = if t == 5 || t == 110 { keys::B } else { 0 };
            b.tick(&input, TickEvents::default());
            flash |= visible_sprites(&b, "metguard").iter().any(|&r| b.objects.sprite(r).anim == 2);
            white_flash |= visible_sprites(&b, "metguard").iter().any(|&r| b.objects.sprite(r).look.white);
            assert!(visible_sprites(&b, "guts-wave").is_empty());
        }
        assert!(flash);
        assert!(white_flash, "metguard shield must flash white on block without attachment clobber");
        assert!(!guarded(&b));
        assert_eq!(b.objects.get(user).hp, 1000);
        assert_eq!(b.objects.get(enemy).hp, 1000);
    }
}

#[test]
fn exe1_deletion_uses_0x73_sfx_player_flash_and_spiral_orbs() {
    use saito_battle::content::SoundRole;

    let content = exe1();
    let builds = Builds::of(&content, "exe1").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // 1. Replacing Candle1 spawns `deletion` (00-ce), never `player-deletion` (00-e2).
    let mut b_obs = open_custom_screen(&content, &base, &base, 11);
    confirm_into_fight(&mut b_obs, &[]);
    let roles = b_obs.roles();
    assert_eq!(content.assets.sounds[roles.sound(SoundRole::OwnHit).0 as usize], "damage", "EXE1 own_hit must map to damage (0x71)");
    assert_eq!(content.assets.sounds[roles.sound(SoundRole::Deleted).0 as usize], "navi-deleted", "EXE1 player deleted role must map to navi-deleted (0x73)");
    play_chip(&mut b_obs, 0, "candle1", 220);
    chip_battle::inject_chip(&mut b_obs, &content, 0, ids::chip(&content, "exe1", "candle1").unwrap());
    let mut saw_obj_explosion = false;
    let mut saw_player_flash = false;
    for t in 0..180 {
        b_obs.tick(&[PlayerTick { held: if t == 0 { keys::A } else { 0 }, ..Default::default() }, PlayerTick::default()], TickEvents { link_closed: true, ..Default::default() });
        saw_obj_explosion |= !visible_sprites(&b_obs, "deletion").is_empty();
        saw_player_flash |= !visible_sprites(&b_obs, "player-deletion").is_empty();
    }
    assert!(saw_obj_explosion, "EXE1 Candle1 replacement must spawn object deletion sprite (00-ce)");
    assert!(!saw_player_flash, "EXE1 obstacle removal must never spawn player-deletion flash (00-e2)");

    // 2. Player KO plays navi-deleted (0x73), spawns player-deletion (00-e2), keeps anim 0,
    //    and bursts 8 spiraling checkerboard deletion-orb (00-db) objects.
    let mut b = open_custom_screen(&content, &base, &base, 7);
    confirm_into_fight(&mut b, &[]);
    let p1 = b.player(1).unwrap();
    b.objects.get_mut(p1).hp = 1;
    let mut played_navi_deleted = false;
    let mut played_virus_deleted = false;
    let mut saw_ko_flash = false;
    let mut saw_ko_obj_explosion = false;
    let mut saw_all_8_directions = false;
    let mut saw_even_4 = false;
    let mut saw_odd_4 = false;
    let mut saw_spiral_x_drift = false;
    let mut ended = false;
    for t in 0..260 {
        let input = if t == 0 { [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()] } else { idle };
        b.tick(&input, TickEvents { link_closed: true, ..Default::default() });
        played_navi_deleted |= played(&b, "navi-deleted");
        played_virus_deleted |= played(&b, "deleted");
        saw_ko_flash |= !visible_sprites(&b, "player-deletion").is_empty();
        saw_ko_obj_explosion |= !visible_sprites(&b, "deletion").is_empty();
        let orbs: Vec<_> = b
            .objects
            .in_order()
            .filter(|&r| b.objects.sprite(r).id.is_some_and(|i| content.assets.sprites[i.0 as usize] == "deletion-orb"))
            .collect();
        if orbs.len() == 8 {
            let mut dirs: Vec<u8> = orbs.iter().map(|&r| b.objects.get(r).action).collect();
            dirs.sort_unstable();
            assert_eq!(dirs, vec![0, 1, 2, 3, 4, 5, 6, 7], "all 8 orb directions 0..7 must be preserved after init");
            saw_all_8_directions = true;
            let timer = b.objects.get(orbs[0]).timer;
            if timer <= 20 {
                let even_vis = orbs.iter().filter(|&&r| b.objects.get(r).action % 2 == 0 && b.visible_to(r, 0)).count();
                let odd_vis = orbs.iter().filter(|&&r| b.objects.get(r).action % 2 == 1 && b.visible_to(r, 0)).count();
                assert!(
                    (even_vis == 4 && odd_vis == 0) || (even_vis == 0 && odd_vis == 4),
                    "expected 4-vs-0 checkerboard visibility on tick {timer}, got even={even_vis}, odd={odd_vis}"
                );
                if even_vis == 4 {
                    saw_even_4 = true;
                } else {
                    saw_odd_4 = true;
                }
            }
            if let Some(&o0) = orbs.iter().find(|&&r| b.objects.get(r).action == 0) {
                let obj = b.objects.get(o0);
                if obj.timer >= 5 && obj.pos.x != obj.vel.x {
                    saw_spiral_x_drift = true;
                }
            }
        }
        if b.round_end().is_some() {
            ended = true;
            break;
        }
    }
    assert!(played_navi_deleted, "EXE1 player KO must play navi-deleted (0x73)");
    assert!(!played_virus_deleted, "EXE1 player KO must not play virus/obstacle deleted (0x70)");
    assert!(saw_ko_flash, "EXE1 player KO must spawn player-deletion flash (00-e2)");
    assert!(!saw_ko_obj_explosion, "EXE1 player KO must not spawn obstacle deletion explosion (00-ce)");
    assert!(saw_all_8_directions, "EXE1 player KO must spawn 8 orbs with distinct directions 0..7");
    assert!(saw_even_4 && saw_odd_4, "EXE1 deletion orbs must alternate 4 even / 4 odd checkerboard visibility");
    assert!(saw_spiral_x_drift, "EXE1 deletion orbs must spiral off their initial cardinal axis");
    assert!(ended, "EXE1 player KO must complete cleanly into RoundEnd");
}

#[path = "exe1/chips.rs"]
mod chips;

#[path = "exe1/navis.rs"]
mod navis;

#[path = "exe1/combos.rs"]
mod combos;

#[path = "support/gen1_field.rs"]
mod gen1_field;

const DRAIN_TICKS: [u16; 4] = [1, 3, 5, 7];

fn field_battle(chip: &str, side: usize) -> Battle {
    let c = exe1();
    let mut b = chip_battle::ready_battle(&c, "exe1");
    chip_battle::inject_chip(&mut b, &c, side, ids::chip(&c, "exe1", chip).unwrap());
    b
}
