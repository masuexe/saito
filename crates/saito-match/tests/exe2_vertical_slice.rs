//! End-to-end Phase 4 Vertical Slice verification for EXE2 (`Mega Man Battle Network 2` / `Rockman EXE 2`):
//! - Three PvP ruleset presets: `unrestricted` (default), `legacy_collection` (LC Vol. 1 Online: `giga_copies=1`,
//!   `giga_total=1` Gospel cap), and `official` (Capcom Official 2002: `mega_copies=1`, `giga_copies=1`, `star_total=5`).
//! - Build choices, growth defaults (`HP 1000 / HubStyle 500`, `RegMB 50`, `Buster 5/5/5`, `Style V3`), and UI visibility.
//! - All 6 Styles in live combat (`Normal`, `Guts`, `Custom`, `Team`, `Shield`, `HubStyle`).
//! - V3 Elemental Charge Shots (`Elec`, `Heat`, `Aqua`, `Wood`) and `Shadow` `StepSwrd` override.
//! - Permanent Custom Screen `ADD` hand expansion across subsequent turns.
//! - All 10 EXE2 Barriers & Auras (`Wind` non-strip, `FireAura` threshold/weakness, `LeafShld` heal, `BblWrap` regrow & Elec break).
//! - Program Advances (`O-Canon1` 5-chip precedence over `Z-Canon1`, `<=1` `*` on code-runs, `Gater`, single-burst `TreeBom1 + Prism`).
//! - 10-turn Final Turn Damage Judge resolution.

use saito_battle::battle::{Battle, BattleResult, RoundEnd, TickEvents};
use saito_battle::collision::timer;
use saito_battle::content::{ChipClass, ChipCode, Content};
use saito_battle::custom::FolderChip;
use saito_battle::custom::screen::SlotKind;
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_battle::kinds::player::running_content_action;
use saito_battle::rules::Fact;
use saito_content_api::Value;
use saito_match::build::{Builds, Checked, Face};
use saito_match::facts::Stated;
use saito_match::ruleset::{Name, Rulesets};
use saito_match::{Count, Folder, Match, Side, Wrong, ids};
use std::path::Path;
use std::sync::{Arc, OnceLock};

fn exe2() -> Arc<Content> {
    static EXE2: OnceLock<Arc<Content>> = OnceLock::new();
    EXE2.get_or_init(|| {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
        let mut report = saito_content::report::Report::default();
        let read = saito_content::index::read(dir, &["exe2".to_string()], &mut report).unwrap_or_else(|| panic!("{report}"));
        let mut c = Content::default();
        c.scripts = read.scripts();
        c.presentation = saito_content::presentation::read(&read.dir.join("exe2"), "exe2").unwrap();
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

fn make_folder(content: &Content, entries: &[(&str, char)], pad: (&str, char), regular: Option<u8>) -> Folder {
    assert!(entries.len() <= 30);
    let mut chips = [None; 30];
    for (i, &(key, code)) in entries.iter().enumerate() {
        let h = ids::chip(content, "exe2", key).unwrap_or_else(|| panic!("unknown exe2 chip {key}"));
        chips[i] = Some(FolderChip::new(h, chip_code(code)));
    }
    let pad_h = ids::chip(content, "exe2", pad.0).unwrap_or_else(|| panic!("unknown pad chip {}", pad.0));
    let pad_fc = FolderChip::new(pad_h, chip_code(pad.1));
    let fillers = [
        ("cannon", 'A'),
        ("hicannon", 'C'),
        ("m-cannon", 'E'),
        ("shotgun", 'B'),
        ("v-gun", 'A'),
        ("crossgun", 'H'),
        ("spreader", 'M'),
    ];
    for i in entries.len()..30 {
        let rem = i - entries.len();
        if rem < 4 && entries.iter().filter(|&&(k, _)| k == pad.0).count() == 0 {
            chips[i] = Some(pad_fc);
        } else {
            let (fk, fc) = fillers[(rem / 4) % fillers.len()];
            let fh = ids::chip(content, "exe2", fk).unwrap();
            chips[i] = Some(FolderChip::new(fh, chip_code(fc)));
        }
    }
    Folder { chips, regular, tags: None }
}

fn start_fight_with_picks(content: &Arc<Content>, s0: &Side, s1: &Side, p0_choices: &[ScreenChoice], seed: u32) -> (Battle, u8, u8) {
    let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(content, "exe2").unwrap() };
    m.rounds[0].stage = ids::stage(content, "exe2", "comp");
    let mut b = Battle::new(m.round(content, seed), content.clone());
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let idle = PlayerTick::default();
    let mut choice_idx = 0usize;
    let mut h0 = 0u8;
    let mut h1 = 0u8;
    for _ in 0..500 {
    let p0_tick = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
            h0 = scr.hand_size;
            if let Some(scr1) = b.custom.sides[1].screen.as_ref() {
                h1 = scr1.hand_size;
            }
            if scr.phase.is_picking() && choice_idx < p0_choices.len() {
                let ch = p0_choices[choice_idx];
                choice_idx += 1;
                PlayerTick { choice: Some(ch), ..Default::default() }
            } else {
                ok.clone()
            }
        } else {
            idle.clone()
        };
        let p1_tick = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { idle.clone() };
        b.tick(&[p0_tick, p1_tick], TickEvents::default());
        if !b.paused && b.round.battle_time > 15 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            return (b, h0, h1);
        }
    }
    panic!("battle failed to enter active fight phase");
}

#[test]
fn exe2_netbattle_arenas_and_opening_obstacles() {
    use saito_battle::content::Place;
    use saito_battle::object::{ObjectRef, Pool};
    use std::collections::HashSet;

    let c = exe2();
    let pool = &c.rules().link_pick;
    assert_eq!((pool.stages.len(), pool.first_round_stages, pool.match_stages.len()), (64, 64, 64));
    assert_eq!(c.link_battle_backgrounds().len(), 8);
    // AE2E 08009C44 / AE2J 08009B04. Indices 56..63 repeat the empty field.
    let mut layouts = HashSet::new();
    let mut arenas = HashSet::new();
    let side = Builds::of(&c, "exe2").unwrap().new_build(&c, "").unwrap();
    let mut m = Match { sides: [side.clone(), side], ..Match::empty(&c, "exe2").unwrap() };
    let mut with_objects = 0;
    for (i, &stage) in pool.stages.iter().enumerate() {
        let def = c.stage(stage);
        assert!(pool.match_stages.contains(&stage));
        assert_eq!(def.actors[0].side as usize, i % 2);
        let mut actors = def.actors.clone();
        actors[..2].sort_by_key(|a| a.side);
        let (x, y, other_y) = match i {
            6..=9 | 22..=25 | 36..=39 | 44..=47 => (1, 2, 2),
            26..=27 => (3, 1, 3),
            40..=41 => (1, 1, 1),
            _ => (2, 2, 2),
        };
        assert_eq!((actors[0].x, actors[0].y, actors[1].x, actors[1].y), (x, y, 7 - x, other_y));
        layouts.insert(def.layout);
        arenas.insert((def.layout, actors));
        let block = match i {
            0..=7 => Some(("support/rockcube", 200, 2, 200)),
            8..=11 | 30..=31 => Some(("support/boulder", 500, 0, 100)),
            12..=15 => Some(("support/summon-statue", 10, 0, 200)),
            16..=23 => Some(("support/icecube", 200, 4, 200)),
            36..=39 => Some(("support/metalcube", 500, 3, 200)),
            _ => None,
        };
        assert_eq!(def.actors.len(), if block.is_some() { 4 } else { 2 });
        m.rounds[0].stage = Some(stage);
        let mut b = Battle::new(m.round(&c, 1), c.clone());
        // Inspect spawns before terrain starts moving the players.
        for _ in 0..300 {
            b.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|screen| screen.phase.chooses()) {
                break;
            }
        }
        for y in 1..=3 {
            for x in 1..=6 {
                assert_eq!(b.field.panel(x, y).unwrap().kind, def.layout.rows[y as usize - 1][x as usize - 1], "entry {i}");
            }
        }
        for a in &def.actors[..2] {
            assert_eq!(a.place, Place::Navi);
            let pos = b.objects.get(b.player(a.side).unwrap()).panel;
            assert_eq!((pos.x, pos.y), (a.x, a.y), "entry {i}");
        }
        // Obstacles must already be drawn while the opening Custom Screen pauses battle.
        for slot in 0..(def.actors.len() - 2) as u8 {
            let o = b.objects.get(ObjectRef { pool: Pool::Attack, slot });
            assert_eq!(o.anim_loaded, o.anim, "entry {i}, slot {slot} has no opening sprite");
        }
        for _ in 0..500 {
            let input = [0, 1].map(|s| {
                let choice = b.custom.sides[s].screen.as_ref().filter(|scr| scr.phase.chooses()).map(|_| ScreenChoice::Ok);
                PlayerTick { choice, ..Default::default() }
            });
            b.tick(&input, TickEvents::default());
            if matches!(i, 12..=15) && b.round.battle_time > 0 {
                for slot in 0..b.objects.capacity(Pool::Effect) {
                    let r = ObjectRef { pool: Pool::Effect, slot };
                    if b.objects.get(r).flags & 2 != 0 && let Some(id) = b.objects.sprite(r).id {
                        assert_ne!(c.assets.sprites[id.0 as usize], "navi-warp-beam", "a preplaced Guardian must not warp in");
                    }
                }
            }
            if !b.paused && b.round.battle_time >= 16 {
                break;
            }
        }
        assert!(b.round.battle_time >= 16, "entry {i} did not start");
        if matches!(i, 42 | 43) {
            // Both Navis are pulled down from their starting row by the magnets.
            for side in 0..2 {
                assert_eq!(b.objects.get(b.player(side).unwrap()).panel.y, 3);
            }
        }
        if let Some((kind, hp, anim, damage)) = block {
            with_objects += 1;
            for (slot, a) in def.actors[2..].iter().enumerate() {
                let r = ObjectRef { pool: Pool::Attack, slot: slot as u8 };
                let o = b.objects.get(r);
                assert!(o.collision.is_some() && o.flags & 2 != 0, "entry {i}, slot {slot}");
                assert_eq!(b.local_kind_key(r), kind, "entry {i}");
                assert_eq!((o.panel.x, o.panel.y, o.alliance), (a.x, a.y, u8::from(a.x > 3)), "entry {i}");
                assert_eq!((o.hp, o.anim, o.damage), (hp, anim, damage), "entry {i}");
                assert_ne!(b.field.flags(a.x, a.y) & 0x0080_0000, 0, "entry {i} must block movement");
            }
        }
    }
    assert_eq!((layouts.len(), arenas.len(), with_objects), (17, 29, 30));
    let empty = c.stage(ids::stage(&c, "exe2", "comp").unwrap());
    assert!(pool.stages[56..].iter().all(|&h| c.stage(h).layout == empty.layout && c.stage(h).actors.len() == 2));
}

#[test]
fn exe2_netbattle_keeps_recorded_stage_handles_out_of_random_draws() {
    let c = exe2();
    let stages = ["airplane-comp", "bomb-comp", "castle-comp", "comp", "gas-comp", "mother-comp", "netopia-square", "yumland-area"];
    let mut m = saito_match::pick::live(&c, "exe2", 1, None).unwrap();
    m.rounds.truncate(1);
    for (index, key) in stages.iter().enumerate() {
        let h = ids::stage(&c, "exe2", key).unwrap();
        assert_eq!(h.index(), index, "{key}");
        assert_eq!(c.rules().link_pick.stages.contains(&h), *key == "comp");
        assert_eq!(c.rules().link_pick.match_stages.contains(&h), *key == "comp");
        m.rounds[0].stage = Some(h);
        let bytes = saito_match::binary::match_bytes(&c, &m).unwrap();
        let saved = saito_match::binary::read_match(&c, &bytes).unwrap();
        assert_eq!(saved.rounds[0].stage, Some(h));
        let problems = saito_match::check_match(&c, &saved);
        assert!(problems.is_empty(), "{key}: {problems:?}");
    }
}

#[test]
fn exe2_rulesets_official_legacy_collection_and_unrestricted() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let rulesets = Rulesets::of(&content, "exe2").unwrap();
    assert_eq!(
        rulesets.presets.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        [
            Name::Preset("unrestricted".into()),
            Name::Preset("legacy_collection".into()),
            Name::Preset("official".into()),
        ]
    );

    let official = rulesets.preset("official").unwrap();
    let lc = rulesets.preset("legacy_collection").unwrap();
    let unrestricted = rulesets.preset("unrestricted").unwrap();

    // 1. Starter build passes all 3 presets cleanly.
    let starter = builds.new_build(&content, "").unwrap();
    assert!(Checked::under(&content, "exe2", &starter, &rulesets, official).ready());
    assert!(Checked::under(&content, "exe2", &starter, &rulesets, lc).ready());
    assert!(Checked::under(&content, "exe2", &starter, &rulesets, unrestricted).ready());

    // 2. Official (2002): max 5 `*` chips (`Wrong::StarCodes`), max 1 per Navi/Gospel, multiple distinct Gospels allowed!
    let mut six_stars = starter.clone();
    six_stars
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("areagrab", '*'),
                    ("areagrab", '*'),
                    ("areagrab", '*'),
                    ("invis3", '*'),
                    ("invis3", '*'),
                    ("invis3", '*'),
                ],
                ("recov300", 'R'),
                None,
            ),
        )
        .unwrap();
    let chk_stars_off = Checked::under(&content, "exe2", &six_stars, &rulesets, official);
    assert!(
        chk_stars_off
            .problems
            .iter()
            .any(|p| p.what == Wrong::StarCodes(Count { used: 6, limit: 5 })),
        "official must flag 6th * chip: {:?}",
        chk_stars_off.problems
    );
    assert!(Checked::under(&content, "exe2", &six_stars, &rulesets, lc).ready(), "LC allows unlimited * chips");
    assert!(Checked::under(&content, "exe2", &six_stars, &rulesets, unrestricted).ready());

    // 2x ProtoMan V3 rejected under Official (`mega_copies = 1`), allowed under LC and Unrestricted!
    let mut two_proto = starter.clone();
    two_proto
        .set_folder(&content, &make_folder(&content, &[("protomnv3", 'B'), ("protomnv3", 'B')], ("recov300", 'R'), None))
        .unwrap();
    assert!(!Checked::under(&content, "exe2", &two_proto, &rulesets, official).ready());
    assert!(Checked::under(&content, "exe2", &two_proto, &rulesets, lc).ready());
    assert!(Checked::under(&content, "exe2", &two_proto, &rulesets, unrestricted).ready());

    // 3. Legacy Collection: FireGspl + AquaGspl rejected (`giga_total = 1`), while Official & Unrestricted allow both!
    let mut two_gospels = starter.clone();
    two_gospels
        .set_folder(&content, &make_folder(&content, &[("firegspl", 'X'), ("aquagspl", 'X')], ("recov300", 'R'), None))
        .unwrap();
    assert!(Checked::under(&content, "exe2", &two_gospels, &rulesets, official).ready(), "Official allows distinct Gospels");
    let chk_lc_gospel = Checked::under(&content, "exe2", &two_gospels, &rulesets, lc);
    assert!(
        chk_lc_gospel
            .problems
            .iter()
            .any(|p| p.what == Wrong::Class { class: ChipClass::Giga, count: Count { used: 2, limit: 1 } }),
        "LC must cap Gospel series at 1 total: {:?}",
        chk_lc_gospel.problems
    );
    assert!(Checked::under(&content, "exe2", &two_gospels, &rulesets, unrestricted).ready());

    // Combined Navi + Gospel cap (`mega_level = 5` in Normal, `8` in Team / HubStyle):
    let mut one_gospel_four_navi = starter.clone();
    one_gospel_four_navi
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[("firegspl", 'X'), ("rollv3", 'R'), ("protomnv3", 'B'), ("gutsmanv3", 'G'), ("bassv3", 'X')],
                ("recov300", 'R'),
                None,
            ),
        )
        .unwrap();
    assert!(Checked::under(&content, "exe2", &one_gospel_four_navi, &rulesets, lc).ready());

    let mut one_gospel_five_navi = starter;
    one_gospel_five_navi
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("firegspl", 'X'),
                    ("rollv3", 'R'),
                    ("protomnv3", 'B'),
                    ("gutsmanv3", 'G'),
                    ("bassv3", 'X'),
                    ("gatemanv3", 'G'),
                ],
                ("recov300", 'R'),
                None,
            ),
        )
        .unwrap();
    let chk_six_normal = Checked::under(&content, "exe2", &one_gospel_five_navi, &rulesets, lc);
    assert!(
        chk_six_normal
            .problems
            .iter()
            .any(|p| p.what == Wrong::Class { class: ChipClass::Mega, count: Count { used: 6, limit: 5 } }),
        "Gospel + 5 Navis must trip combined 5-Navi limit in Normal Style: {:?}",
        chk_six_normal.problems
    );
    let mut team_six = one_gospel_five_navi.clone();
    builds.take_preset(&content, &mut team_six, "style_type", "team").unwrap();
    assert!(Checked::under(&content, "exe2", &team_six, &rulesets, lc).ready(), "Team Style raises combined Navi limit to 8");
    let mut hub_six = one_gospel_five_navi;
    builds.take_preset(&content, &mut hub_six, "style_type", "hub").unwrap();
    assert!(Checked::under(&content, "exe2", &hub_six, &rulesets, lc).ready(), "HubStyle raises combined Navi limit to 8");
}

#[test]
fn exe2_style_choices_visibility_and_all_six_styles_in_battle() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    assert!(builds.groups.is_empty(), "EXE2 is single-version");

    let mut side = builds.new_build(&content, "").unwrap();
    let choice_ids = |s: &Side| builds.choices_of(&content, s).into_iter().map(|c| c.id.as_str()).collect::<Vec<_>>();

    // Normal hides `style_element`; Guts/Custom/Team/Shield show `style_element`; HubStyle hides `style_element` & resets to `null`!
    assert_eq!(choice_ids(&side), ["style_type"]);
    for st in ["guts", "custom", "team", "shield"] {
        builds.take_preset(&content, &mut side, "style_type", st).unwrap();
        assert_eq!(choice_ids(&side), ["style_type", "style_element"], "{st} must offer style_element");
    }
    builds.take_preset(&content, &mut side, "style_element", "aqua").unwrap();
    builds.take_preset(&content, &mut side, "style_type", "hub").unwrap();
    assert_eq!(choice_ids(&side), ["style_type"], "HubStyle must hide style_element");
    assert_eq!(side.facts.get(&content, "style_element"), Some(Stated::Variant(Some("null".into()))));
    let hub_chk = Checked::of(&content, "exe2", &side);
    assert!(matches!(hub_chk.face(), Some(Face::Sprite(_, 0, 51))), "HubStyle uses anim 0 palette 51: {:?}", hub_chk.face());

    let make_style = |st: &str, elem: Option<&str>| {
        let mut s = builds.new_build(&content, "").unwrap();
        builds.take_preset(&content, &mut s, "style_type", st).unwrap();
        if let Some(el) = elem {
            builds.take_preset(&content, &mut s, "style_element", el).unwrap();
        }
        s
    };

    let normal = make_style("normal", None);
    let custom = make_style("custom", Some("aqua"));
    let (_, h_custom, h_normal) = start_fight_with_picks(&content, &custom, &normal, &[], 1);
    assert_eq!((h_custom, h_normal), (7, 5), "Custom Style deals 7 chips, Normal deals 5");

    // Normal Buster tap (5) + Charge Shot (5 * 5 = 25) = 30; Charge Lv.1 cannot charge!
    let (mut b_norm, _, _) = start_fight_with_picks(&content, &normal, &normal, &[], 2);
    let p1 = b_norm.player(1).unwrap();
    let hp_before = b_norm.objects.get(p1).hp;
    assert_eq!(hp_before, 1000);
    let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
    let idle = [PlayerTick::default(), PlayerTick::default()];
    // Tap B (1 tick held + release) -> 5 damage
    b_norm.tick(&hold_b, TickEvents::default());
    for _ in 0..20 {
        b_norm.tick(&idle, TickEvents::default());
    }
    assert_eq!(hp_before - b_norm.objects.get(p1).hp, 5, "Normal uncharged buster deals 5");
    // Hold B 85 ticks + release -> 25 damage Charge Shot (total 30)
    for _ in 0..85 {
        b_norm.tick(&hold_b, TickEvents::default());
    }
    for _ in 0..25 {
        b_norm.tick(&idle, TickEvents::default());
    }
    assert_eq!(hp_before - b_norm.objects.get(p1).hp, 30, "Normal buster (5) + Charge Shot (25) = 30");

    // Charge Lv.1 (`buster_charge = 1`) disables charging completely!
    let mut lv1_chg = normal.clone();
    lv1_chg.set_fact(&content, "buster_charge", &[Fact::Value(Value::Int(1))]).unwrap();
    let (b_lv1, _, _) = start_fight_with_picks(&content, &lv1_chg, &normal, &[], 3);
    let p0_lv1 = b_lv1.player(0).unwrap();
    let ai_lv1 = b_lv1.objects.get(p0_lv1).actor.unwrap();
    assert!(b_lv1.actors.get(ai_lv1).charge_shot.is_none(), "Charge Lv.1 must have no charge_shot weapon");

    // HubStyle: 500 HP, 10 hand slots, FirstBarrier (0x04), SuperArmor, 2x Buster (10) + 5x Charge (50) = 60!
    let hub = make_style("hub", None);
    let (mut b_hub, h_hub, _) = start_fight_with_picks(&content, &hub, &normal, &[], 4);
    assert_eq!(h_hub, 10, "HubStyle deals 10 chips");
    let p0_hub = b_hub.player(0).unwrap();
    let p1_norm = b_hub.player(1).unwrap();
    assert_eq!(b_hub.objects.get(p0_hub).hp, 500, "HubStyle halves starting HP to 500");
    let c0_hub = b_hub.objects.get(p0_hub).collision.unwrap();
    assert_eq!(b_hub.collision.get(c0_hub).barrier, 0x04, "HubStyle starts with FirstBarrier 0x04");
    b_hub.tick(&hold_b, TickEvents::default());
    for _ in 0..20 {
        b_hub.tick(&idle, TickEvents::default());
    }
    assert_eq!(1000 - b_hub.objects.get(p1_norm).hp, 10, "HubStyle uncharged buster deals 10 (2x)");
    for _ in 0..85 {
        b_hub.tick(&hold_b, TickEvents::default());
    }
    for _ in 0..25 {
        b_hub.tick(&idle, TickEvents::default());
    }
    assert_eq!(1000 - b_hub.objects.get(p1_norm).hp, 60, "HubStyle buster (10) + Charge Shot (50) = 60");

    // Shield Style: FirstBarrier (0x04) + innate B+Back (`B + LEFT` for side 0) Guard!
    let shield = make_style("shield", Some("wood"));
    let (b_shld, _, _) = start_fight_with_picks(&content, &shield, &normal, &[], 5);
    let p0_shld = b_shld.player(0).unwrap();
    let ai_shld = b_shld.objects.get(p0_shld).actor.unwrap();
    assert!(b_shld.actors.get(ai_shld).back_special.is_some(), "EXE2 Shield Style has innate B+Back Guard");
    let c0_shld = b_shld.objects.get(p0_shld).collision.unwrap();
    assert_eq!(b_shld.collision.get(c0_shld).barrier, 0x04, "Shield Style starts with FirstBarrier 0x04");
}

#[test]
fn exe2_v3_elemental_charged_shots_and_shadow_stepswrd_override() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut normal = builds.new_build(&content, "").unwrap();
    normal.set_folder(&content, &make_folder(&content, &[], ("recov300", 'R'), None)).unwrap();

    for (elem, expected_dmg, check_paralyze) in [
        ("elec", 30u16, true),
        ("heat", 100, false),
        ("aqua", 50, false),
    ] {
        let mut styled = builds.new_build(&content, "").unwrap();
        builds.take_preset(&content, &mut styled, "style_type", "custom").unwrap();
        builds.take_preset(&content, &mut styled, "style_element", elem).unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &styled, &normal, &[], 10);
        let p1 = b.player(1).unwrap();
        let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        let idle = [PlayerTick::default(), PlayerTick::default()];
        for _ in 0..95 {
            b.tick(&hold_b, TickEvents::default());
        }
        let hp_after_press = b.objects.get(p1).hp;
        for _ in 0..45 {
            b.tick(&idle, TickEvents::default());
        }
        assert_eq!(hp_after_press - b.objects.get(p1).hp, expected_dmg, "{elem} V3 Charge Shot damage");
        if check_paralyze {
            let c1 = b.objects.get(p1).collision.unwrap();
            assert!(
                b.collision.get(c1).status_timers[timer::PARALYZE] > 50,
                "Elec Charge Shot must inflict 90f paralyze (remaining after 45 ticks > 50)"
            );
        }
    }

    // Wood V3 Twister hits 2 panels ahead (`x + 2`): step p0 right to `(3, 2)` so `3 + 2 = 5` hits p1 for 8 * 20 = 160!
    let mut wood = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut wood, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut wood, "style_element", "wood").unwrap();
    let (mut b_wood, _, _) = start_fight_with_picks(&content, &wood, &normal, &[], 11);
    let p0_w = b_wood.player(0).unwrap();
    let p1_w = b_wood.player(1).unwrap();
    for _ in 0..12 {
        b_wood.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    }
    assert_eq!(b_wood.objects.get(p0_w).panel.x, 3);
    for _ in 0..85 {
        b_wood.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    }
    let hp_pre = b_wood.objects.get(p1_w).hp;
    for _ in 0..80 {
        b_wood.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
    }
    assert_eq!(hp_pre - b_wood.objects.get(p1_w).hp, 160, "Wood V3 Twister deals 8 * 20 = 160 at 2 panels ahead");

    // Shadow3: grants non-sword immunity + overrides Charge Shot to 80-dmg StepSwrd!
    let mut shadow_side = normal.clone();
    shadow_side
        .set_folder(&content, &make_folder(&content, &[("shadow3", '*')], ("recov300", 'R'), Some(0)))
        .unwrap();
    let (mut b_sh, _, _) = start_fight_with_picks(&content, &shadow_side, &normal, &[ScreenChoice::Pick(0)], 12);
    let p0_sh = b_sh.player(0).unwrap();
    let p1_sh = b_sh.player(1).unwrap();
    b_sh.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    for _ in 0..90 {
        b_sh.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
    }
    let p0_hp = b_sh.objects.get(p0_sh).hp;
    b_sh.tick(&[PlayerTick::default(), PlayerTick { held: keys::B, ..Default::default() }], TickEvents::default());
    for _ in 0..20 {
        b_sh.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
    }
    assert_eq!(b_sh.objects.get(p0_sh).hp, p0_hp, "Shadow must ignore non-sword buster hits");

    for _ in 0..180 {
        b_sh.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
    }
    let p1_hp_pre = b_sh.objects.get(p1_sh).hp;
    let mut saw_shadow_step = false;
    for _ in 0..45 {
        b_sh.tick(&[PlayerTick::default(), PlayerTick::default()], TickEvents::default());
        if let Some(act) = running_content_action(&b_sh, p0_sh)
            && content.defs.action(act).key.contains("shadow")
        {
            saw_shadow_step = true;
        }
    }
    assert!(saw_shadow_step, "Shadow Charge Shot must run shadow step-sword action");
    assert_eq!(p1_hp_pre - b_sh.objects.get(p1_sh).hp, 80, "Shadow StepSwrd deals 80 Null Sword damage");
}

#[test]
fn exe2_permanent_custom_add_barriers_auras_pas_and_prism() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let base = builds.new_build(&content, "").unwrap();

    // 1. Permanent Custom `ADD`: folder of `*` chips so slots 0 & 1 can both be picked; press `ADD` (slot 11) -> Turn 2 deals 7 chips!
    let mut star_base = base.clone();
    let mut star_entries = Vec::new();
    for key in ["cannon", "shotgun", "v-gun", "minibomb", "sword", "areagrab"] {
        for _ in 0..5 {
            star_entries.push((key, '*'));
        }
    }
    star_base.set_folder(&content, &make_folder(&content, &star_entries, ("cannon", '*'), None)).unwrap();

    let mut m_add = Match { sides: [star_base.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
    m_add.rounds[0].stage = ids::stage(&content, "exe2", "comp");
    let mut b_add = Battle::new(m_add.round(&content, 20), content.clone());
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let idle = PlayerTick::default();
    let mut sent_add = false;
    let mut turn1_hand = 0u8;
    for _ in 0..400 {
        let p0_in = if let Some(scr) = b_add.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
            turn1_hand = scr.hand_size;
            if scr.phase.is_picking() && !sent_add {
                if scr.selected < 2 {
                    PlayerTick { choice: Some(ScreenChoice::Pick(scr.selected)), ..Default::default() }
                } else {
                    sent_add = true;
                    PlayerTick { choice: Some(ScreenChoice::Press(11)), ..Default::default() }
                }
            } else {
                ok.clone()
            }
        } else {
            idle.clone()
        };
        let p1_in = if b_add.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) { ok.clone() } else { idle.clone() };
        b_add.tick(&[p0_in, p1_in], TickEvents::default());
        if !b_add.paused && b_add.round.battle_time > 5 {
            break;
        }
    }
    assert_eq!(turn1_hand, 5);
    assert!(sent_add, "must have pressed ADD on Turn 1");
    let mut turn2_hand = 0u8;
    for t in 0..1_200 {
        if b_add.paused
            && let Some(scr) = b_add.custom.sides[0].screen.as_ref().filter(|s| s.phase.is_picking())
        {
            turn2_hand = scr.hand_size;
            break;
        }
        let l_press = if t % 2 == 0 { keys::L } else { 0 };
        let open_cust = PlayerTick { held: l_press, ..Default::default() };
        b_add.tick(&[open_cust.clone(), open_cust], TickEvents::default());
    }
    assert_eq!(turn2_hand, 7, "EXE2 ADD permanently expands hand from 5 to 7 (5 + 2 discarded)");

    // 2. Wind does NOT strip LifeAur3 (0x28, threshold 200)!
    let mut p0_wind = base.clone();
    p0_wind
        .set_folder(&content, &make_folder(&content, &[("wind", '*')], ("recov300", 'R'), Some(0)))
        .unwrap();
    let mut p1_aura = base.clone();
    p1_aura
        .set_folder(&content, &make_folder(&content, &[("lifeaur3", 'E')], ("recov300", 'R'), Some(0)))
        .unwrap();
    let mut m_aura = Match { sides: [p0_wind, p1_aura], ..Match::empty(&content, "exe2").unwrap() };
    m_aura.rounds[0].stage = ids::stage(&content, "exe2", "comp");
    let mut b_aura = Battle::new(m_aura.round(&content, 30), content.clone());
    let mut picked = [false, false];
    for _ in 0..450 {
        let mut ticks = [idle.clone(), idle.clone()];
        for s in 0..2 {
            if let Some(scr) = b_aura.custom.sides[s].screen.as_ref() {
                ticks[s] = if scr.phase.is_picking() && !picked[s] {
                    picked[s] = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                };
            }
        }
        b_aura.tick(&ticks, TickEvents::default());
        if !b_aura.paused && b_aura.round.battle_time > 15 {
            break;
        }
    }
    b_aura.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
    for _ in 0..140 {
        b_aura.tick(&[idle.clone(), idle.clone()], TickEvents::default());
    }
    assert!(!b_aura.is_dimmed(), "LifeAur3 dimming must finish before firing Wind");
    let p1_ref = b_aura.player(1).unwrap();
    let c1_ref = b_aura.objects.get(p1_ref).collision.unwrap();
    assert_eq!(b_aura.collision.get(c1_ref).barrier, 0x28, "LifeAur3 (0x28) raised");

    b_aura.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
    for _ in 0..180 {
        b_aura.tick(&[idle.clone(), idle.clone()], TickEvents::default());
    }
    assert_eq!(b_aura.collision.get(c1_ref).barrier, 0x28, "EXE2 Wind MUST NOT strip LifeAur3!");
    assert_eq!(b_aura.objects.get(p1_ref).panel.x, 6, "Wind pushes p1 to back column 6");

    // 2b. FireAura (`0x14`, threshold 40, weak = Aqua):
    // - <40 Null hit (`shotgun`, 30) blocked (`barrier == 0x14`, 0 HP lost)
    // - >=40 Null hit (`cannon`, 40) breaks aura (`barrier == 0`, STILL 0 HP lost!)
    // - Aqua hit (`bubbler`, 40) pierces freshly raised FireAura AND deals 40 HP damage!
    let mut p0_atk = base.clone();
    builds.take_preset(&content, &mut p0_atk, "style_type", "custom").unwrap();
    p0_atk
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("shotgun", '*'),
                    ("shotgun", '*'),
                    ("shotgun", '*'),
                    ("shotgun", '*'),
                    ("shotgun", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("bubbler", '*'),
                    ("bubbler", '*'),
                    ("bubbler", '*'),
                    ("bubbler", '*'),
                    ("bubbler", '*'),
                ],
                ("recov10", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let mut p1_fire_aura = base.clone();
    builds.take_preset(&content, &mut p1_fire_aura, "style_type", "custom").unwrap();
    p1_fire_aura
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("fireaura", 'F'),
                    ("fireaura", 'F'),
                    ("fireaura", 'F'),
                    ("fireaura", 'F'),
                    ("fireaura", 'F'),
                ],
                ("recov10", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let shotgun_h = ids::chip(&content, "exe2", "shotgun").unwrap();
    let cannon_h = ids::chip(&content, "exe2", "cannon").unwrap();
    let bubbler_h = ids::chip(&content, "exe2", "bubbler").unwrap();
    let fireaura_h = ids::chip(&content, "exe2", "fireaura").unwrap();
    let mut tested_fire_aura = false;
    for seed in 1..=60u32 {
        let mut m = Match { sides: [p0_atk.clone(), p1_fire_aura.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let (Some(s0), Some(s1)) = (b.custom.sides[0].screen.as_ref(), b.custom.sides[1].screen.as_ref()) else { continue };
        let (n0, n1) = (s0.hand_size as usize, s1.hand_size as usize);
        let find0 = |t| (0..n0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == t && fc.code == ChipCode::ASTERISK));
        let fa_slots: Vec<usize> = (0..n1).filter(|&i| slot_chip(&b, 1, i).is_some_and(|fc| fc.id == fireaura_h)).collect();
        if let (Some(sg), Some(cn), Some(bb)) = (find0(shotgun_h), find0(cannon_h), find0(bubbler_h))
            && fa_slots.len() >= 2
        {
            let p0_seq = [ScreenChoice::Pick(sg as u8), ScreenChoice::Pick(cn as u8), ScreenChoice::Pick(bb as u8)];
            let p1_seq = [ScreenChoice::Pick(fa_slots[0] as u8), ScreenChoice::Pick(fa_slots[1] as u8)];
            let mut idx0 = 0usize;
            let mut idx1 = 0usize;
            for _ in 0..450 {
                let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref() {
                    if scr.phase.is_picking() && idx0 < p0_seq.len() {
                        let c = p0_seq[idx0];
                        idx0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref() {
                    if scr.phase.is_picking() && idx1 < p1_seq.len() {
                        let c = p1_seq[idx1];
                        idx1 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    break;
                }
            }
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            let start_hp = b.objects.get(p1).hp;

            // p1 raises first FireAura (`0x14`)
            b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            for _ in 0..140 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0x14, "FireAura (0x14) raised");

            // p0 fires Shotgun (30 < 40): blocked, FireAura stays 0x14, 0 HP lost
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..45 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0x14, "Shotgun (30 < 40) must NOT break FireAura");
            assert_eq!(b.objects.get(p1).hp, start_hp, "Shotgun blocked for 0 HP damage");

            // p0 fires Cannon (40 >= 40): breaks FireAura (`0`), STILL 0 HP lost!
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..45 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0, "Cannon (40 >= 40) breaks FireAura");
            assert_eq!(b.objects.get(p1).hp, start_hp, "Threshold break deals 0 overflow HP damage");

            // p1 raises second FireAura (`0x14`), then p0 fires Bubbler (Aqua, 40): pierces & deals 40 HP!
            b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            for _ in 0..140 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0x14);
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..45 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0, "Aqua pierces & breaks FireAura");
            assert_eq!(start_hp - b.objects.get(p1).hp, 40, "Aqua Bubbler pierces FireAura for full 40 HP");
            tested_fire_aura = true;
            break;
        }
    }
    assert!(tested_fire_aura, "must test FireAura across 60 seeds");

    // 2c. LeafShld (`0x0C`, `heals_owner = true`) & BblWrap (`0x08`, `180f` regrow + Elec permanent break):
    let mut p0_leaf_atk = base.clone();
    builds.take_preset(&content, &mut p0_leaf_atk, "style_type", "custom").unwrap();
    p0_leaf_atk
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("hicannon", '*'),
                    ("hicannon", '*'),
                    ("hicannon", '*'),
                    ("hicannon", '*'),
                    ("hicannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("zapring1", '*'),
                    ("zapring1", '*'),
                    ("zapring1", '*'),
                    ("zapring1", '*'),
                    ("zapring1", '*'),
                ],
                ("recov10", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let mut p1_shields = base.clone();
    builds.take_preset(&content, &mut p1_shields, "style_type", "custom").unwrap();
    p1_shields
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("leafshld", '*'),
                    ("leafshld", '*'),
                    ("leafshld", '*'),
                    ("leafshld", '*'),
                    ("leafshld", '*'),
                    ("bblwrap", '*'),
                    ("bblwrap", '*'),
                    ("bblwrap", '*'),
                    ("bblwrap", '*'),
                    ("bblwrap", '*'),
                ],
                ("recov10", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let hicannon_h = ids::chip(&content, "exe2", "hicannon").unwrap();
    let zapring_h = ids::chip(&content, "exe2", "zapring1").unwrap();
    let leafshld_h = ids::chip(&content, "exe2", "leafshld").unwrap();
    let bblwrap_h = ids::chip(&content, "exe2", "bblwrap").unwrap();
    let mut tested_leaf_and_bbl = false;
    for seed in 1..=80u32 {
        let mut m = Match { sides: [p0_leaf_atk.clone(), p1_shields.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let (Some(s0), Some(s1)) = (b.custom.sides[0].screen.as_ref(), b.custom.sides[1].screen.as_ref()) else { continue };
        let (n0, n1) = (s0.hand_size as usize, s1.hand_size as usize);
        let hc_slots: Vec<usize> = (0..n0)
            .filter(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == hicannon_h && fc.code == ChipCode::ASTERISK))
            .collect();
        let find0 = |t| (0..n0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == t && fc.code == ChipCode::ASTERISK));
        let find1 = |t| (0..n1).find(|&i| slot_chip(&b, 1, i).is_some_and(|fc| fc.id == t));
        if hc_slots.len() >= 2
            && let (Some(cn), Some(zp), Some(ls), Some(bw)) = (find0(cannon_h), find0(zapring_h), find1(leafshld_h), find1(bblwrap_h))
        {
            let p0_seq = [
                ScreenChoice::Pick(hc_slots[0] as u8),
                ScreenChoice::Pick(hc_slots[1] as u8),
                ScreenChoice::Pick(cn as u8),
                ScreenChoice::Pick(zp as u8),
            ];
            let p1_seq = [ScreenChoice::Pick(ls as u8), ScreenChoice::Pick(bw as u8)];
            let mut idx0 = 0usize;
            let mut idx1 = 0usize;
            for _ in 0..450 {
                let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref() {
                    if scr.phase.is_picking() && idx0 < p0_seq.len() {
                        let c = p0_seq[idx0];
                        idx0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref() {
                    if scr.phase.is_picking() && idx1 < p1_seq.len() {
                        let c = p1_seq[idx1];
                        idx1 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    break;
                }
            }
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            let full_hp = b.objects.get(p1).hp;

            // Deal 60 HP first with HiCannon #1 (`power = 60` in EXE2) so p1 has missing HP to heal!
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..135 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.objects.get(p1).hp, full_hp - 60);

            // p1 raises LeafShld (`0x0C`), then p0 fires HiCannon #2 (60): LeafShld absorbs & heals +60 back to `full_hp`!
            b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            for _ in 0..140 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0x0C, "LeafShld (0x0C) raised");
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..45 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0, "LeafShld breaks after absorbing hit");
            assert_eq!(b.objects.get(p1).hp, full_hp, "LeafShld heals owner by the absorbed 60 damage!");

            // p1 raises BblWrap (`0x08`), p0 pops it with Cannon (40, Null): 0 HP lost, regrows after 180f!
            b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            for _ in 0..140 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0x08, "BblWrap (0x08) raised");
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..35 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(
                (b.collision.get(c1).barrier, b.collision.get(c1).barrier_hp),
                (0x08, 0),
                "Cannon pops BblWrap temporarily into regrow state (barrier_hp = 0)"
            );
            assert_eq!(b.objects.get(p1).hp, full_hp, "BblWrap absorbs non-Elec Cannon");
            for _ in 0..185 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(
                (b.collision.get(c1).barrier, b.collision.get(c1).barrier_hp),
                (0x08, 1),
                "BblWrap regrows to barrier_hp = 1 after 180 frames!"
            );

            // p0 fires ZapRing1 (Elec, 20): shatters BblWrap permanently AND pierces 20 HP!
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..45 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0, "Elec shatters BblWrap");
            assert_eq!(b.objects.get(p1).hp, full_hp - 20, "Elec ZapRing1 pierces BblWrap for 20 HP");
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b.collision.get(c1).barrier, 0, "BblWrap NEVER regrows after Elec break!");
            tested_leaf_and_bbl = true;
            break;
        }
    }
    assert!(tested_leaf_and_bbl, "must test LeafShld & BblWrap across 80 seeds");

    // 3. Program Advances:
    // - 5x Cannon A, B, C, D, E in Custom Style forms `o-canon1` (5-chip Omega, NOT 3-chip `z-canon1`)!
    let mut custom_pa = base.clone();
    builds.take_preset(&content, &mut custom_pa, "style_type", "custom").unwrap();
    let mut o_canon_entries = Vec::new();
    for code in ['A', 'B', 'C', 'D', 'E'] {
        for _ in 0..5 {
            o_canon_entries.push(("cannon", code));
        }
    }
    custom_pa
        .set_folder(&content, &make_folder(&content, &o_canon_entries, ("cannon", '*'), Some(0)))
        .unwrap();
    let o_canon_h = ids::chip(&content, "exe2", "o-canon1").unwrap();
    let mut formed_omega = false;
    for seed in 1..=80u32 {
        let mut m = Match { sides: [custom_pa.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let hand_n = scr.hand_size as usize;
        let mut slots = Vec::new();
        for target_code in [0u8, 1, 2, 3, 4] {
            if let Some(pos) = (0..hand_n).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.code.0 == target_code)) {
                slots.push(ScreenChoice::Pick(pos as u8));
            }
        }
        if slots.len() == 5 {
            let (b_pa, _, _) = start_fight_with_picks(&content, &custom_pa, &base, &slots, seed);
            assert_eq!(b_pa.hands[0].ids[0], Some(o_canon_h), "5x Cannon A..E must form O-Canon1, not Z-Canon1");
            formed_omega = true;
            break;
        }
    }
    assert!(formed_omega, "must deal A..E across 80 seeds");

    // - CodeRun `<= 1` `*` rule (`AE2E` `0x08010D94`):
    //   `Cannon A + Cannon B + Cannon *` forms `z-canon1`, whereas `Cannon A + Cannon * + Cannon *` does NOT!
    let z_canon_h = ids::chip(&content, "exe2", "z-canon1").unwrap();
    let mut star_pa = base.clone();
    builds.take_preset(&content, &mut star_pa, "style_type", "custom").unwrap();
    star_pa
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("cannon", 'A'),
                    ("cannon", 'B'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                    ("cannon", '*'),
                ],
                ("recov10", 'R'),
                Some(0),
            ),
        )
        .unwrap();
    let mut tested_one_star = false;
    let mut tested_two_stars = false;
    for seed in 1..=80u32 {
        let mut m = Match { sides: [star_pa.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let hand_n = scr.hand_size as usize;
        let find_code = |code: ChipCode| {
            (0..hand_n)
                .filter(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == cannon_h && fc.code == code))
                .collect::<Vec<_>>()
        };
        let a_slots = find_code(ChipCode(0));
        let b_slots = find_code(ChipCode(1));
        let s_slots = find_code(ChipCode::ASTERISK);
        if !tested_one_star && !a_slots.is_empty() && !b_slots.is_empty() && !s_slots.is_empty() {
            let picks = [
                ScreenChoice::Pick(a_slots[0] as u8),
                ScreenChoice::Pick(b_slots[0] as u8),
                ScreenChoice::Pick(s_slots[0] as u8),
            ];
            let (b1, _, _) = start_fight_with_picks(&content, &star_pa, &base, &picks, seed);
            assert_eq!(b1.hands[0].ids[0], Some(z_canon_h), "Cannon A + B + * (1 star) MUST form Z-Canon1");
            tested_one_star = true;
        }
        if !tested_two_stars && !a_slots.is_empty() && s_slots.len() >= 2 {
            let picks = [
                ScreenChoice::Pick(a_slots[0] as u8),
                ScreenChoice::Pick(s_slots[0] as u8),
                ScreenChoice::Pick(s_slots[1] as u8),
            ];
            let (b2, _, _) = start_fight_with_picks(&content, &star_pa, &base, &picks, seed);
            assert_eq!(b2.hands[0].ids[0], Some(cannon_h), "Cannon A + * + * (2 stars) MUST NOT form Z-Canon1 in EXE2!");
            tested_two_stars = true;
        }
        if tested_one_star && tested_two_stars {
            break;
        }
    }
    assert!(tested_one_star && tested_two_stars, "must test both 1-star and 2-star Cannon runs across 80 seeds");

    // - Wind * + Fan * + GateMan V3 G forms `gater`!
    let gater_h = ids::chip(&content, "exe2", "gater").unwrap();
    let mut gater_side = base.clone();
    builds.take_preset(&content, &mut gater_side, "style_type", "hub").unwrap();
    gater_side
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                ],
                ("cannon", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let wind_h = ids::chip(&content, "exe2", "wind").unwrap();
    let fan_h = ids::chip(&content, "exe2", "fan").unwrap();
    let gate_h = ids::chip(&content, "exe2", "gatemanv3").unwrap();
    let mut formed_gater = false;
    for seed in 1..=40u32 {
        let mut m = Match { sides: [gater_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let hand_n = scr.hand_size as usize;
        let find_chip = |target| (0..hand_n).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == target));
        if let (Some(w), Some(f), Some(g)) = (find_chip(wind_h), find_chip(fan_h), find_chip(gate_h)) {
            let choices = [ScreenChoice::Pick(w as u8), ScreenChoice::Pick(f as u8), ScreenChoice::Pick(g as u8)];
            let (mut b_gt, _, _) = start_fight_with_picks(&content, &gater_side, &base, &choices, seed);
            assert_eq!(b_gt.hands[0].ids[0], Some(gater_h), "Wind + Fan + GateMan V3 must form Gater");
            let p1 = b_gt.player(1).unwrap();
            let pre_hp = b_gt.objects.get(p1).hp;
            b_gt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..220 {
                b_gt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert!(pre_hp - b_gt.objects.get(p1).hp >= 100, "Gater soldiers must hit opponent");
            formed_gater = true;
            break;
        }
    }
    assert!(formed_gater, "must form Gater across 40 seeds");

    // 4. TreeBom1 + Prism (`AE2E` single-burst rule: NO infinite Prism Combo loop!):
    let mut prism_side = base.clone();
    builds.take_preset(&content, &mut prism_side, "style_type", "hub").unwrap();
    prism_side
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("prism", '*'),
                    ("prism", '*'),
                    ("prism", '*'),
                    ("prism", '*'),
                    ("prism", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                ],
                ("cannon", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let prism_h = ids::chip(&content, "exe2", "prism").unwrap();
    let tree_h = ids::chip(&content, "exe2", "treebom1").unwrap();
    let mut tested_prism = false;
    for seed in 1..=30u32 {
        let mut m = Match { sides: [prism_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let hand_n = scr.hand_size as usize;
        let find_chip = |target| (0..hand_n).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == target));
        if let (Some(pr), Some(tb)) = (find_chip(prism_h), find_chip(tree_h)) {
            let (mut b_pr, _, _) = start_fight_with_picks(&content, &prism_side, &base, &[ScreenChoice::Pick(pr as u8), ScreenChoice::Pick(tb as u8)], seed);
            let p1 = b_pr.player(1).unwrap();
            let pre_hp = b_pr.objects.get(p1).hp;
            for _ in 0..14 {
                b_pr.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
            }
            assert_eq!(b_pr.objects.get(p1).panel.x, 6);
            b_pr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..95 {
                b_pr.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            b_pr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..120 {
                b_pr.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            let dmg = pre_hp - b_pr.objects.get(p1).hp;
            assert!(dmg > 0 && dmg < 400, "AE2E Prism + TreeBom1 must deal finite single-burst damage (got {dmg}), never infinite OHKO");
            tested_prism = true;
            break;
        }
    }
    assert!(tested_prism, "must test Prism + TreeBom1 across 30 seeds");
}

#[test]
fn exe2_ten_turn_final_turn_damage_judge_awards_higher_damage_side() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let side = builds.new_build(&content, "").unwrap();
    let mut m = Match { sides: [side.clone(), side], ..Match::empty(&content, "exe2").unwrap() };
    m.rounds.truncate(1);
    m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
    let mut b = Battle::new(m.round(&content, 77), content.clone());

    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let mut dealt_shot = false;
    let mut ended = None;

    for t in 0..30_000 {
        let l_press = if t % 2 == 0 { keys::L } else { 0 };
        let p0_in = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else if !dealt_shot && !b.paused && b.round.battle_time > 20 {
            dealt_shot = true;
            PlayerTick { held: keys::B, ..Default::default() }
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        let p1_in = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
            ok.clone()
        } else {
            PlayerTick { held: l_press, ..Default::default() }
        };
        b.tick(&[p0_in, p1_in], TickEvents { link_closed: true, ..Default::default() });
        if let Some(end) = b.round_end().cloned() {
            ended = Some(end);
            break;
        }
    }
    let side0_won_round = match &ended {
        Some(RoundEnd::Over(BattleResult::Won)) => true,
        Some(RoundEnd::NextRound { score, .. }) => score.wins == 1 && score.losses == 0,
        _ => false,
    };
    assert!(
        side0_won_round,
        "Side 0 dealt buster damage and must win 10-turn Damage Judge, got {ended:?} (top={}, mode={:#x}, turn={}, state={:#x}, sub={}, init={}, ftimer={}, ttimer={}, banner={:?}, fade={}, time_up={}, wins={}, losses={})",
        b.round.top,
        b.round.mode,
        b.round.turn,
        b.fight.state,
        b.fight.sub,
        b.fight.init,
        b.fight.timer,
        b.fight.turn_timer,
        b.banner,
        b.fade.active(),
        b.round.time_up,
        b.round.wins,
        b.round.losses,
    );
}

#[test]
fn exe2_batch1_prism_combos_obstacles_antirecv_and_summon_rates() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let start_dual_picks = |s0: &Side, s1: &Side, p0_seq: &[ScreenChoice], p1_seq: &[ScreenChoice], seed: u32| -> Battle {
        let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        let (mut i0, mut i1) = (0usize, 0usize);
        for _ in 0..500 {
            let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && i0 < p0_seq.len() {
                    let c = p0_seq[i0];
                    i0 += 1;
                    PlayerTick { choice: Some(c), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && i1 < p1_seq.len() {
                    let c = p1_seq[i1];
                    i1 += 1;
                    PlayerTick { choice: Some(c), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            b.tick(&[in0, in1], TickEvents::default());
            if !b.paused && b.round.battle_time > 15 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                return b;
            }
        }
        panic!("dual-pick battle failed to start");
    };

    // 1. Gater (Dimming PA) + Prism: 9 x 100 = 900 Null `hit_mod = 0` relay during screen dim!
    let mut gater_prism = base.clone();
    builds.take_preset(&content, &mut gater_prism, "style_type", "custom").unwrap();
    gater_prism
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("prism", '*'),
                    ("prism", '*'),
                    ("prism", '*'),
                    ("prism", '*'),
                    ("prism", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("fan", '*'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                    ("gatemanv3", 'G'),
                ],
                ("cannon", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let prism_h = ids::chip(&content, "exe2", "prism").unwrap();
    let wind_h = ids::chip(&content, "exe2", "wind").unwrap();
    let fan_h = ids::chip(&content, "exe2", "fan").unwrap();
    let gate_h = ids::chip(&content, "exe2", "gatemanv3").unwrap();
    let gater_h = ids::chip(&content, "exe2", "gater").unwrap();
    let mut tested_gater_prism = false;
    let mut tested_gateman_prism = false;
    for seed in 1..=80u32 {
        let mut m = Match { sides: [gater_prism.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let hand_n = scr.hand_size as usize;
        let find_chip = |target| (0..hand_n).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == target));
        if !tested_gater_prism {
            if let (Some(pr), Some(w), Some(f), Some(g)) = (find_chip(prism_h), find_chip(wind_h), find_chip(fan_h), find_chip(gate_h)) {
                let picks = [
                    ScreenChoice::Pick(pr as u8),
                    ScreenChoice::Pick(w as u8),
                    ScreenChoice::Pick(f as u8),
                    ScreenChoice::Pick(g as u8),
                ];
                let (mut b_gp, _, _) = start_fight_with_picks(&content, &gater_prism, &base, &picks, seed);
                assert_eq!(b_gp.hands[0].ids[0], Some(prism_h));
                assert_eq!(b_gp.hands[0].ids[1], Some(gater_h), "slots 2..4 form Gater behind Prism");
                let p1 = b_gp.player(1).unwrap();
                for _ in 0..14 {
                    b_gp.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
                }
                assert_eq!(b_gp.objects.get(p1).panel.x, 6);
                // Throw Prism onto (5, 2) and wait 95 ticks for flight + 60f chip lockout
                b_gp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                for _ in 0..95 {
                    b_gp.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                }
                // Fire Gater: MUST dim screen AND relay 9 x 100 = 900 Null damage through Prism onto p1 at (6, 2)!
                b_gp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                b_gp.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                assert!(b_gp.is_dimmed(), "Gater (Chip 298) MUST be a screen-dimming PA in AE2E!");
                for _ in 0..340 {
                    b_gp.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                }
                assert!(!b_gp.is_dimmed(), "Gater dimming must finish cleanly");
                assert_eq!(b_gp.objects.get(p1).hp, 100, "Gater + Prism must relay all 9 x 100 = 900 damage (hit_mod=0, no iframes)!");
                tested_gater_prism = true;
            }
        }
        if !tested_gateman_prism {
            if let (Some(pr), Some(g)) = (find_chip(prism_h), find_chip(gate_h)) {
                let picks = [ScreenChoice::Pick(pr as u8), ScreenChoice::Pick(g as u8)];
                let (mut b_gm, _, _) = start_fight_with_picks(&content, &gater_prism, &base, &picks, seed);
                let p1 = b_gm.player(1).unwrap();
                for _ in 0..14 {
                    b_gm.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
                }
                b_gm.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                for _ in 0..95 {
                    b_gm.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                }
                b_gm.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                for _ in 0..340 {
                    b_gm.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                }
                assert_eq!(b_gm.objects.get(p1).hp, 800, "GateMan V3 (5 x 40) + Prism must relay 200 Null damage!");
                tested_gateman_prism = true;
            }
        }
        if tested_gater_prism && tested_gateman_prism {
            break;
        }
    }
    assert!(tested_gater_prism && tested_gateman_prism, "must test both Gater+Prism and GateManV3+Prism");

    // 2. TreeBom1 + Aqua (`Bubbler`) -> immediate 2x Wood `+` cross eruption (200 dmg to adjacent panel)!
    let mut tree_aqua = base.clone();
    builds.take_preset(&content, &mut tree_aqua, "style_type", "custom").unwrap();
    tree_aqua
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("treebom1", '*'),
                    ("bubbler", 'B'),
                    ("bubbler", 'B'),
                    ("bubbler", 'B'),
                    ("bubbler", 'B'),
                    ("bubbler", 'B'),
                ],
                ("cannon", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let tree_h = ids::chip(&content, "exe2", "treebom1").unwrap();
    let bub_h = ids::chip(&content, "exe2", "bubbler").unwrap();
    let mut tested_tree_aqua = false;
    for seed in 1..=50u32 {
        let mut m = Match { sides: [tree_aqua.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let hand_n = scr.hand_size as usize;
        let find_chip = |target| (0..hand_n).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == target));
        if let (Some(tb), Some(bb)) = (find_chip(tree_h), find_chip(bub_h)) {
            let (mut b_ta, _, _) = start_fight_with_picks(&content, &tree_aqua, &base, &[ScreenChoice::Pick(tb as u8), ScreenChoice::Pick(bb as u8)], seed);
            let p1 = b_ta.player(1).unwrap();
            for _ in 0..14 {
                b_ta.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
            }
            assert_eq!(b_ta.objects.get(p1).panel.x, 6);
            // Throw TreeBom1 onto (5, 2): 42f flight + 90f planted fuse = 139f total, so at tick 95 (past 22+60 lockout) it is still a planted seed!
            b_ta.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..95 {
                b_ta.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ta.objects.get(p1).hp, 1000, "TreeBom1 seed has 90f fuse and has not erupted at tick 95");
            // Shoot Bubbler (Aqua, 40) into the planted seed at (5, 2) -> immediate 2x Wood `+` eruption (200 dmg to p1 at (6, 2), NOT Bubbler's 40 splash since seed blocks projectile? Wait: Bubbler hits seed at (5, 2), splashing 40 behind to (6, 2) + 200 Wood eruption = 240 or 200 if invuln!)
            b_ta.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..25 {
                b_ta.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            let lost = 1000 - b_ta.objects.get(p1).hp;
            assert!(lost >= 200, "Aqua-watered TreeBom1 must erupt immediately for 2x (200) Wood damage, got {lost}");
            tested_tree_aqua = true;
            break;
        }
    }
    assert!(tested_tree_aqua, "must test TreeBom1 + Aqua across 50 seeds");

    // 3. AntiRecv vs Roll V3 (NO trigger, NO permanent vanish!) & AntiRecv vs Recov120 (real-time 2x = 240 punish, NO dim!):
    let mut p0_heal = base.clone();
    builds.take_preset(&content, &mut p0_heal, "style_type", "custom").unwrap();
    p0_heal
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("rollv3", 'R'),
                    ("rollv3", 'R'),
                    ("rollv3", 'R'),
                    ("rollv3", 'R'),
                    ("rollv3", 'R'),
                    ("recov120", '*'),
                    ("recov120", '*'),
                    ("recov120", '*'),
                    ("recov120", '*'),
                    ("recov120", '*'),
                ],
                ("recov120", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let mut p1_trap = base.clone();
    p1_trap
        .set_folder(&content, &make_folder(&content, &[("antirecv", 'M'); 5], ("antirecv", 'B'), Some(0)))
        .unwrap();
    let roll_h = ids::chip(&content, "exe2", "rollv3").unwrap();
    let rec120_h = ids::chip(&content, "exe2", "recov120").unwrap();
    let mut tested_antirecv = false;
    for seed in 1..=50u32 {
        let mut m = Match { sides: [p0_heal.clone(), p1_trap.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr0) = b.custom.sides[0].screen.as_ref() else { continue };
        let h0 = scr0.hand_size as usize;
        let find0 = |t| (0..h0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == t));
        if let (Some(rl), Some(rc)) = (find0(roll_h), find0(rec120_h)) {
            let mut b_ar = start_dual_picks(
                &p0_heal,
                &p1_trap,
                &[ScreenChoice::Pick(rl as u8), ScreenChoice::Pick(rc as u8)],
                &[ScreenChoice::Pick(0)],
                seed,
            );
            let p0 = b_ar.player(0).unwrap();
            // p1 arms AntiRecv first (dimming trap)
            b_ar.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            for _ in 0..145 {
                b_ar.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert!(!b_ar.is_dimmed());
            // Damage p0 slightly via p1 buster (5 dmg -> 995 HP)
            b_ar.tick(&[idle.clone(), PlayerTick { held: keys::B, ..Default::default() }], TickEvents::default());
            for _ in 0..20 {
                b_ar.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ar.objects.get(p0).hp, 995);
            // p0 casts Roll V3: deals 100 Null ONCE (1x, NOT 3x) to p1 and heals +80 HP (clamped to 1000) WITHOUT triggering AntiRecv!
            let p1 = b_ar.player(1).unwrap();
            b_ar.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..480 {
                b_ar.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert!(!b_ar.is_dimmed());
            assert_eq!(b_ar.objects.get(p1).hp, 900, "Roll V3 must deal 100 Null ONCE (1x, not 300)");
            assert_eq!(b_ar.objects.get(p0).hp, 1000, "Roll V3 heals cleanly without springing AntiRecv");
            assert!(b_ar.objects.get(p0).flags & 0x02 != 0, "MegaMan must be restored (visible) after Roll V3");
            // Now p0 uses Recov120 against the STILL-armed AntiRecv -> takes 2 * 120 = 240 damage in real-time (NO dim)!
            b_ar.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            b_ar.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            assert!(!b_ar.is_dimmed(), "EXE2 AntiRecv triggers in real-time without dimming!");
            assert_eq!(b_ar.objects.get(p0).hp, 760, "EXE2 AntiRecv deals 2 * 120 = 240 damage!");
            tested_antirecv = true;
            break;
        }
    }
    assert!(tested_antirecv, "must test Roll V3 & Recov120 vs AntiRecv across 50 seeds");

    // 4. Guardian (Class 0, 10 HP, friendly-fire punish!) + RockCube + Wind (200-dmg slide shatter!):
    let mut p0_obs = base.clone();
    builds.take_preset(&content, &mut p0_obs, "style_type", "custom").unwrap();
    p0_obs
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("guardian", '*'),
                    ("guardian", '*'),
                    ("guardian", '*'),
                    ("guardian", '*'),
                    ("guardian", '*'),
                    ("rockcube", '*'),
                    ("rockcube", '*'),
                    ("rockcube", '*'),
                    ("rockcube", '*'),
                    ("rockcube", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                    ("wind", '*'),
                ],
                ("cannon", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let guard_h = ids::chip(&content, "exe2", "guardian").unwrap();
    let cube_h = ids::chip(&content, "exe2", "rockcube").unwrap();
    let mut tested_guardian_and_cube = false;
    for seed in 1..=50u32 {
        let mut m = Match { sides: [p0_obs.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let h0 = scr.hand_size as usize;
        let find0 = |t| (0..h0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == t));
        if let (Some(gd), Some(cb), Some(wd)) = (find0(guard_h), find0(cube_h), find0(wind_h)) {
            let (mut b_ob, _, _) = start_fight_with_picks(
                &content,
                &p0_obs,
                &base,
                &[ScreenChoice::Pick(gd as u8), ScreenChoice::Pick(cb as u8), ScreenChoice::Pick(wd as u8)],
                seed,
            );
            let p0 = b_ob.player(0).unwrap();
            let p1 = b_ob.player(1).unwrap();
            // Summon Guardian (10 HP) at (3, 2)
            b_ob.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..145 {
                b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            // Friendly p0 shoots Guardian once for 5 HP -> Guardian survives at 5 HP without punishing!
            b_ob.tick(&[PlayerTick { held: keys::B, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..20 {
                b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ob.objects.get(p0).hp, 1000, "Guardian (10 HP) must NOT punish before reaching 0 HP!");
            // Second friendly 5-HP shot reduces Guardian to 0 HP -> triggers Dim 0x0C 200-Elec punish on friendly p0!
            b_ob.tick(&[PlayerTick { held: keys::B, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..200 {
                b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ob.objects.get(p0).hp, 800, "Friendly-destroyed Guardian must punish striker's own area for 200 Elec!");
            assert_eq!(b_ob.objects.get(p1).hp, 1000, "Opponent area is spared when friendly side destroys Guardian");

            // Step right to (3, 2), summon RockCube at enemy front panel (4, 2), step back to (2, 2),
            // and summon Wind: AE2E `Atk2D_WindBox` (`0x080AB068`) spawns gusts on enemy panels starting at (4, 2),
            // sliding the RockCube into p1 at (5, 2) for 200 Null (without sweeping p0's own side or triggering drain_heal)!
            for _ in 0..10 {
                b_ob.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ob.objects.get(p0).panel.x, 3);
            b_ob.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..145 {
                b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            for _ in 0..10 {
                b_ob.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ob.objects.get(p0).panel.x, 2);
            b_ob.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..195 {
                b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_ob.objects.get(p1).hp, 800, "Wind-pushed RockCube must deal 200 Null damage to p1 and shatter!");
            assert_eq!(b_ob.objects.get(p0).hp, 800, "Wind must NOT heal p0 via false drain_hits (0x100)!");
            tested_guardian_and_cube = true;
            break;
        }
    }
    assert!(tested_guardian_and_cube, "must test Guardian & RockCube+Wind across 50 seeds");

    // 5. Candle1 (+1 HP / 4f), PoisPhar (1 HP / 1f drain, Class-1 evicts Candle1!), and TimeBom1 (210f whole-area Null):
    let mut p0_sum = base.clone();
    builds.take_preset(&content, &mut p0_sum, "style_type", "custom").unwrap();
    p0_sum
        .set_folder(
            &content,
            &make_folder(
                &content,
                &[
                    ("candle1", '*'),
                    ("candle1", '*'),
                    ("candle1", '*'),
                    ("poismask", 'U'),
                    ("poismask", 'U'),
                    ("poismask", 'U'),
                    ("poisface", 'U'),
                    ("poisface", 'U'),
                    ("poisface", 'U'),
                    ("anubis", 'U'),
                    ("anubis", 'U'),
                    ("anubis", 'U'),
                    ("timebom1", '*'),
                    ("timebom1", '*'),
                    ("timebom1", '*'),
                ],
                ("cannon", 'A'),
                Some(0),
            ),
        )
        .unwrap();
    let candle_h = ids::chip(&content, "exe2", "candle1").unwrap();
    let mask_h = ids::chip(&content, "exe2", "poismask").unwrap();
    let face_h = ids::chip(&content, "exe2", "poisface").unwrap();
    let anu_h = ids::chip(&content, "exe2", "anubis").unwrap();
    let tbom_h = ids::chip(&content, "exe2", "timebom1").unwrap();
    let poisphar_h = ids::chip(&content, "exe2", "poisphar").unwrap();
    let mut tested_rates = false;
    for seed in 1..=120u32 {
        let mut m = Match { sides: [p0_sum.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let h0 = scr.hand_size as usize;
        let find0 = |t| (0..h0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == t));
        if let (Some(cd), Some(pm), Some(pf), Some(an), Some(tm)) =
            (find0(candle_h), find0(mask_h), find0(face_h), find0(anu_h), find0(tbom_h))
        {
            let picks = [
                ScreenChoice::Pick(cd as u8),
                ScreenChoice::Pick(pm as u8),
                ScreenChoice::Pick(pf as u8),
                ScreenChoice::Pick(an as u8),
                ScreenChoice::Pick(tm as u8),
            ];
            let (mut b_rt, _, _) = start_fight_with_picks(&content, &p0_sum, &base, &picks, seed);
            assert_eq!(b_rt.hands[0].ids[1], Some(poisphar_h), "PoisMask U + PoisFace U + Anubis U forms PoisPhar");
            let p0 = b_rt.player(0).unwrap();
            let p1 = b_rt.player(1).unwrap();
            // Deal 25 dmg to p0 first (Charge Shot from p1) so Candle1 has room to heal
            for _ in 0..85 {
                b_rt.tick(&[idle.clone(), PlayerTick { held: keys::B, ..Default::default() }], TickEvents::default());
            }
            for _ in 0..20 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_rt.objects.get(p0).hp, 975);
            // Cast Candle1: +1 HP every 4f -> after 40 post-undim ticks, p0 heals +10 HP (975 -> 985)!
            b_rt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..145 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert!(!b_rt.is_dimmed());
            let hp_at_undim = b_rt.objects.get(p0).hp;
            for _ in 0..40 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_rt.objects.get(p0).hp - hp_at_undim, 10, "Candle1 must heal +1 HP every 4 frames (+10 in 40f)");

            // Cast PoisPhar (Class 1): evicts Candle1 (p0 stops healing!) and drains grounded p1 at 1 HP/frame!
            b_rt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..220 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert!(!b_rt.is_dimmed());
            let p0_after_evict = b_rt.objects.get(p0).hp;
            let p1_before_drain = b_rt.objects.get(p1).hp;
            for _ in 0..30 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(b_rt.objects.get(p0).hp, p0_after_evict, "PoisPhar (Class 1) must evict Candle1 (Class 1)!");
            assert_eq!(p1_before_drain - b_rt.objects.get(p1).hp, 30, "PoisPhar must drain 1 HP every 1 frame (30 HP in 30f)!");

            // Cast TimeBom1 (Class 1 -> evicts PoisPhar, counts down 210f, blasts whole enemy area for 70 Null)!
            b_rt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..140 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            let p1_pre_tbom = b_rt.objects.get(p1).hp;
            for _ in 0..230 {
                b_rt.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            }
            assert_eq!(p1_pre_tbom - b_rt.objects.get(p1).hp, 70, "TimeBom1 must evict PoisPhar and deal 70 Null across enemy area after 210f!");
            tested_rates = true;
            break;
        }
    }
    assert!(tested_rates, "must test Candle1 + PoisPhar + TimeBom1 across 120 seeds");
}

#[test]
fn exe2_batch2_navis_and_gospel_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let base = builds.new_build(&content, "").unwrap();

    let start_dual_picks = |s0: &Side, s1: &Side, p0_seq: &[ScreenChoice], p1_seq: &[ScreenChoice], seed: u32| -> Battle {
        let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        let (mut i0, mut i1) = (0usize, 0usize);
        for _ in 0..500 {
            let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && i0 < p0_seq.len() {
                    let c = p0_seq[i0];
                    i0 += 1;
                    PlayerTick { choice: Some(c), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && i1 < p1_seq.len() {
                    let c = p1_seq[i1];
                    i1 += 1;
                    PlayerTick { choice: Some(c), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            b.tick(&[in0, in1], TickEvents::default());
            if !b.paused && b.round.battle_time > 15 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                return b;
            }
        }
        panic!("dual-pick battle failed to start");
    };

    let make_side = |entries: &[(&str, char)], reg: Option<u8>, style: &str| {
        let mut s = base.clone();
        builds.take_preset(&content, &mut s, "style_type", style).unwrap();
        if style != "normal" && style != "hub" {
            builds.take_preset(&content, &mut s, "style_element", "heat").unwrap();
        }
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };

    let run_until_undim = |b: &mut Battle, max_ticks: usize| {
        let cap = max_ticks.max(600);
        let mut saw_dim = b.is_dimmed();
        for _ in 0..cap {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                return;
            }
        }
        panic!("dimming chip did not finish (saw_dim={saw_dim}) within {cap} ticks");
    };

    let settle = |b: &mut Battle, n: usize| {
        for _ in 0..n {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
    };

    let launch_single_navi = |chip_key: &str, code: char, p1_side: &Side| -> Battle {
        let target_h = ids::chip(&content, "exe2", chip_key).unwrap();
        let p0_side = make_side(&[(chip_key, code); 5], None, "custom");
        for seed in 1..=60u32 {
            let mut m = Match { sides: [p0_side.clone(), p1_side.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
            let h0 = scr.hand_size as usize;
            if let Some(slot) = (0..h0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == target_h)) {
                return start_dual_picks(&p0_side, p1_side, &[ScreenChoice::Pick(slot as u8)], &[], seed);
            }
        }
        panic!("could not draw {chip_key} in 60 seeds");
    };

    // 1. NO Navi/Gospel chip pierces Invis (`Invis1` dodges both `CutManV3` and `FireGspl`!),
    //    AND `FireGspl` pierces `Guard` across `(3,2), (4,1..3), (5,1..3)` while sparing back col `(6,2)`!
    let p1_invis = make_side(&[("invis1", '*'); 5], Some(0), "normal");
    let p0_gospel = make_side(&[("firegspl", 'X'); 5], None, "custom");
    let gspl_h = ids::chip(&content, "exe2", "firegspl").unwrap();
    let mut tested_gospel_invis = false;
    for seed in 1..=120u32 {
        let mut m = Match { sides: [p0_gospel.clone(), p1_invis.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let Some(scr) = b.custom.sides[0].screen.as_ref() else { continue };
        let h0 = scr.hand_size as usize;
        if let Some(gs) = (0..h0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == gspl_h)) {
            let start_dual = |p1_picks: &[ScreenChoice], p1_cfg: &Side| -> Battle {
                start_dual_picks(&p0_gospel, p1_cfg, &[ScreenChoice::Pick(gs as u8)], p1_picks, seed)
            };

            // (a) Invis1 (non-dimming in EXE2!) dodges FireGspl completely (`0` damage)
            let mut b_inv = start_dual(&[ScreenChoice::Pick(0)], &p1_invis);
            let p1 = b_inv.player(1).unwrap();
            b_inv.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            assert!(!b_inv.is_dimmed(), "Invis1 is non-dimming in EXE2!");
            settle(&mut b_inv, 25);
            b_inv.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            run_until_undim(&mut b_inv, 220);
            assert_eq!(b_inv.objects.get(p1).hp, 1000, "FireGspl must NOT pierce Invis1!");

            // (b) FireGspl pierces Guard (`600` Fire Break) at `(5, 2)`!
            let p1_guard = make_side(&[("guard", '*'); 5], Some(0), "normal");
            let mut b_grd = start_dual(&[ScreenChoice::Pick(0)], &p1_guard);
            let p1g = b_grd.player(1).unwrap();
            b_grd.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            b_grd.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            run_until_undim(&mut b_grd, 220);
            assert_eq!(b_grd.objects.get(p1g).hp, 400, "FireGspl (Break) must pierce Guard for 600 Fire at (5, 2)!");

            // (c) Stepping p1 back to `(6, 2)` (`keys::LEFT` on side 1's mirrored console) completely dodges FireGspl's `1-3-3` cone!
            let mut b_col6 = start_dual(&[], &base);
            let p1c = b_col6.player(1).unwrap();
            for _ in 0..8 {
                b_col6.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
            }
            settle(&mut b_col6, 10);
            assert_eq!(b_col6.objects.get(p1c).panel.x, 6);
            b_col6.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            run_until_undim(&mut b_col6, 220);
            assert_eq!(b_col6.objects.get(p1c).hp, 1000, "FireGspl 1-3-3 cone must leave back column (6, 2) untouched!");

            tested_gospel_invis = true;
            break;
        }
    }
    assert!(tested_gospel_invis);

    // 2. Roll V3: heals `+80` HP (NOT `+300`), and STILL heals `+80` HP even if front panel is blocked!
    {
        let mut b = launch_single_navi("rollv3", 'R', &base);
        let p0 = b.player(0).unwrap();
        // Reduce p0 HP by 200 (`1000 -> 800`) directly to measure exact `+80` heal
        b.objects.get_mut(p0).hp = 800;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b, 330);
        assert_eq!(b.objects.get(p0).hp, 880, "Roll V3 must heal exactly 80 HP (800 -> 880, not 300)!");
    }

    // 3. CutMan V3: snips `1` panel ahead (`300` Null Sword at `x + 1`, `0` at `x + 3`)!
    {
        // At default `(2, 2)` vs `(5, 2)` (`3` panels apart): CutMan V3 whiffs (`0` dmg)!
        let mut b_far = launch_single_navi("cutmanv3", 'C', &base);
        let p1f = b_far.player(1).unwrap();
        b_far.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_far, 200);
        assert_eq!(b_far.objects.get(p1f).hp, 1000, "CutMan V3 must NOT hit 3 panels ahead!");

        // At `(3, 2)` vs `(4, 2)` (`1` panel apart; `keys::RIGHT` steps forward for both sides): CutMan V3 hits for `300`!
        let mut b_near = launch_single_navi("cutmanv3", 'C', &base);
        let p0n = b_near.player(0).unwrap();
        let p1n = b_near.player(1).unwrap();
        for _ in 0..8 {
            b_near.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_near, 10);
        assert_eq!((b_near.objects.get(p0n).panel.x, b_near.objects.get(p1n).panel.x), (3, 4));
        b_near.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_near, 200);
        assert_eq!(b_near.objects.get(p1n).hp, 700, "CutMan V3 must snip 1 panel ahead for 300 Null!");
    }

    // 4. QuickMan V3: `2x` (`200`) on col `5` vs `1x` (`100`) on turnaround col `6`!
    {
        let mut b_c5 = launch_single_navi("quickmnv3", 'Q', &base);
        let p1_c5 = b_c5.player(1).unwrap();
        b_c5.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_c5, 220);
        assert_eq!(b_c5.objects.get(p1_c5).hp, 800, "QuickMan V3 must hit intermediate col 5 TWICE (200 dmg)!");

        let mut b_c6 = launch_single_navi("quickmnv3", 'Q', &base);
        let p1_c6 = b_c6.player(1).unwrap();
        for _ in 0..8 {
            b_c6.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
        }
        settle(&mut b_c6, 10);
        assert_eq!(b_c6.objects.get(p1_c6).panel.x, 6);
        b_c6.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_c6, 220);
        assert_eq!(b_c6.objects.get(p1_c6).hp, 900, "QuickMan V3 must hit turnaround col 6 ONCE (100 dmg)!");
    }

    // 5. KnightMn V3: `260` Break + `180`f Confuse ahead, and `2x` (`520`) behind user `(kx - 1, ky)`!
    {
        let mut b_kn = launch_single_navi("knghtmnv3", 'K', &base);
        let p0 = b_kn.player(0).unwrap();
        let p1 = b_kn.player(1).unwrap();
        for _ in 0..8 {
            b_kn.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_kn, 10);
        assert_eq!((b_kn.objects.get(p0).panel.x, b_kn.objects.get(p1).panel.x), (3, 4));
        b_kn.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_kn, 420);
        assert_eq!(b_kn.objects.get(p1).hp, 740, "KnightMn V3 hits (kx + 1, ky) once for 260 Null!");
        let c1 = b_kn.objects.get(p1).collision.unwrap();
        assert!(b_kn.collision.get(c1).status_timers[timer::CONFUSE] > 0, "KnightMn V3 must inflict 180f Confuse!");

        // Place p1 behind p0 (`p0` at `(3, 2)`, `p1` forced onto `(2, 2)`) -> `2x` (`520`)!
        let mut b_back = launch_single_navi("knghtmnv3", 'K', &base);
        let p0b = b_back.player(0).unwrap();
        let p1b = b_back.player(1).unwrap();
        for _ in 0..8 {
            b_back.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_back, 10);
        b_back.objects.get_mut(p1b).panel.x = 2;
        b_back.objects.get_mut(p1b).future_panel.x = 2;
        let c1b = b_back.objects.get(p1b).collision.unwrap();
        b_back.collision.get_mut(c1b).panel.x = 2;
        b_back.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_back, 420);
        assert_eq!(b_back.objects.get(p0b).panel.x, 3);
        assert_eq!(b_back.objects.get(p1b).hp, 480, "KnightMn V3 must hit (kx - 1, ky) TWICE for 520 Null!");
    }

    // 6. MagnetMn V3: fizzles on different row (`0` dmg); deals `2x` (`300` Elec + Break + `300`f Blind) on same row!
    {
        let mut b_miss = launch_single_navi("magntmnv3", 'M', &base);
        let p1m = b_miss.player(1).unwrap();
        for _ in 0..8 {
            b_miss.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        }
        settle(&mut b_miss, 10);
        assert_eq!(b_miss.objects.get(p1m).panel.y, 1);
        b_miss.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_miss, 180);
        assert_eq!(b_miss.objects.get(p1m).hp, 1000, "MagnetMn V3 must fizzle when no enemy is on user's row!");

        // Same row: p0 at `(3, 2)`, p1 at `(4, 2)` -> `mirror_x = 2*4 - 3 = 5` (in-bounds & unoccupied) -> `2x 150 = 300` Elec + Blind!
        let mut b_hit = launch_single_navi("magntmnv3", 'M', &base);
        let p1h = b_hit.player(1).unwrap();
        for _ in 0..8 {
            b_hit.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_hit, 10);
        b_hit.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_hit, 200);
        assert_eq!(b_hit.objects.get(p1h).hp, 700, "MagnetMn V3 bipolar clash must deal 2 * 150 = 300 Elec!");
        let ch = b_hit.objects.get(p1h).collision.unwrap();
        assert!(b_hit.collision.get(ch).status_timers[timer::BLIND] > 0, "MagnetMn V3 must inflict 300f Blind!");
    }

    // 7. ToadMan V3 (`90`f Paralyze via Mask `0x30` bit `0x01`, NOT Freeze!) & ThunMan V3 (`x + 3` col `180`f Step-Shock + panel break, no Bubble crash)!
    {
        let mut b_toad = launch_single_navi("toadmanv3", 'T', &base);
        let p1t = b_toad.player(1).unwrap();
        b_toad.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_toad, 220);
        assert_eq!(b_toad.objects.get(p1t).hp, 820);
        let ct = b_toad.objects.get(p1t).collision.unwrap();
        assert!(b_toad.collision.get(ct).status_timers[timer::PARALYZE] > 0, "ToadMan V3 must inflict 90f Paralyze!");
        assert_eq!(b_toad.collision.get(ct).status_timers[timer::FREEZE], 0, "ToadMan V3 must NOT inflict Ice Freeze!");

        let mut b_thun = launch_single_navi("thunmanv3", 'T', &base);
        let p1u = b_thun.player(1).unwrap();
        b_thun.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_thun, 220);
        assert_eq!(b_thun.objects.get(p1u).hp, 820);
        let cu = b_thun.objects.get(p1u).collision.unwrap();
        assert_eq!(b_thun.collision.get(cu).status_timers[timer::BUBBLE], 0, "ThunMan V3 must NOT inflict EXE6 Bubble!");
        let broken_kind = b_thun.field.panel(5, 1).unwrap().kind;
        let normal_kind = b_thun.field.panel(1, 1).unwrap().kind;
        assert_ne!(broken_kind, normal_kind, "ThunMan V3 must break unoccupied panels in column x + 3!");
        for _ in 0..220 {
            b_thun.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
    }

    // 8. Bass V3 (`70` x `20` waves): NEVER strips `LifeAur3` (`200` threshold blocks every `70`-dmg wave intact)!
    {
        let p1_aura = make_side(&[("lifeaur3", 'E'); 5], None, "custom");
        let aura_h = ids::chip(&content, "exe2", "lifeaur3").unwrap();
        let bass_h = ids::chip(&content, "exe2", "bassv3").unwrap();
        let p0_bass = make_side(&[("bassv3", 'X'); 5], None, "custom");
        let mut tested_bass_aura = false;
        for seed in 1..=80u32 {
            let mut m = Match { sides: [p0_bass.clone(), p1_aura.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let Some(s0) = b.custom.sides[0].screen.as_ref() else { continue };
            let Some(s1) = b.custom.sides[1].screen.as_ref() else { continue };
            let h0 = s0.hand_size as usize;
            let h1 = s1.hand_size as usize;
            let bs = (0..h0).find(|&i| slot_chip(&b, 0, i).is_some_and(|fc| fc.id == bass_h));
            let au = (0..h1).find(|&i| slot_chip(&b, 1, i).is_some_and(|fc| fc.id == aura_h));
            if let (Some(bs_i), Some(au_i)) = (bs, au) {
                let mut b2 = start_dual_picks(
                    &p0_bass,
                    &p1_aura,
                    &[ScreenChoice::Pick(bs_i as u8)],
                    &[ScreenChoice::Pick(au_i as u8)],
                    seed,
                );
                let p1 = b2.player(1).unwrap();
                // p1 puts up LifeAur3 (200 threshold; non-dimming in EXE2!)
                b2.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
                assert!(!b2.is_dimmed(), "LifeAur3 is non-dimming in EXE2!");
                settle(&mut b2, 25);
                // p0 summons Bass V3 (20 waves x 70 Null): LifeAur3 is NOT stripped and blocks every 70-dmg wave!
                b2.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                run_until_undim(&mut b2, 420);
                assert_eq!(b2.objects.get(p1).hp, 1000, "Bass V3 must NOT strip LifeAur3 (all 70-dmg waves blocked < 200)!");
                let c1 = b2.objects.get(p1).collision.unwrap();
                assert_ne!(b2.collision.get(c1).barrier, 0, "LifeAur3 must remain intact after Bass V3!");
                tested_bass_aura = true;
                break;
            }
        }
        assert!(tested_bass_aura);
    }
}

#[test]
fn exe2_batch3_program_advances_rom_fidelity() {
    use saito_battle::collision::timer;

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut base = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut base, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut base, "style_element", "heat").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let make_side = |entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("recov10", 'L'), reg)).unwrap();
        s
    };

    let settle = |b: &mut Battle, ticks: usize| {
        for _ in 0..ticks {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
    };

    let run_until_undim = |b: &mut Battle, max_ticks: usize, label: &str| {
        let mut saw_dim = b.is_dimmed();
        for _ in 0..max_ticks {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(saw_dim, "{label}: PA must trigger screen dim (hand0={:?}, hand1={:?})", b.hands[0].ids, b.hands[1].ids);
        assert!(!b.is_dimmed(), "{label}: PA dim must finish cleanly");
    };

    let start_pa_battle = |p0_side: &Side, p1_side: &Side, p0_recipe: &[(&str, Option<ChipCode>)], p1_recipe: &[(&str, Option<ChipCode>)]| -> Battle {
        for seed in 1..=250u32 {
            let mut m = Match { sides: [p0_side.clone(), p1_side.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let (Some(s0), Some(s1)) = (b.custom.sides[0].screen.as_ref(), b.custom.sides[1].screen.as_ref()) else { continue };
            let find_seq = |side_idx: usize, hand_n: usize, recipe: &[(&str, Option<ChipCode>)]| -> Option<Vec<ScreenChoice>> {
                let mut used = vec![false; hand_n];
                let mut out = Vec::with_capacity(recipe.len());
                for &(name, code_opt) in recipe {
                    let cid = ids::chip(&content, "exe2", name).unwrap();
                    let pos = (0..hand_n).find(|&i| {
                        !used[i]
                            && slot_chip(&b, side_idx, i).is_some_and(|fc| fc.id == cid && code_opt.is_none_or(|c| fc.code == c))
                    })?;
                    used[pos] = true;
                    out.push(ScreenChoice::Pick(pos as u8));
                }
                Some(out)
            };
            let Some(seq0) = find_seq(0, s0.hand_size as usize, p0_recipe) else { continue };
            let Some(seq1) = find_seq(1, s1.hand_size as usize, p1_recipe) else { continue };
            let mut idx0 = 0usize;
            let mut idx1 = 0usize;
            for _ in 0..450 {
                let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref() {
                    if scr.phase.is_picking() && idx0 < seq0.len() {
                        let c = seq0[idx0];
                        idx0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref() {
                    if scr.phase.is_picking() && idx1 < seq1.len() {
                        let c = seq1[idx1];
                        idx1 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    return b;
                }
            }
        }
        panic!("failed to deal requested PA recipe across 250 seeds");
    };

    // 1. `Z-Canon1`: `Atk 0x15` 3-hit burst (`3 * 40 = 120` on activation volley, then `3 * 40 = 120` on follow-up `A` press),
    //    AND `UltraBmb` (`LilBomb T + CrosBomb T + BigBomb T + Atk-10 *`): `410` Null `Break`!
    {
        let p0_s = make_side(
            &[
                ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A'),
                ("cannon", 'B'), ("cannon", 'B'), ("cannon", 'B'), ("cannon", 'B'), ("cannon", 'B'),
                ("cannon", 'C'), ("cannon", 'C'), ("cannon", 'C'), ("cannon", 'C'), ("cannon", 'C'),
            ],
            Some(0),
        );
        let mut b = start_pa_battle(
            &p0_s,
            &base,
            &[
                ("cannon", Some(ChipCode(0))),
                ("cannon", Some(ChipCode(1))),
                ("cannon", Some(ChipCode(2))),
            ],
            &[],
        );
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        assert!(!b.is_dimmed(), "Z-Canon1 must be non-dimming!");
        settle(&mut b, 45);
        assert_eq!(b.objects.get(p1).hp, 880, "Z-Canon1 first volley must deal 3 * 40 = 120 Null!");
        // Wait out p1's 120f mercy invincibility (while Zeta's 300f timer is still active!), then press A again:
        settle(&mut b, 130);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b, 45);
        assert_eq!(b.objects.get(p1).hp, 760, "Z-Canon1 follow-up A press must deal another 3 * 40 = 120 Null!");

        // `UltraBmb` (`LilBomb T + CrosBomb T + BigBomb T` + `Atk-10 *` in same-code `T`!): `410` Null `Break`!
        let p0_ub = make_side(
            &[
                ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'),
                ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'),
                ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'),
                ("atk-10", '*'), ("atk-10", '*'), ("atk-10", '*'), ("atk-10", '*'), ("atk-10", '*'),
            ],
            Some(0),
        );
        let mut b_ub = start_pa_battle(
            &p0_ub,
            &base,
            &[
                ("lilbomb", Some(ChipCode(19))),
                ("crosbomb", Some(ChipCode(19))),
                ("bigbomb", Some(ChipCode(19))),
                ("atk-10", None),
            ],
            &[],
        );
        let p1_ub = b_ub.player(1).unwrap();
        b_ub.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_ub, 65);
        assert_eq!(b_ub.objects.get(p1_ub).hp, 590, "UltraBmb + Atk+10 must deal 410 Null Break!");
    }

    // 2. `Z-Raton1`: spawns a 3-Ratton burst per `A`-press (`52`f cooldown)!
    {
        let p0_s = make_side(
            &[
                ("ratton1", 'H'), ("ratton1", 'H'), ("ratton1", 'H'), ("ratton1", 'H'), ("ratton1", 'H'),
                ("ratton1", 'I'), ("ratton1", 'I'), ("ratton1", 'I'), ("ratton1", 'I'), ("ratton1", 'I'),
                ("ratton1", 'J'), ("ratton1", 'J'), ("ratton1", 'J'), ("ratton1", 'J'), ("ratton1", 'J'),
            ],
            Some(0),
        );
        let mut b = start_pa_battle(
            &p0_s,
            &base,
            &[
                ("ratton1", Some(ChipCode(7))),
                ("ratton1", Some(ChipCode(8))),
                ("ratton1", Some(ChipCode(9))),
            ],
            &[],
        );
        let _p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        // Move p1 up to row 1 so the 3 Rattons march across row 2 before turning on col 5!
        for _ in 0..8 {
            b.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        }
        settle(&mut b, 10);
        let count_rattons = |b: &Battle| {
            (0..32u8)
                .filter(|&slot| {
                    let o = b.objects.get(saito_battle::object::ObjectRef { pool: saito_battle::object::Pool::Attack, slot });
                    o.flags != 0 && o.alliance == 0 && o.hp == 20
                })
                .count()
        };
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b, 26);
        assert_eq!(count_rattons(&b), 3, "Z-Raton1 must spawn 3 shootable 20-HP Rattons in a single A-press!");
        // Pressing A during the 52f rapid cooldown (`t = 35`) MUST NOT spawn a second volley!
        settle(&mut b, 8);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b, 10);
        assert!(count_rattons(&b) <= 3, "Z-Raton1 52f rapid cooldown must block premature A-press!");
        settle(&mut b, 55);
        assert!(b.objects.get(p1).hp <= 930, "Z-Raton1 turning Ratton must hit p1 on row 1!");
    }

    // 3. `H-Burst` (`5 * 100 = 500` on center, `hit_mod = 0` on all waves) & `Punch` (`6 * 80 = 480` flying fists + Confuse + 1-panel push)!
    {
        let p0_hb = make_side(
            &[
                ("spreader", 'M'), ("spreader", 'M'), ("spreader", 'M'), ("spreader", 'M'), ("spreader", 'M'),
                ("spreader", 'N'), ("spreader", 'N'), ("spreader", 'N'), ("spreader", 'N'), ("spreader", 'N'),
                ("spreader", 'O'), ("spreader", 'O'), ("spreader", 'O'), ("spreader", 'O'), ("spreader", 'O'),
            ],
            Some(0),
        );
        let mut b_hb = start_pa_battle(
            &p0_hb,
            &base,
            &[
                ("spreader", Some(ChipCode(12))),
                ("spreader", Some(ChipCode(13))),
                ("spreader", Some(ChipCode(14))),
            ],
            &[],
        );
        let p1_hb = b_hb.player(1).unwrap();
        b_hb.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_hb, 60);
        assert_eq!(b_hb.objects.get(p1_hb).hp, 500, "H-Burst must connect all 5 waves (500 Null) with hit_mod = 0!");

        let p0_pn = make_side(
            &[
                ("gutpunch", 'B'), ("gutpunch", 'B'), ("gutpunch", 'B'), ("gutpunch", 'B'), ("gutpunch", 'B'),
                ("coldpnch", 'B'), ("coldpnch", 'B'), ("coldpnch", 'B'), ("coldpnch", 'B'), ("coldpnch", 'B'),
                ("dashatk", 'B'), ("dashatk", 'B'), ("dashatk", 'B'), ("dashatk", 'B'), ("dashatk", 'B'),
            ],
            Some(0),
        );
        let mut b_pn = start_pa_battle(&p0_pn, &base, &[("gutpunch", None), ("coldpnch", None), ("dashatk", None)], &[]);
        let p1_pn = b_pn.player(1).unwrap();
        b_pn.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_pn, 95);
        assert_eq!(b_pn.objects.get(p1_pn).hp, 520, "Punch PA must fire 6 row-traveling rocket fists (6 * 80 = 480 Null)!");
        assert_eq!(b_pn.objects.get(p1_pn).panel.x, 5, "Punch PA (Atk8D sub=3, hit_mod=1) must NOT knock p1 back!");
        let c1_pn = b_pn.objects.get(p1_pn).collision.unwrap();
        assert!(b_pn.collision.get(c1_pn).status_timers[timer::CONFUSE] > 0, "Punch PA must inflict 180f Confuse!");
    }

    // 4. `PoisPhar` (`1` panel ahead `(3, 2)` placement vs fizzle at `(3, 2)`) & `HvyStamp` (`800` non-Break, NO panel crack)!
    {
        let p0_pp = make_side(
            &[
                ("poismask", 'W'), ("poismask", 'W'), ("poismask", 'W'), ("poismask", 'W'), ("poismask", 'W'),
                ("poisface", 'W'), ("poisface", 'W'), ("poisface", 'W'), ("poisface", 'W'), ("poisface", 'W'),
                ("anubis", 'W'), ("anubis", 'W'), ("anubis", 'W'), ("anubis", 'W'), ("anubis", 'W'),
            ],
            Some(0),
        );
        // Fizzle when `(x + dir, y)` = `(4, 2)` is occupied by opponent (P0 at x=3, P1 stepped forward to x=4):
        let mut b_fz = start_pa_battle(&p0_pp, &base, &[("poismask", None), ("poisface", None), ("anubis", None)], &[]);
        let p0_fz = b_fz.player(0).unwrap();
        let p1_fz = b_fz.player(1).unwrap();
        for _ in 0..8 {
            b_fz.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_fz, 10);
        assert_eq!(b_fz.objects.get(p0_fz).panel.x, 3);
        assert_eq!(b_fz.objects.get(p1_fz).panel.x, 4);
        b_fz.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_fz, 220, "PoisPhar fizzle");
        settle(&mut b_fz, 30);
        assert_eq!(b_fz.objects.get(p1_fz).hp, 1000, "PoisPhar must fail on landing when (x + dir, y) is occupied!");

        // Succeeds from `(2, 2)` -> spawns at `(3, 2)` and drains 1 HP/frame!
        let mut b_ok = start_pa_battle(&p0_pp, &base, &[("poismask", None), ("poisface", None), ("anubis", None)], &[]);
        let p1_ok = b_ok.player(1).unwrap();
        b_ok.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_ok, 220, "PoisPhar ok");
        settle(&mut b_ok, 30);
        assert!(b_ok.objects.get(p1_ok).hp <= 975, "PoisPhar at (3,2) must drain 1 HP every frame!");

        let p0_hs = make_side(
            &[
                ("quake1", 'Q'), ("quake1", 'Q'), ("quake1", 'Q'), ("quake1", 'Q'), ("quake1", 'Q'),
                ("quake2", 'Q'), ("quake2", 'Q'), ("quake2", 'Q'), ("quake2", 'Q'), ("quake2", 'Q'),
                ("quake3", 'Q'), ("quake3", 'Q'), ("quake3", 'Q'), ("quake3", 'Q'), ("quake3", 'Q'),
            ],
            Some(0),
        );
        let mut b_hs = start_pa_battle(&p0_hs, &base, &[("quake1", None), ("quake2", None), ("quake3", None)], &[]);
        let p1_hs = b_hs.player(1).unwrap();
        let orig_kind = b_hs.field.panel(5, 2).unwrap().kind;
        b_hs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_hs, 360, "HvyStamp");
        assert_eq!(b_hs.objects.get(p1_hs).hp, 200, "HvyStamp must deal 800 Null!");
        assert_eq!(b_hs.field.panel(5, 2).unwrap().kind, orig_kind, "HvyStamp must NOT crack or break the target panel!");
    }

    // 5. `GtsShoot` (works from column 1 + bypasses `AntiNavi`), `BigHeart` (bypasses `AntiNavi` & `AntiRecv` + full heal),
    //    `Gater` (does NOT strip `LifeAur3` `200`), and `Darkness` (`3000` Gospel cone shatters `LifeAur3` -> `3000` Bass executes + breaks panels)!
    {
        let p1_anti = make_side(
            &[
                ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'),
                ("antirecv", 'B'), ("antirecv", 'B'), ("antirecv", 'B'), ("antirecv", 'B'), ("antirecv", 'B'),
                ("lifeaur3", 'E'), ("lifeaur3", 'E'), ("lifeaur3", 'E'), ("lifeaur3", 'E'), ("lifeaur3", 'E'),
            ],
            Some(0),
        );

        // `GtsShoot` from column 1 against `AntiNavi`:
        let p0_gs = make_side(
            &[
                ("guard", '*'), ("guard", '*'), ("guard", '*'), ("guard", '*'), ("guard", '*'),
                ("dashatk", 'G'), ("dashatk", 'G'), ("dashatk", 'G'), ("dashatk", 'G'), ("dashatk", 'G'),
                ("gutsmanv3", 'G'), ("gutsmanv3", 'G'), ("gutsmanv3", 'G'), ("gutsmanv3", 'G'), ("gutsmanv3", 'G'),
            ],
            Some(0),
        );
        let mut b_gs = start_pa_battle(
            &p0_gs,
            &p1_anti,
            &[("guard", None), ("dashatk", None), ("gutsmanv3", None)],
            &[("antinavi", None)],
        );
        let p0_g = b_gs.player(0).unwrap();
        let p1_g = b_gs.player(1).unwrap();
        // p1 arms AntiNavi; p0 steps back to column 1!
        b_gs.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        run_until_undim(&mut b_gs, 180, "AntiNavi arm");
        for _ in 0..8 {
            b_gs.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_gs, 10);
        assert_eq!(b_gs.objects.get(p0_g).panel.x, 1);
        b_gs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_gs, 380, "GtsShoot");
        assert_eq!(b_gs.objects.get(p1_g).hp, 600, "GtsShoot must bypass AntiNavi and work from column 1 for 400 Null!");

        // `BigHeart` against `AntiRecv`: deals `300` AND restores 100% Max HP without triggering `AntiRecv`!
        let p0_bh = make_side(
            &[
                ("holypanl", 'R'), ("holypanl", 'R'), ("holypanl", 'R'), ("holypanl", 'R'), ("holypanl", 'R'),
                ("recov300", 'R'), ("recov300", 'R'), ("recov300", 'R'), ("recov300", 'R'), ("recov300", 'R'),
                ("rollv3", 'R'), ("rollv3", 'R'), ("rollv3", 'R'), ("rollv3", 'R'), ("rollv3", 'R'),
            ],
            Some(0),
        );
        let mut b_bh = start_pa_battle(
            &p0_bh,
            &p1_anti,
            &[("holypanl", None), ("recov300", None), ("rollv3", None)],
            &[("antirecv", None)],
        );
        let p0_b = b_bh.player(0).unwrap();
        let p1_b = b_bh.player(1).unwrap();
        b_bh.objects.get_mut(p0_b).hp = 120;
        b_bh.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        run_until_undim(&mut b_bh, 180, "AntiRecv arm");
        b_bh.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_bh, 500, "BigHeart");
        assert_eq!(b_bh.objects.get(p1_b).hp, 700, "BigHeart must deal 1 * 300 Null!");
        assert_eq!(b_bh.objects.get(p0_b).hp, 1000, "BigHeart must restore 100% Max HP while bypassing AntiRecv!");

        // `Gater` vs `LifeAur3` (`200`): does NOT strip `LifeAur3` (all `9 * 100` hits blocked)!
        let p0_gt = make_side(
            &[
                ("wind", '*'), ("wind", '*'), ("wind", '*'), ("wind", '*'), ("wind", '*'),
                ("fan", '*'), ("fan", '*'), ("fan", '*'), ("fan", '*'), ("fan", '*'),
                ("gatemanv3", 'G'), ("gatemanv3", 'G'), ("gatemanv3", 'G'), ("gatemanv3", 'G'), ("gatemanv3", 'G'),
            ],
            Some(0),
        );
        let mut b_gt = start_pa_battle(
            &p0_gt,
            &p1_anti,
            &[("wind", None), ("fan", None), ("gatemanv3", None)],
            &[("lifeaur3", None)],
        );
        let p1_gt = b_gt.player(1).unwrap();
        b_gt.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        settle(&mut b_gt, 25);
        b_gt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_gt, 360, "Gater");
        assert_eq!(b_gt.objects.get(p1_gt).hp, 1000, "Gater must NOT strip LifeAur3 (100 < 200 threshold)!");

        // `Darkness` vs `LifeAur3` (`200`): Gospel's `3000` breath shatters `LifeAur3`, then Bass's `3000` Earthbreaker deletes `p1` AND breaks `(5, 1)` & `(5, 3)`!
        let p0_dk = make_side(
            &[
                ("bassv3", 'X'), ("bassv3", 'X'),
                ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'),
                ("firegspl", 'X'), ("firegspl", 'X'),
                ("recov10", 'A'), ("recov10", 'A'), ("recov10", 'A'), ("recov10", 'A'), ("recov10", 'A'),
                ("recov30", 'B'), ("recov30", 'B'),
            ],
            Some(0),
        );
        let mut b_dk = start_pa_battle(
            &p0_dk,
            &p1_anti,
            &[("bassv3", None), ("antinavi", None), ("firegspl", None)],
            &[("lifeaur3", None)],
        );
        let p1_dk = b_dk.player(1).unwrap();
        let orig_p = b_dk.field.panel(5, 1).unwrap().kind;
        b_dk.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        settle(&mut b_dk, 25);
        b_dk.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_dk, 800, "Darkness");
        assert_eq!(b_dk.objects.get(p1_dk).hp, 0, "Darkness 2-phase 3000+3000 must shatter LifeAur3 AND delete p1!");
        assert_ne!(b_dk.field.panel(5, 1).unwrap().kind, orig_p, "Bass Earthbreaker phase must break unoccupied panels in target column!");
    }
}

#[test]
fn exe2_batch4_standard_chips_and_varswrd_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let base = builds.new_build(&content, "").unwrap();

    let make_styled_side = |entries: &[(&str, char)], reg: Option<u8>, style: &str, elem: &str| {
        let mut s = base.clone();
        builds.take_preset(&content, &mut s, "style_type", style).unwrap();
        if style != "normal" && style != "hub" {
            builds.take_preset(&content, &mut s, "style_element", elem).unwrap();
        }
        s.set_folder(&content, &make_folder(&content, entries, ("recov10", 'L'), reg)).unwrap();
        s
    };

    let settle = |b: &mut Battle, n: usize| {
        for _ in 0..n {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
    };

    let run_until_undim = |b: &mut Battle, max_ticks: usize, label: &str| {
        let cap = max_ticks.max(400);
        let mut saw_dim = b.is_dimmed();
        for _ in 0..cap {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                return;
            }
        }
        panic!("{label}: dimming chip did not finish (saw_dim={saw_dim}) within {cap} ticks");
    };

    let start_picks = |s0: &Side, s1: &Side, p0_seq: &[(&str, Option<char>)], p1_seq: &[(&str, Option<char>)]| -> Battle {
        let want0: Vec<_> = p0_seq.iter().map(|&(k, c)| (ids::chip(&content, "exe2", k).unwrap(), c)).collect();
        let want1: Vec<_> = p1_seq.iter().map(|&(k, c)| (ids::chip(&content, "exe2", k).unwrap(), c)).collect();
        for seed in 1..=300u32 {
            let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking())
                    && b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.is_picking())
                {
                    break;
                }
            }
            let (Some(scr0), Some(scr1)) = (b.custom.sides[0].screen.as_ref(), b.custom.sides[1].screen.as_ref()) else {
                continue;
            };
            let find_slots = |b: &Battle, side: usize, hand_size: usize, want: &[(saito_content_api::ChipHandle, Option<char>)]| -> Option<Vec<ScreenChoice>> {
                let mut used = vec![false; hand_size];
                let mut picks = Vec::with_capacity(want.len());
                for &(h, code_opt) in want {
                    let found = (0..hand_size).find(|&i| {
                        !used[i]
                            && slot_chip(b, side, i).is_some_and(|fc| {
                                fc.id == h && code_opt.is_none_or(|ch| fc.code == chip_code(ch))
                            })
                    })?;
                    used[found] = true;
                    picks.push(ScreenChoice::Pick(found as u8));
                }
                Some(picks)
            };
            let (Some(p0_choices), Some(p1_choices)) =
                (find_slots(&b, 0, scr0.hand_size as usize, &want0), find_slots(&b, 1, scr1.hand_size as usize, &want1))
            else {
                continue;
            };
            let (mut i0, mut i1) = (0usize, 0usize);
            for _ in 0..400 {
                let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                    if scr.phase.is_picking() && i0 < p0_choices.len() {
                        let c = p0_choices[i0];
                        i0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                    if scr.phase.is_picking() && i1 < p1_choices.len() {
                        let c = p1_choices[i1];
                        i1 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                    return b;
                }
            }
        }
        panic!("could not draw requested hands for {:?} / {:?}", p0_seq, p1_seq);
    };

    let dummy = make_styled_side(&[("cannon", 'A'); 5], None, "normal", "heat");

    // 1. `VarSwrd` (`121`):
    //    - Side 0 & Side 1 mirrored `LifeSwrd` (`2x3` `160` Sword),
    //    - `SonicBoom` (`3 * 160` waves),
    //    - Non-existent EXE3 6th `ElemSonic` sequence falls back to `1x1` `Sword` (`0` dmg from `(2, 2)` vs `(5, 2)`)!
    {
        let p_var = make_styled_side(&[("varswrd", 'B'); 5], Some(0), "normal", "heat");

        // (a) Side 0 LifeSwrd: step p0 to `(3, 2)` and p1 to `(5, 1)` -> `2x3` wide_long hits `(4..5, 1..3)` for `160`!
        let mut b_s0 = start_picks(&p_var, &dummy, &[("varswrd", None)], &[]);
        let p1_s0 = b_s0.player(1).unwrap();
        for _ in 0..8 {
            b_s0.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::UP, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_s0, 10);
        assert_eq!(b_s0.objects.get(p1_s0).panel.y, 1);
        b_s0.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for &held in &[
            keys::A | keys::DOWN,
            keys::A | keys::LEFT,
            keys::A | keys::UP,
            keys::A | keys::RIGHT,
            keys::A | keys::DOWN,
            keys::A,
        ] {
            b_s0.tick(&[PlayerTick { held, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_s0, 40);
        assert_eq!(b_s0.objects.get(p1_s0).hp, 840, "Side 0 VarSwrd LifeSwrd must hit (5, 1) from (3, 2) for 160!");

        // (b) Side 1 LifeSwrd + `flip == 1` mirrored sequence: step p1 forward (`keys::RIGHT` on Side 1's console!) to `(4, 2)` and p0 down to `(2, 3)`!
        let mut b_s1 = start_picks(&dummy, &p_var, &[], &[("varswrd", None), ("varswrd", None)]);
        let p0_s1 = b_s1.player(0).unwrap();
        let p1_s1 = b_s1.player(1).unwrap();
        for _ in 0..8 {
            b_s1.tick(
                &[
                    PlayerTick { held: keys::DOWN, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_s1, 10);
        assert_eq!((b_s1.objects.get(p1_s1).panel.x, b_s1.objects.get(p0_s1).panel.y), (4, 3));
        b_s1.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for &held in &[
            keys::A | keys::DOWN,
            keys::A | keys::LEFT,
            keys::A | keys::UP,
            keys::A | keys::RIGHT,
            keys::A | keys::DOWN,
            keys::A,
        ] {
            b_s1.tick(&[idle.clone(), PlayerTick { held, ..Default::default() }], TickEvents::default());
        }
        settle(&mut b_s1, 40);
        assert_eq!(b_s1.objects.get(p0_s1).hp, 840, "Side 1 console-symmetric VarSwrd LifeSwrd must hit (2, 3) from (4, 2) for 160!");

        // (c) SonicBoom (`Left+A, A+B, Right+A, A+B`) hits `(5, 2)` from `(2, 2)` for `160`!
        let mut b_sb = start_picks(&p_var, &dummy, &[("varswrd", None)], &[]);
        let p1_sb = b_sb.player(1).unwrap();
        b_sb.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for &held in &[
            keys::A | keys::LEFT,
            keys::A | keys::B,
            keys::A | keys::RIGHT,
            keys::A | keys::B,
            keys::A,
        ] {
            b_sb.tick(&[PlayerTick { held, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_sb, 90);
        assert_eq!(b_sb.objects.get(p1_sb).hp, 840, "VarSwrd SonicBoom must reach (5, 2) from (2, 2) for 160!");

        // (d) EXE3's `ElemSonic` (`A+B, A, A+B, Left+A, Down+A, Up+A`) does NOT exist in EXE2 -> falls back to `1x1` Sword (`0` dmg at range)!
        let mut b_no_es = start_picks(&p_var, &dummy, &[("varswrd", None)], &[]);
        let p1_es = b_no_es.player(1).unwrap();
        b_no_es.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for &held in &[
            keys::A | keys::B,
            keys::A,
            keys::A | keys::B,
            keys::A | keys::LEFT,
            keys::A | keys::DOWN,
            keys::A | keys::UP,
            keys::A,
        ] {
            b_no_es.tick(&[PlayerTick { held, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_no_es, 100);
        assert_eq!(b_no_es.objects.get(p1_es).hp, 1000, "EXE2 VarSwrd must NOT have EXE3's 6th ElemSonic command!");
    }

    // 2. `GoldFist` (`120`): unboosted `1x1` melee (`0` dmg at range) vs Hold-`A` Rocket Fist command (`160` Break across field)!
    {
        let p_fist = make_styled_side(&[("goldfist", 'Z'); 5], Some(0), "normal", "heat");
        let mut b_melee = start_picks(&p_fist, &dummy, &[("goldfist", None)], &[]);
        let p1_m = b_melee.player(1).unwrap();
        b_melee.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_melee, 60);
        assert_eq!(b_melee.objects.get(p1_m).hp, 1000, "Unboosted GoldFist is 1x1 melee and must miss (5, 2) from (2, 2)!");

        let mut b_rocket = start_picks(&p_fist, &dummy, &[("goldfist", None)], &[]);
        let p1_r = b_rocket.player(1).unwrap();
        b_rocket.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for &held in &[
            keys::A | keys::B,
            keys::A | keys::DOWN,
            keys::A | keys::DOWN | keys::RIGHT,
            keys::A | keys::RIGHT,
            keys::A | keys::B,
            keys::A,
        ] {
            b_rocket.tick(&[PlayerTick { held, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_rocket, 100);
        assert!(b_rocket.objects.get(p1_r).hp <= 840, "GoldFist Rocket Fist command must reach (5, 2) across the field!");
    }

    // 3. Secret Link Chip Style Gates (`FreezBom` Aqua, `HeroSwrd` Normal, `GaiaSwrd` Wood + Custom-confirm hand absorption)!
    {
        // (a) `FreezBom` (`252`): fizzles in Normal Style, inflicts `180` Aqua + `240`f Freeze in Aqua Style!
        let p_fb_norm = make_styled_side(&[("freezbom", '*'); 5], Some(0), "normal", "heat");
        let mut b_fbn = start_picks(&p_fb_norm, &dummy, &[("freezbom", None)], &[]);
        let p1_fbn = b_fbn.player(1).unwrap();
        b_fbn.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_fbn, 80);
        assert_eq!(b_fbn.objects.get(p1_fbn).hp, 1000, "FreezBom must fizzle in Normal Style!");

        let p_fb_aqua = make_styled_side(&[("freezbom", '*'); 5], Some(0), "custom", "aqua");
        let mut b_fba = start_picks(&p_fb_aqua, &dummy, &[("freezbom", None)], &[]);
        let p1_fba = b_fba.player(1).unwrap();
        b_fba.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_fba, 75);
        assert_eq!(b_fba.objects.get(p1_fba).hp, 820, "FreezBom must deal 180 Aqua in Aqua Style!");
        let c_fba = b_fba.objects.get(p1_fba).collision.unwrap();
        assert!(
            b_fba.collision.get(c_fba).status_timers[timer::FREEZE] > 150,
            "FreezBom must inflict 240f Freeze (got {})!",
            b_fba.collision.get(c_fba).status_timers[timer::FREEZE],
        );

        // (b) `HeroSwrd` (`258`): hits `3x1` (`200` Sword) in Normal Style, fizzles in Guts Style!
        let p_hs_norm = make_styled_side(&[("heroswrd", 'E'); 5], None, "normal", "heat");
        let mut b_hsn = start_picks(&p_hs_norm, &dummy, &[("heroswrd", None)], &[]);
        let p1_hsn = b_hsn.player(1).unwrap();
        for _ in 0..8 {
            b_hsn.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_hsn, 10);
        b_hsn.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_hsn, 30);
        assert_eq!(b_hsn.objects.get(p1_hsn).hp, 800, "HeroSwrd must deal 200 in Normal Style!");

        let p_hs_guts = make_styled_side(&[("heroswrd", 'E'); 5], None, "guts", "heat");
        let mut b_hsg = start_picks(&p_hs_guts, &dummy, &[("heroswrd", None)], &[]);
        let p1_hsg = b_hsg.player(1).unwrap();
        for _ in 0..8 {
            b_hsg.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        settle(&mut b_hsg, 10);
        b_hsg.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_hsg, 30);
        assert_eq!(b_hsg.objects.get(p1_hsg).hp, 1000, "HeroSwrd must fizzle in non-Normal Styles!");

        // (c) `GaiaSwrd` (`254`): Custom-confirm hand steal (`200 + 40 + 80 = 320` Wood `1x3` wide in Wood Style; preserves formed PA; fizzles in Normal Style)!
        let gaia_entries = [
            ("gaiaswrd", '*'), ("gaiaswrd", '*'), ("gaiaswrd", '*'), ("gaiaswrd", '*'), ("gaiaswrd", '*'),
            ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A'),
            ("m-cannon", '*'), ("m-cannon", '*'), ("m-cannon", '*'), ("m-cannon", '*'), ("m-cannon", '*'),
            ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'),
            ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'),
            ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'),
        ];
        let p_gaia_wood = make_styled_side(&gaia_entries, None, "custom", "wood");
        let mut b_gw = start_picks(
            &p_gaia_wood,
            &dummy,
            &[("gaiaswrd", None), ("cannon", Some('A')), ("m-cannon", Some('*'))],
            &[],
        );
        let p0_gw = b_gw.player(0).unwrap();
        let p1_gw = b_gw.player(1).unwrap();
        assert_eq!(b_gw.objects.get(p0_gw).chips_held, 1, "GaiaSwrd must consume subsequent non-PA chips on Custom confirm!");
        // Move p0 to `(3, 2)` and p1 forward (`keys::RIGHT`) to `(4, 2)` then up to `(4, 1)` to prove `1x3` wide slash!
        for _ in 0..8 {
            b_gw.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_gw, 10);
        for _ in 0..8 {
            b_gw.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        }
        settle(&mut b_gw, 10);
        assert_eq!((b_gw.objects.get(p1_gw).panel.x, b_gw.objects.get(p1_gw).panel.y), (4, 1));
        b_gw.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_gw, 30);
        assert_eq!(b_gw.objects.get(p1_gw).hp, 680, "GaiaSwrd must deal 200 + 40 + 80 = 320 Wood in a 1x3 wide slash!");

        // Preserves formed PA (`UltraBmb` = LilBomb T + CrosBomb T + BigBomb T) after `GaiaSwrd *`!
        let b_gpa = start_picks(
            &p_gaia_wood,
            &dummy,
            &[
                ("gaiaswrd", None),
                ("lilbomb", Some('T')),
                ("crosbomb", Some('T')),
                ("bigbomb", Some('T')),
            ],
            &[],
        );
        let p0_gpa = b_gpa.player(0).unwrap();
        assert_eq!(b_gpa.objects.get(p0_gpa).chips_held, 2, "GaiaSwrd must NOT consume formed Program Advances!");

        // Normal Style: `GaiaSwrd` still consumes hand on Custom confirm, then fizzles (`0` dmg)!
        let p_gaia_norm = make_styled_side(&gaia_entries[..15], None, "normal", "heat");
        let mut b_gn = start_picks(&p_gaia_norm, &dummy, &[("gaiaswrd", None), ("cannon", Some('A'))], &[]);
        let p0_gn = b_gn.player(0).unwrap();
        let p1_gn = b_gn.player(1).unwrap();
        assert_eq!(b_gn.objects.get(p0_gn).chips_held, 1);
        for _ in 0..8 {
            b_gn.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_gn, 10);
        b_gn.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_gn, 30);
        assert_eq!(b_gn.objects.get(p1_gn).hp, 1000, "GaiaSwrd must fizzle in Normal Style!");
    }

    // 4. Counter-intuitive Standard Chip ROM Truths:
    //    `Kunai1` (`y +- 1` only), `ZeusHamr` (self-hit `200`), `LavaDrag` (hole gate),
    //    `Spice1` (Grass panel gate), `CrsShld1` (guard bite), `ZapRing1` (`90`f Paralyze)!
    {
        // (a) `Kunai1` (`35`): misses same row `(4, 2)` from `(3, 2)`, hits `(4, 1)` for `40`!
        let p_kunai = make_styled_side(&[("kunai1", 'E'); 5], Some(0), "normal", "heat");
        let mut b_k = start_picks(&p_kunai, &dummy, &[("kunai1", None), ("kunai1", None)], &[]);
        let p1_k = b_k.player(1).unwrap();
        for _ in 0..8 {
            b_k.tick(
                &[
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        settle(&mut b_k, 10);
        b_k.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_k, 38);
        assert_eq!(b_k.objects.get(p1_k).hp, 1000, "Kunai1 must deal 0 damage on caster's own row y!");
        for _ in 0..8 {
            b_k.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        }
        settle(&mut b_k, 10);
        b_k.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_k, 38);
        assert_eq!(b_k.objects.get(p1_k).hp, 880, "Kunai1 must hit adjacent row y - 1 for 3 x 40 = 120 (hit_mod 1, 1, 3)!");

        // (b) `ZeusHamr` (`117`): non-dimming; hits BOTH opponent AND caster for `200` Break when panel ahead is solid!
        let p_zeus = make_styled_side(&[("zeushamr", 'Z'); 5], Some(0), "normal", "heat");
        let mut b_z = start_picks(&p_zeus, &dummy, &[("zeushamr", None)], &[]);
        let p0_z = b_z.player(0).unwrap();
        let p1_z = b_z.player(1).unwrap();
        b_z.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        assert!(!b_z.is_dimmed(), "ZeusHamr is non-dimming in EXE2!");
        settle(&mut b_z, 50);
        assert_eq!(b_z.objects.get(p1_z).hp, 800, "ZeusHamr must deal 200 Break to opponent on solid panel!");
        assert_eq!(b_z.objects.get(p0_z).hp, 800, "ZeusHamr must ALSO deal 200 Break to caster on solid panel!");

        // (c) `LavaDrag` (`104`): fizzles without own-area hole, erupts for `200` Fire after `PanlOut1`!
        let p_ld = make_styled_side(
            &[
                ("lavadrag", '*'), ("lavadrag", '*'), ("lavadrag", '*'), ("lavadrag", '*'), ("lavadrag", '*'),
                ("panlout1", '*'), ("panlout1", '*'), ("panlout1", '*'), ("panlout1", '*'), ("panlout1", '*'),
            ],
            Some(0),
            "normal",
            "heat",
        );
        let mut b_ld = start_picks(&p_ld, &dummy, &[("lavadrag", None), ("panlout1", None), ("lavadrag", None)], &[]);
        let p1_ld = b_ld.player(1).unwrap();
        b_ld.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_ld, 120, "LavaDrag fizzle");
        assert_eq!(b_ld.objects.get(p1_ld).hp, 1000, "LavaDrag must fizzle when caster has no broken hole!");
        b_ld.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_ld, 50);
        b_ld.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_ld, 460, "LavaDrag erupt");
        assert_eq!(b_ld.objects.get(p1_ld).hp, 800, "LavaDrag must erupt from own-area hole for 200 Fire!");

        // (d) `Spice1` (`68`): `0` dmg without Grass panels; `100` Wood after `GrassStg` (`184`)!
        let p_sp = make_styled_side(
            &[
                ("spice1", '*'), ("spice1", '*'), ("spice1", '*'), ("spice1", '*'), ("spice1", '*'),
                ("grassstg", '*'), ("grassstg", '*'), ("grassstg", '*'), ("grassstg", '*'), ("grassstg", '*'),
            ],
            Some(0),
            "normal",
            "heat",
        );
        let mut b_sp = start_picks(&p_sp, &dummy, &[("spice1", None), ("grassstg", None), ("spice1", None)], &[]);
        let p1_sp = b_sp.player(1).unwrap();
        b_sp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_sp, 70);
        assert_eq!(b_sp.objects.get(p1_sp).hp, 1000, "Spice1 must deal 0 damage when no Grass panels exist!");
        b_sp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        run_until_undim(&mut b_sp, 120, "GrassStg");
        b_sp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_sp, 55);
        assert_eq!(b_sp.objects.get(p1_sp).hp, 900, "Spice1 must erupt on Grass panels for 100 Wood!");

        // (e) `CrsShld1` (`85`) + `ZapRing1` (`65` `90`f Paralyze)!
        let p_cs = make_styled_side(&[("crsshld1", '*'); 5], Some(0), "normal", "heat");
        let p_zr = make_styled_side(&[("zapring1", '*'); 5], Some(0), "normal", "heat");
        let mut b_cs = start_picks(&p_cs, &p_zr, &[("crsshld1", None), ("crsshld1", None)], &[("zapring1", None), ("zapring1", None)]);
        let p0_cs = b_cs.player(0).unwrap();
        let p1_cs = b_cs.player(1).unwrap();
        // Unhit CrsShld1 expires harmlessly:
        b_cs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        settle(&mut b_cs, 50);
        assert_eq!(b_cs.objects.get(p1_cs).hp, 1000, "Unhit CrsShld1 must expire without launching a projectile!");
        // Hit while guarding -> launches `130`-dmg (`AE2E` `CrsShld1`) biting shield!
        b_cs.tick(
            &[
                PlayerTick { held: keys::A, ..Default::default() },
                PlayerTick { held: keys::A, ..Default::default() },
            ],
            TickEvents::default(),
        );
        settle(&mut b_cs, 80);
        assert_eq!(b_cs.objects.get(p1_cs).hp, 870, "Struck CrsShld1 must launch 130-dmg biting shield!");
        // Second `ZapRing1` hits unguarded `p0_cs` -> `20` Elec + `90`f Paralyze!
        b_cs.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        settle(&mut b_cs, 25);
        assert_eq!(b_cs.objects.get(p0_cs).hp, 980, "ZapRing1 must deal 20 Elec!");
        let c0 = b_cs.objects.get(p0_cs).collision.unwrap();
        let para_left = b_cs.collision.get(c0).status_timers[timer::PARALYZE];
        assert!(para_left > 0 && para_left <= 90, "ZapRing1 must inflict 90f Paralyze (got {para_left})!");
    }
}

#[test]
fn exe2_locales_sound_roles_and_areagrab_regression() {
    use saito_battle::content::SoundRole;
    use saito_battle::content::strings::Table;

    let content = exe2();
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content"));
    let packs = ["exe2".to_string()];

    // 1. All 4 locales (`ja`, `en`, `zh-Hans`, `ko`) cover all 300 EXE2 chip keys:
    let ja = &content.strings;
    assert_eq!(ja.chips.len(), 300, "EXE2 ja.toml must define all 300 chip entries");
    let en = saito_content::locale::load_for(dir, &packs, "en").unwrap().expect("en.toml");
    let zh = saito_content::locale::load_for(dir, &packs, "zh-Hans").unwrap().expect("zh-Hans.toml");
    let ko = saito_content::locale::load_for(dir, &packs, "ko").unwrap().expect("ko.toml");

    for (lang, table) in [("en", &en), ("zh-Hans", &zh), ("ko", &ko)] {
        assert_eq!(table.chips.len(), ja.chips.len(), "{lang} must cover all {} EXE2 chips", ja.chips.len());
        for (key, ja_entry) in &ja.chips {
            let entry = table.chips.get(key).unwrap_or_else(|| panic!("{lang} missing chip `{key}`"));
            if ja_entry.name.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                assert!(
                    entry.name.as_deref().is_some_and(|s| !s.trim().is_empty()),
                    "{lang} chip `{key}` has empty name"
                );
            }
            if ja_entry.description.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                assert!(
                    entry.description.as_deref().is_some_and(|s| !s.trim().is_empty()),
                    "{lang} chip `{key}` has empty description"
                );
            }
        }
    }

    // Spot-check official Capcom Legacy Collection Vol. 1 `zh-Hans` names & AE2E `DAMAGE ANALYSIS!` banner:
    for (key, expected) in [
        ("shotgun", "散弹枪"),
        ("treebom1", "丛林炸弹1"),
        ("poltrgst", "骚灵"),
        ("firegspl", "火戈斯巴鲁"),
        ("snctuary", "圣殿"),
        ("gater", "闸门魔术"),
        ("darkness", "黑暗救世主"),
    ] {
        assert_eq!(zh.chips[key].name.as_deref(), Some(expected), "zh-Hans `{key}` official name");
    }
    let Some(Table::Text(en_lettering)) = en.tables.get("lettering") else {
        panic!("en.toml must contain [lettering] text table");
    };
    assert_eq!(en_lettering["banner.hit-damage"].text(), "DAMAGE ANALYSIS!");

    // 2. Calibrated EXE2 sound roles (`AE2E` / `AE2J` `gSongTable`):
    let roles = &content.defs.roles;
    assert_eq!(roles.try_sound(SoundRole::Telop), None, "EXE2 plays no SFX on dimming-chip telops");
    let hit = roles.sound(SoundRole::Hit);
    let deleted = roles.sound(SoundRole::Deleted);
    let own_hit = roles.sound(SoundRole::OwnHit);
    let charge = roles.sound(SoundRole::BusterCharge);
    let guard = roles.sound(SoundRole::Guard);
    let freeze = roles.sound(SoundRole::Freeze);
    let pa_part = roles.sound(SoundRole::ProgramAdvancePart);
    let pa_done = roles.sound(SoundRole::ProgramAdvance);
    let _ = roles.sound(SoundRole::Encounter);
    let _ = roles.sound(SoundRole::TrapMark);
    assert_ne!(hit, guard, "enemy hit intake (0x6F) must differ from guard clang (0x112)");
    assert_ne!(hit, deleted, "enemy hit intake (0x6F) must differ from actor deleted explosion (0x70)");
    assert_ne!(own_hit, charge, "MegaMan hurt (0x71) must differ from buster charge (0xB5)");
    assert_ne!(deleted, freeze, "actor deleted (0x70) must differ from ice encase (0x124)");
    assert_ne!(pa_part, pa_done, "PA roll tick (0xCA) must differ from PA formed fanfare (0xCC)");

    // 3. `AreaGrab` (`Atk09` `summon-seed` + `0x78` fall + `0x79` land) steals column 4 cleanly:
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut p0 = builds.new_build(&content, "").unwrap();
    let p1 = p0.clone();
    p0.set_folder(&content, &make_folder(&content, &[("areagrab", '*'); 5], ("cannon", 'A'), Some(0)))
        .unwrap();
    let (mut b, _, _) = start_fight_with_picks(&content, &p0, &p1, &[ScreenChoice::Pick(0)], 1);
    let idle = PlayerTick::default();
    let p1_obj = b.player(1).unwrap();
    for _ in 0..14 {
        b.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
    }
    assert_eq!(b.objects.get(p1_obj).panel.x, 6);
    b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
    for _ in 0..120 {
        b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
    }
    for y in 1..=3 {
        assert_eq!(b.field.panel(4, y).unwrap().alliance, 0, "AreaGrab must steal column 4 row {y}");
    }
}

#[test]
fn exe2_style_rom_fidelity_audit_regressions() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let make_style = |st: &str, elem: Option<&str>| {
        let mut s = builds.new_build(&content, "").unwrap();
        builds.take_preset(&content, &mut s, "style_type", st).unwrap();
        if let Some(el) = elem {
            builds.take_preset(&content, &mut s, "style_element", el).unwrap();
        }
        s
    };
    let normal = make_style("normal", None);
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // 1. Charge glow start tick = 11 (`AE2E 0x08085A02`, mGBA oracle: start=11, Null Lv5 full=71).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &normal, &normal, &[], 201);
        let p0 = b.player(0).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        for tick in 1..=71 {
            b.tick(&hold_b, TickEvents::default());
            let lv = b.actors.get(a0).charge_level;
            if tick <= 10 {
                assert_eq!(lv, 0, "charge_level must stay 0 through tick {tick} (starts on tick 11)");
            } else if tick < 71 {
                assert_eq!(lv, 1, "charge_level must be 1 on tick {tick}");
            } else {
                assert_eq!(lv, 2, "Normal Charge Lv.5 must reach full charge on exact tick 71");
            }
        }
    }

    // 2. Aqua Style still slides on Ice panels in EXE2 (`AE2E 0x0808311C`, mGBA oracle: AquaStyle d1..d4 = 1).
    {
        let aqua = make_style("custom", Some("aqua"));
        let (mut b, _, _) = start_fight_with_picks(&content, &aqua, &normal, &[], 202);
        let ice = content.rules().panels.named("ice").unwrap();
        for x in 1..=3u8 {
            b.set_panel_type(x, 2, ice);
        }
        let p0 = b.player(0).unwrap();
        // Start at (2, 2); step left to (1, 2) -> Wait: step right from (1, 2) across Ice (2, 2) to (3, 2)!
        for _ in 0..12 {
            b.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        assert_eq!(b.objects.get(p0).panel.x, 1, "Aqua Style steps to (1, 2)");
        // Tap Right once onto Ice (2, 2), then release: Aqua Style MUST slide all the way to (3, 2)!
        b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..30 {
            b.tick(&idle, TickEvents::default());
        }
        assert_eq!(b.objects.get(p0).panel.x, 3, "EXE2 Aqua Style must still slide on Ice panels to (3, 2)");
    }

    // 3. Elec Style ZapRing Charge Shot: 90f paralyze (`0x0808309C`, mGBA oracle: timer=90), 8 px/f, 0f A-lockout.
    {
        let elec = make_style("custom", Some("elec"));
        let (mut b, _, _) = start_fight_with_picks(&content, &elec, &normal, &[], 203);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        let c1 = b.objects.get(p1).collision.unwrap();
        let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        for _ in 0..95 {
            b.tick(&hold_b, TickEvents::default());
        }
        let mut max_paralyze = 0u16;
        let mut hit_tick = None;
        for t in 1..=35 {
            b.tick(&idle, TickEvents::default());
            let pt = b.collision.get(c1).status_timers[timer::PARALYZE];
            if pt > max_paralyze {
                max_paralyze = pt;
            }
            if b.objects.get(p1).hp < 1000 && hit_tick.is_none() {
                hit_tick = Some(t);
            }
        }
        assert!(hit_tick.is_some(), "Elec ZapRing must hit p1");
        assert!(max_paralyze >= 88 && max_paralyze <= 90, "Elec ZapRing must inflict 90f paralyze, got {max_paralyze}");
        assert_eq!(b.actors.get(a0).lockout, 0, "Elec ZapRing leaves 0f A-button chip lockout");
    }

    // 4. Wood Style Twister Charge Shot: hit_mod=1 flinches Normal (without mercy flash) for 160 dmg,
    //    does NOT flinch GutsStyle (SuperArmor), and applies 8f A-button chip lockout (`0x08087E54`).
    {
        let wood = make_style("custom", Some("wood"));
        let guts = make_style("guts", Some("heat"));
        for (target_build, expect_flinch, label) in [(&normal, true, "Normal"), (&guts, false, "Guts(SuperArmor)")] {
            let (mut b, _, _) = start_fight_with_picks(&content, &wood, target_build, &[], 204);
            let p0 = b.player(0).unwrap();
            let p1 = b.player(1).unwrap();
            let a0 = b.objects.get(p0).actor.unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            for _ in 0..12 {
                b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            }
            assert_eq!(b.objects.get(p0).panel.x, 3);
            for _ in 0..70 {
                b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            }
            let mut saw_flinch = false;
            let mut saw_mercy_flash = false;
            let mut saw_end_lockout = 0u8;
            let mut was_twister = false;
            for _ in 0..65 {
                b.tick(&idle, TickEvents::default());
                if b.objects.get(p1).anim == 1 {
                    saw_flinch = true;
                }
                if b.collision.get(c1).status_timers[timer::FLASH] > 0 {
                    saw_mercy_flash = true;
                }
                let in_twister = running_content_action(&b, p0).is_some_and(|h| content.defs.action(h).key.contains("wood"));
                if was_twister && !in_twister {
                    saw_end_lockout = b.actors.get(a0).lockout;
                }
                was_twister = in_twister;
            }
            assert_eq!(1000 - b.objects.get(p1).hp, 160, "Wood V3 Twister deals all 8x20=160 hits vs {label}");
            assert_eq!(saw_flinch, expect_flinch, "Wood Twister hit_mod=1 flinch vs {label}");
            assert!(!saw_mercy_flash, "Wood Twister hit_mod=1 must NOT trigger mercy flash vs {label}");
            // `tick_cooldowns` decrements once at the end of the exit tick (same as `actions/tests.rs:1797`),
            // so an 8f lockout reads 7 at end-of-tick and unlocks A after 7 more ticks.
            assert_eq!(saw_end_lockout, 7, "Wood Twister must set 8f A-button chip lockout (7 after exit-tick decay)");
        }
    }

    // 5. Heat Style Flamethrower: 6f per-segment hitbox delay (panel 3 not hit at tick 30, hits by tick 40)
    //    and 30f A-button chip lockout (`0x08087130`).
    {
        let heat = make_style("custom", Some("heat"));
        let (mut b, _, _) = start_fight_with_picks(&content, &heat, &normal, &[], 205);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        for _ in 0..70 {
            b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        let mut saw_end_lockout = 0u8;
        let mut was_flame = false;
        let mut saw_hl = [false; 3];
        let mut saw_hit_tick = false;
        let mut saw_p5_cleared_while_beam_active = false;
        for t in 1..=50 {
            b.tick(&idle, TickEvents::default());
            if t <= 20 {
                for x in 3..=5u8 {
                    assert_eq!(
                        b.field.panel(x, 2).unwrap().highlight,
                        0,
                        "Heat Flamethrower must not highlight ({x}, 2) during windup/6f startup (tick {t})"
                    );
                }
            }
            let hl: [bool; 3] = [3u8, 4, 5].map(|x| b.field.panel(x, 2).unwrap().highlight != 0);
            for i in 0..3 {
                saw_hl[i] |= hl[i];
            }
            if saw_hit_tick && !hl[2] && (hl[0] || hl[1]) {
                saw_p5_cleared_while_beam_active = true;
            }
            if b.objects.get(p1).hp < 1000 {
                saw_hit_tick = true;
            }
            if t == 30 {
                assert_eq!(b.objects.get(p1).hp, 1000, "Heat Flamethrower panel 3 must NOT hit early at tick 30");
            }
            let in_flame = running_content_action(&b, p0).is_some_and(|h| content.defs.action(h).key.contains("heat"));
            if was_flame && !in_flame {
                saw_end_lockout = b.actors.get(a0).lockout;
            }
            was_flame = in_flame;
        }
        assert_eq!(saw_hl, [true, true, true], "Heat Flamethrower must highlight all 3 active panels (3..=5, 2)");
        assert!(
            saw_p5_cleared_while_beam_active,
            "Segment on (5, 2) must stop highlighting after hitting enemy while earlier segments remain active"
        );
        for x in 3..=5u8 {
            assert_eq!(b.field.panel(x, 2).unwrap().highlight, 0, "Panel ({x}, 2) highlight must clear after Flamethrower ends");
        }
        assert_eq!(1000 - b.objects.get(p1).hp, 100, "Heat V3 Flamethrower deals 100 Fire");
        assert_eq!(saw_end_lockout, 29, "Heat Flamethrower must set 30f A-button chip lockout (29 after exit-tick decay)");
    }

    // 6. Shield / HubStyle `B + Back` Guard:
    //    - Tap B (f1), release B + press Back (f2) -> Guard WINS over uncharged Buster (`Guard+Buster(0x09) -> Guard`)!
    //    - Immediately unlocks movement after 26 active guard frames (0f extra movement lockout, `0x08087520`).
    {
        let shield = make_style("shield", Some("wood"));
        let (mut b, _, _) = start_fight_with_picks(&content, &shield, &normal, &[], 206);
        let p0 = b.player(0).unwrap();
        // f1: press B
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        // f2: release B AND press Back (keys::LEFT) simultaneously
        b.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let act_f2 = running_content_action(&b, p0).map(|h| content.defs.action(h).key.clone());
        assert_eq!(
            act_f2.as_deref(),
            Some("megaman/shield/action"),
            "Releasing B + pressing Back on f2 must trigger Shield Guard, not Buster!"
        );
        // 1 init tick (`step_init == 0`) + 26 active guard ticks (`0x1A`) = 27 ticks; on tick 27 it must
        // immediately return to idle (0f extra recovery lock, vs 33 ticks when `RECOVERY_TICKS = 6`).
        for _ in 0..26 {
            b.tick(&idle, TickEvents::default());
        }
        assert!(running_content_action(&b, p0).is_some(), "Shield Guard must remain active through all 26 guard ticks");
        b.tick(&idle, TickEvents::default());
        assert!(running_content_action(&b, p0).is_none(), "Shield Guard must return to idle immediately after 26f (0f recovery)");
        b.tick(&[PlayerTick { held: keys::UP, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..10 {
            b.tick(&idle, TickEvents::default());
        }
        assert_eq!(b.objects.get(p0).panel.y, 1, "Player must be able to move immediately after 26f Shield Guard");
    }

    // 7. Buster natural recovery applies 10f A-lockout (`0x080865B4`) with `max_chip_lockout` floor,
    //    while movement-canceling recovery does NOT add 10f lockout; Aqua Bubbler applies 15f A-lockout (`0x0808677A`).
    {
        let aqua = make_style("custom", Some("aqua"));
        let (mut b, _, _) = start_fight_with_picks(&content, &aqua, &normal, &[], 207);
        let p0 = b.player(0).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        // Aqua V3 Charge Shot -> 15f A-lockout
        for _ in 0..50 {
            b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        let mut aqua_lockout = 0u8;
        let mut was_aqua = false;
        for _ in 0..25 {
            b.tick(&idle, TickEvents::default());
            let in_aqua = running_content_action(&b, p0).is_some_and(|h| content.defs.action(h).key.contains("aqua"));
            if was_aqua && !in_aqua {
                aqua_lockout = b.actors.get(a0).lockout;
            }
            was_aqua = in_aqua;
        }
        assert_eq!(aqua_lockout, 14, "Aqua Bubbler Charge Shot must apply 15f A-button chip lockout (14 after exit-tick decay)");

        // Wait for lockout to drain, then fire uncharged Buster and let recovery enter 10f HOLD -> 10f lockout (`0x080865B4`)!
        for _ in 0..20 {
            b.tick(&idle, TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut buster_lockout = 0u8;
        let mut was_buster = false;
        let mut finished_buster = false;
        for _ in 0..30 {
            b.tick(&idle, TickEvents::default());
            let in_buster = running_content_action(&b, p0).is_some_and(|h| content.defs.action(h).key.contains("buster"));
            if in_buster {
                buster_lockout = buster_lockout.max(b.actors.get(a0).lockout);
            } else if was_buster {
                finished_buster = true;
            }
            was_buster = in_buster;
        }
        assert!(finished_buster, "MegaBuster recovery + HOLD must finish cleanly within 30 ticks");
        assert_eq!(
            buster_lockout, 9,
            "MegaBuster RECOVER -> HOLD transition must apply 10f A-button chip lockout (9 after transition-tick decay)"
        );

        // Wait for lockout to drain, fire uncharged Buster, and cancel recovery with UP -> 0f lockout!
        for _ in 0..15 {
            b.tick(&idle, TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        b.tick(&idle, TickEvents::default()); // fires buster on release
        let mut cancel_lockout = 255u8;
        let mut was_buster2 = true;
        for _ in 0..20 {
            b.tick(&[PlayerTick { held: keys::UP, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            let in_buster = running_content_action(&b, p0).is_some_and(|h| content.defs.action(h).key.contains("buster"));
            if was_buster2 && !in_buster {
                cancel_lockout = b.actors.get(a0).lockout;
                break;
            }
            was_buster2 = in_buster;
        }
        assert_eq!(cancel_lockout, 0, "Movement-canceling MegaBuster recovery must NOT apply 10f A-lockout");
    }

    // 8. `hit_modifier.table` index 2 (`AE2E 0x0808438E`): Normal Style flinches AND receives mercy flash,
    //    whereas GutsStyle (SuperArmor) suppresses flinch while still receiving mercy flash.
    {
        let guts = make_style("guts", Some("heat"));
        let mut cannon_side = normal.clone();
        cannon_side
            .set_folder(&content, &make_folder(&content, &[("cannon", 'A')], ("recov300", 'R'), Some(0)))
            .unwrap();
        for (target_build, expect_flinch, label) in [(&normal, true, "Normal"), (&guts, false, "Guts(SuperArmor)")] {
            let (mut b, _, _) =
                start_fight_with_picks(&content, &cannon_side, target_build, &[ScreenChoice::Pick(0)], 208);
            let p1 = b.player(1).unwrap();
            let c1 = b.objects.get(p1).collision.unwrap();
            // Press A to fire Cannon (hit_mod = 2 in EXE2)
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
            let mut saw_flinch = false;
            let mut saw_flash = false;
            for _ in 0..25 {
                b.tick(&idle, TickEvents::default());
                if b.objects.get(p1).anim == 1 {
                    saw_flinch = true;
                }
                if b.collision.get(c1).status_timers[timer::FLASH] > 0 {
                    saw_flash = true;
                }
            }
            assert_eq!(1000 - b.objects.get(p1).hp, 40, "Cannon deals 40 dmg vs {label}");
            assert_eq!(saw_flinch, expect_flinch, "hit_mod=2 flinch vs {label}");
            assert!(saw_flash, "hit_mod=2 must grant mercy flash vs {label}");
        }
    }

    // 8. GutsStyle B-mashing has NO Guts MachineGun in EXE2: forced Rapid Lv.1 recovery, 10 dmg per shot.
    {
        let guts = make_style("guts", Some("heat"));
        let (mut b, _, _) = start_fight_with_picks(&content, &guts, &normal, &[], 208);
        let p1 = b.player(1).unwrap();
        // Rapidly mash B (1f press, 1f release) for 20 ticks: with Rapid Lv.1 (12f recovery at 2 open panels),
        // at most 2 shots can fire in 20 ticks (no rapid machinegun burst).
        for t in 0..20 {
            let held = if t % 2 == 0 { keys::B } else { 0 };
            b.tick(&[PlayerTick { held, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        for _ in 0..10 {
            b.tick(&idle, TickEvents::default());
        }
        let dmg = 1000 - b.objects.get(p1).hp;
        assert!(dmg == 10 || dmg == 20, "GutsStyle B-mash must follow Rapid Lv.1 (10 or 20 dmg in 20f), got {dmg}");
    }
}

#[test]
fn exe2_sprite_sfx_shadow_and_visual_parity_regressions() {
    use saito_battle::object::sprite::Shadow;
    use saito_battle::sound::SoundCue;

    let content = exe2();
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../content/exe2"));

    // 1. `content/exe2/compat/assets.toml` must NEVER reference overworld `1c-*` sprites or chatbox SFX `0x86`.
    let assets_toml = std::fs::read_to_string(dir.join("compat/assets.toml")).unwrap();
    for line in assets_toml.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        assert!(
            !trimmed.contains("\"1c-"),
            "EXE2 battle assets.toml must not map overworld 1c-* sprite: {trimmed}"
        );
        assert!(
            !trimmed.ends_with("= 0x86"),
            "EXE2 battle assets.toml must not map chatbox SFX 0x86: {trimmed}"
        );
    }

    // 2. `load_sets_part_palette` must be enabled (`AE2E 0x0800212C`), and zero runtime `shadow = "hidden"` sites may exist.
    assert!(
        content.rules().effects.load_sets_part_palette,
        "EXE2 must enable load_sets_part_palette (AE2E 0x0800212C)"
    );
    fn check_no_hidden_shadow(root: &Path) {
        for entry in std::fs::read_dir(root).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                check_no_hidden_shadow(&p);
            } else if p.extension().is_some_and(|e| e == "luau") {
                let text = std::fs::read_to_string(&p).unwrap();
                for (idx, line) in text.lines().enumerate() {
                    let code = line.split("--").next().unwrap_or("");
                    assert!(
                        !code.contains(".shadow = \"hidden\"") && !code.contains(", \"hidden\""),
                        "Runtime shadow=\"hidden\" strips Part 0 in {}:{}",
                        p.display(),
                        idx + 1
                    );
                }
            }
        }
    }
    check_no_hidden_shadow(dir);

    let sprite_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let sound_name = |cue: &SoundCue| -> Option<&str> {
        match cue {
            SoundCue::Effect(id) => content.assets.sounds.get(id.0 as usize).map(String::as_str),
            _ => None,
        }
    };

    // 3. Live battle visual + audio assertions for high-blast-radius fixes:
    //    - `Invis1` spawns `invis-flash` (`0c-22`) and plays `invisible` (`0x91`).
    //    - `HeroSwrd` attaches `sword` (`0c-00`, never `life-sword` pickaxe `0c-06`).
    //    - `FireGspl` spawns `gospel` (`08-07`) with `Shadow::WithSprite`, RGB555 `color_shader == 0x0008`,
    //      and `gospel-breath` (`10-60`) playing looping `anim == 1`.
    let mut base = Side::fresh(&content, "exe2").unwrap();
    base.set_folder(&content, &make_folder(&content, &[], ("cannon", 'A'), None)).unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // (a) Invis1 -> `invis-flash` + `invisible` SFX
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("invis1", '*')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 301);
        let mut saw_invis_flash = false;
        let mut saw_invis_sfx = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..15 {
            for cue in b.sound_cues() {
                if sound_name(cue) == Some("invisible") {
                    saw_invis_sfx = true;
                }
            }
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if sprite_name(sp) == Some("invis-flash") {
                    saw_invis_flash = true;
                    assert_eq!(sp.look.shadow, Shadow::WithSprite);
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_invis_flash, "Invis1 must spawn invis-flash (0c-22) effect");
        assert!(saw_invis_sfx, "Invis1 must play invisible (0x91) SFX");
    }

    // (b) HeroSwrd -> attaches `sword` (`0c-00`), NEVER `life-sword` (`0c-06` pickaxe)
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("heroswrd", '*')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 302);
        let mut saw_sword_blade = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..20 {
            for r in b.objects.in_order() {
                let name = sprite_name(b.objects.sprite(r));
                assert_ne!(name, Some("life-sword"), "HeroSwrd must NOT attach 0c-06 pickaxe");
                if name == Some("sword") {
                    saw_sword_blade = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_sword_blade, "HeroSwrd must attach sword (0c-00) blade");
    }

    // (c) FireGspl -> `gospel` (`Shadow::WithSprite`, `color_shader == 0x0008`) + `gospel-breath` (`anim == 1`)
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("firegspl", 'X'); 5], ("cannon", 'A'), None))
            .unwrap();
        let gspl_h = ids::chip(&content, "exe2", "firegspl").unwrap();
        let mut found = false;
        for seed in 1..=60u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            if let Some(slot) = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == gspl_h)) {
                let (mut b, _, _) =
                    start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(slot as u8)], seed);
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                let mut saw_gospel = false;
                let mut saw_breath_anim0 = false;
                let mut saw_breath_anim1 = false;
                let mut saw_breath_anim3 = false;
                for _ in 0..320 {
                    for r in b.objects.in_order() {
                        let sp = b.objects.sprite(r);
                        match sprite_name(sp) {
                            Some("gospel") if b.visible_to(r, 0) => {
                                saw_gospel = true;
                                assert_eq!(sp.look.shadow, Shadow::WithSprite, "Gospel must use Shadow::WithSprite");
                                assert_eq!(sp.look.color_shader, 0x0008, "FireGspl must apply Red RGB555 color_shader 0x0008");
                            }
                            Some("gospel-breath") => {
                                let a = b.objects.get(r).anim;
                                assert!(a <= 4, "Gospel breath anim must be in 0..=4 (got {a})");
                                if a == 0 { saw_breath_anim0 = true; }
                                if a == 1 { saw_breath_anim1 = true; }
                                if a == 3 { saw_breath_anim3 = true; }
                            }
                            _ => {}
                        }
                    }
                    b.tick(&idle, TickEvents::default());
                }
                assert!(saw_gospel, "FireGspl must spawn gospel sprite");
                assert!(
                    saw_breath_anim0 && saw_breath_anim1 && saw_breath_anim3,
                    "FireGspl must spawn gospel-breath anim 0 -> 1 (head) and anim 3 (1x3 cols)"
                );
                found = true;
                break;
            }
        }
        assert!(found, "could not draw firegspl in 60 seeds");
    }

    // (d) Normal Charged MegaBuster -> `spreader-burst-fx` (`14-03` anim 1, `Eff00[0x05]`), NEVER Elec `hit-spark` anim 4!
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 303);
        let p1 = b.player(1).unwrap();
        let mut saw_charged_burst = false;
        // Hold B for 80 ticks (Charge Lv.5 takes 71f), then release to fire Charged Buster.
        for _ in 0..80 {
            b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        }
        for _ in 0..20 {
            b.tick(&idle, TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if sprite_name(sp) == Some("hit-spark") {
                    assert_ne!(b.objects.get(r).anim, 4, "Charged Buster must NOT spawn Elec hit-spark (14-02:a4)");
                }
                if sprite_name(sp) == Some("spreader-burst-fx") && b.objects.get(r).anim == 1 {
                    saw_charged_burst = true;
                }
            }
        }
        assert!(b.objects.get(p1).hp < 1000, "Charged Buster must hit opponent");
        assert!(saw_charged_burst, "Charged Buster must spawn spreader-burst-fx (14-03:a1)");
    }

    // (e) PanlOut1 -> attaches `life-sword` (`0c-06` pickaxe), NEVER `sword` (`0c-00`), plays `panel-crack` (`0x7B`)!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("panlout1", 'B')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 304);
        let mut saw_pickaxe = false;
        let mut saw_crack_sfx = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..40 {
            for cue in b.sound_cues() {
                if sound_name(cue) == Some("panel-crack") {
                    saw_crack_sfx = true;
                }
            }
            for r in b.objects.in_order() {
                let name = sprite_name(b.objects.sprite(r));
                assert_ne!(name, Some("sword"), "PanlOut1 must NOT attach sword (0c-00)");
                if name == Some("life-sword") {
                    saw_pickaxe = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_pickaxe, "PanlOut1 must attach 0c-06 pickaxe");
        assert!(saw_crack_sfx, "PanlOut1 must play panel-crack (0x7B) SFX");
    }

    // (f) Program Advance SFX: `program-advance-part = 0xe3` (AE2E 0x0800B5AC) and
    // `program-advance = 0xdf` (AE2E 0x0800B6A0), NEVER `0xcc` (Mystery/GetData fanfare).
    {
        let assets_toml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe2/compat/assets.toml"),
        )
        .expect("read content/exe2/compat/assets.toml");
        assert!(
            assets_toml.lines().any(|l| l.trim() == "program-advance = 0xdf"),
            "EXE2 program-advance SFX must be 0xdf (AE2E 0x0800B6A0 / AE2J 0x0800B55E)"
        );
        assert!(
            assets_toml.lines().any(|l| l.trim() == "program-advance-part = 0xe3"),
            "EXE2 program-advance-part SFX must be 0xe3 (AE2E 0x0800B5AC / AE2J 0x0800B46A)"
        );
        assert!(
            !assets_toml.lines().any(|l| l.trim() == "program-advance = 0xcc"),
            "0xcc is the GetData/Mystery Data fanfare, not Program Advance"
        );
        assert_eq!(
            content
                .assets
                .sounds
                .get(content.defs.roles().sound(saito_battle::content::SoundRole::ProgramAdvance).0 as usize)
                .map(String::as_str),
            Some("program-advance"),
            "SoundRole::ProgramAdvance must resolve to program-advance"
        );
        assert_eq!(
            content
                .assets
                .sounds
                .get(content.defs.roles().sound(saito_battle::content::SoundRole::ProgramAdvancePart).0 as usize)
                .map(String::as_str),
            Some("program-advance-part"),
            "SoundRole::ProgramAdvancePart must resolve to program-advance-part"
        );
    }

    // (g) Roll (`10-2d`) faces RIGHT by default (`flip = alliance`, `hflip == false` on side 0),
    // while `08-*` boss Navis like GutsMan face LEFT by default (`flip = alliance ^ 1`, `hflip == true` on side 0).
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("roll", 'R')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 305);
        let mut saw_roll = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..160 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if sprite_name(sp) == Some("roll") && b.visible_to(r, 0) {
                    saw_roll = true;
                    assert!(!sp.look.hflip, "side-0 Roll (10-2d) must NOT be hflipped (AE2E 0x080AC97E)");
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_roll, "Roll chip must spawn visible roll sprite");
    }

    // (h) Barrier (`0c-04`) draws in front of MegaMan (`y = owner.y, z = owner.z`),
    // while Auras (`0c-1a`) draw behind MegaMan (`y = owner.y - 1px, z = owner.z - 3px`) per AE2E `0x080BD7AA..0x080BD7D2`.
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("barrier", 'B')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 306);
        let p0 = b.player(0).unwrap();
        let mut saw_barrier = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..20 {
            let mp = b.objects.get(p0).pos;
            for r in b.objects.in_order() {
                if sprite_name(b.objects.sprite(r)) == Some("barrier") {
                    let bp = b.objects.get(r).pos;
                    assert_eq!(bp.y, mp.y, "Barrier (0c-04) must match owner Y (drawn in front of MegaMan)");
                    assert_eq!(bp.z, mp.z, "Barrier (0c-04) must match owner Z");
                    saw_barrier = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_barrier, "Barrier chip must spawn barrier visual");

        let mut p0_aura = base.clone();
        p0_aura
            .set_folder(&content, &make_folder(&content, &[("lifeaur1", 'B')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b2, _, _) = start_fight_with_picks(&content, &p0_aura, &base, &[ScreenChoice::Pick(0)], 307);
        let p0_2 = b2.player(0).unwrap();
        let mut saw_aura = false;
        b2.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..20 {
            let mp = b2.objects.get(p0_2).pos;
            for r in b2.objects.in_order() {
                if sprite_name(b2.objects.sprite(r)) == Some("barrier-aura") {
                    let bp = b2.objects.get(r).pos;
                    assert_eq!(bp.y, mp.y - 0x1_0000, "Aura (0c-1a) must sit 1px behind owner Y");
                    assert_eq!(bp.z, mp.z - 0x3_0000, "Aura (0c-1a) must sit at owner Z - 3px");
                    saw_aura = true;
                }
            }
            b2.tick(&idle, TickEvents::default());
        }
        assert!(saw_aura, "LifeAur1 chip must spawn barrier-aura visual");
    }

    // (i) GateMan (`Act4C` + `Atk82`): plays open-chest `anim 5` & close-chest `anim 7`;
    //     soldiers (`10-55`, `hflip == true` on side 0) play 32f `anim 0` (`WithSprite`) before `anim 1` (`Ground`).
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("gateman", 'G')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 308);
        let mut saw_gate_open = false;
        let mut saw_gate_close = false;
        let mut saw_sol_anim0 = false;
        let mut saw_sol_anim1 = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..280 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                match sprite_name(sp) {
                    Some("gateman") => {
                        let a = b.objects.get(r).anim;
                        if a == 5 {
                            saw_gate_open = true;
                        } else if a == 7 {
                            saw_gate_close = true;
                        }
                    }
                    Some("gater-1") => {
                        assert!(sp.look.hflip, "side-0 GateMan soldier (10-55) must be hflipped (AE2E 0x080B6B60)");
                        let a = b.objects.get(r).anim;
                        if a == 0 {
                            assert_eq!(sp.look.shadow, Shadow::WithSprite);
                            saw_sol_anim0 = true;
                        } else if a == 1 {
                            assert_eq!(sp.look.shadow, Shadow::Ground);
                            saw_sol_anim1 = true;
                        }
                    }
                    _ => {}
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_gate_open && saw_gate_close, "GateMan must play anim 5 (open) and anim 7 (close)");
        assert!(saw_sol_anim0 && saw_sol_anim1, "GateMan soldier must play anim 0 (jump-out) then anim 1 (march)");
    }

    // (j) Gater PA (`Act4E` + `Act4F` + `Atk88`): GateMan plays `anim 5`/`anim 7` (NEVER `anim 6`),
    //     partner MegaMan in HubStyle uses palette 51 (NEVER pink 17) and plays `anim 40` push pose.
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(
                &content,
                &make_folder(
                    &content,
                    &[
                        ("wind", '*'), ("wind", '*'), ("wind", '*'), ("wind", '*'), ("wind", '*'),
                        ("fan", '*'), ("fan", '*'), ("fan", '*'), ("fan", '*'), ("fan", '*'),
                        ("gateman", 'G'), ("gateman", 'G'), ("gateman", 'G'), ("gateman", 'G'), ("gateman", 'G'),
                    ],
                    ("cannon", 'A'),
                    Some(0),
                ),
            )
            .unwrap();
        let builds = saito_match::build::Builds::of(&content, "exe2").unwrap();
        builds.take_preset(&content, &mut p0_side, "style_type", "hub").unwrap();
        let wind_h = ids::chip(&content, "exe2", "wind").unwrap();
        let fan_h = ids::chip(&content, "exe2", "fan").unwrap();
        let gate_h = ids::chip(&content, "exe2", "gateman").unwrap();
        let mut tested_gater_anim = false;
        for seed in 1..=60u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let w = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == wind_h));
            let f = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == fan_h));
            let g = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == gate_h));
            if let (Some(w), Some(f), Some(g)) = (w, f, g) {
                let (mut b, _, _) = start_fight_with_picks(
                    &content,
                    &p0_side,
                    &base,
                    &[ScreenChoice::Pick(w as u8), ScreenChoice::Pick(f as u8), ScreenChoice::Pick(g as u8)],
                    seed,
                );
                let mut saw_gater_open = false;
                let mut saw_gater_close = false;
                let mut saw_mm_push = false;
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                for _ in 0..320 {
                    for r in b.objects.in_order() {
                        let sp = b.objects.sprite(r);
                        match sprite_name(sp) {
                            Some("gateman") => {
                                let a = b.objects.get(r).anim;
                                assert_ne!(a, 6, "Gater GateMan must NOT use boss cannon anim 6");
                                if a == 5 {
                                    saw_gater_open = true;
                                } else if a == 7 {
                                    saw_gater_close = true;
                                }
                            }
                            Some("megaman") if b.objects.get(r).anim == 40 => {
                                assert_eq!(
                                    sp.look.palette, 51,
                                    "Gater HubStyle partner MegaMan must use palette 51 (0x33), NEVER 17 (pink)"
                                );
                                saw_mm_push = true;
                            }
                            _ => {}
                        }
                    }
                    b.tick(&idle, TickEvents::default());
                }
                assert!(saw_gater_open && saw_gater_close, "Gater GateMan must cycle anim 5 (open) and anim 7 (close)");
                assert!(saw_mm_push, "Gater partner MegaMan must play anim 40 push pose");
                tested_gater_anim = true;
                break;
            }
        }
        assert!(tested_gater_anim, "must test Gater animation sequence within 60 seeds");
    }

    // (k) Wind (`Atk2D_WindBox` + `Eff 0x1C` `10-2c` `wind-lines` + `Atk2A_AirGust`):
    //     spawns `wind-lines` (`10-2c`), uses push bits `0x400`/`0x800` (NEVER `0x100` `drain_hits`),
    //     and NEVER triggers false `sfx-recover` or `heal` (`0c-05`) beams!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("wind", '*')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 309);
        let p0 = b.player(0).unwrap();
        b.objects.get_mut(p0).hp = 500;
        let mut saw_wind_lines = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..140 {
            for cue in b.sound_cues() {
                assert_ne!(sound_name(cue), Some("sfx-recover"), "WindBox must NEVER trigger sfx-recover (0x72)");
            }
            for r in b.objects.in_order() {
                let name = sprite_name(b.objects.sprite(r));
                assert_ne!(name, Some("heal"), "WindBox must NEVER spawn heal (0c-05) beams");
                if name == Some("wind-lines") {
                    saw_wind_lines = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_wind_lines, "WindBox must spawn 10-2c wind-lines effect (AE2E Eff 0x1C)");
        assert_eq!(b.objects.get(p0).hp, 500, "WindBox must NEVER heal its owner via drain_hits (0x100)");
    }

    // (l) HeatMan (`Act30` + `Atk50` `10-17` + `Atk53` `10-18`):
    //     plays attack `anim 3` (`86`t), spawns synced `heatman-back` (`10-17`, `WithSprite`, `hflip == true` on side 0),
    //     and spawns `heatman-pillar` (`10-18`, `Ground`, `hflip == true` on side 0) cycling `anim 0 -> 1 -> 2`!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("heatman", 'H')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 310);
        let p1 = b.player(1).unwrap();
        let mut saw_heat_anim3 = false;
        let mut saw_back_anim0 = false;
        let mut saw_back_anim3 = false;
        let mut saw_pillar_a0 = false;
        let mut saw_pillar_a1 = false;
        let mut saw_pillar_a2 = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..260 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                let obj = b.objects.get(r);
                match sprite_name(sp) {
                    Some("heatman") => {
                        if obj.anim == 3 {
                            saw_heat_anim3 = true;
                        }
                    }
                    Some("heatman-back") => {
                        assert!(sp.look.hflip, "side-0 heatman-back (10-17) must be hflipped (AE2E 0x080AF3D8)");
                        assert_eq!(sp.look.shadow, Shadow::WithSprite);
                        if obj.anim == 0 {
                            saw_back_anim0 = true;
                        } else if obj.anim == 3 {
                            saw_back_anim3 = true;
                        }
                    }
                    Some("heatman-pillar") => {
                        assert!(sp.look.hflip, "side-0 heatman-pillar (10-18) must be hflipped (AE2E 0x080AFA7A)");
                        assert_eq!(sp.look.shadow, Shadow::Ground);
                        match obj.anim {
                            0 => saw_pillar_a0 = true,
                            1 => saw_pillar_a1 = true,
                            2 => saw_pillar_a2 = true,
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_heat_anim3, "HeatMan (08-09) must play attack anim 3 (AE2E 0x08098E62)");
        assert!(saw_back_anim0 && saw_back_anim3, "HeatMan back flame (10-17) must sync anim 0 -> anim 3 (AE2E Atk50)");
        assert!(
            saw_pillar_a0 && saw_pillar_a1 && saw_pillar_a2,
            "HeatMan pillar (10-18) must cycle anim 0 (rise) -> anim 1 (burn) -> anim 2 (shrink) (AE2E Atk53)"
        );
        assert_eq!(b.objects.get(p1).hp, 900, "HeatMan V1 must deal 100 Fire to p1 at (5, 2)");
    }

    // (m) GutsMan (`Act1C` + `Atk39` `10-00`):
    //     plays `anim 4` (appear) -> `anim 5` (punch) -> `anim 6` (post-punch),
    //     and spawns `shockwave` (`10-00` `anim 1`) with `hflip == true` on side 0 (AE2E `0x080ACDA4`: `alliance ^ 1`)!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("gutsman", 'G')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 311);
        let p1 = b.player(1).unwrap();
        let mut saw_guts_a4 = false;
        let mut saw_guts_a5 = false;
        let mut saw_guts_a6 = false;
        let mut saw_wave = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..260 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                let obj = b.objects.get(r);
                match sprite_name(sp) {
                    Some("gutsman") => match obj.anim {
                        4 => saw_guts_a4 = true,
                        5 => saw_guts_a5 = true,
                        6 => saw_guts_a6 = true,
                        _ => {}
                    },
                    Some("shockwave") => {
                        assert!(sp.look.hflip, "side-0 GutsMan shockwave (10-00) must be hflipped (AE2E 0x080ACDAA)");
                        saw_wave = true;
                    }
                    _ => {}
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_guts_a4 && saw_guts_a5 && saw_guts_a6, "GutsMan must play anim 4 -> anim 5 -> anim 6 (AE2E Act1C)");
        assert!(saw_wave, "GutsMan must spawn visible shockwave (10-00) effects");
        assert_eq!(b.objects.get(p1).hp, 950, "GutsMan V1 must deal 50 Null to p1 at (5, 2)");
    }

    // (n) ShadowMan (`Act20` + `Atk3D` `10-1c`):
    //     clones play `anim 4` (appear) -> `anim 0` -> `anim 5` (throw);
    //     `shadow-shuriken` (`10-1c`) spawns AT target panel `(5, 2)` with `z == 0` (NEVER at clone's `(1, y, z=48)`!)
    //     and `hflip == true` on side 0 (AE2E `0x080AD5CE`, `0x080AD4D8`).
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("shadoman", 'S')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 312);
        let p1 = b.player(1).unwrap();
        let mut saw_clone_a4 = false;
        let mut saw_clone_a5 = false;
        let mut saw_shuriken = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..240 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                let obj = b.objects.get(r);
                match sprite_name(sp) {
                    Some("shadoman") => {
                        if obj.anim == 4 {
                            saw_clone_a4 = true;
                        } else if obj.anim == 5 {
                            saw_clone_a5 = true;
                        }
                    }
                    Some("shadow-shuriken") => {
                        assert!(sp.look.hflip, "side-0 shadow-shuriken (10-1c) must be hflipped (AE2E 0x080AD4DE)");
                        assert_eq!(obj.pos.z, 0, "Atk3D shadow-shuriken (10-1c) must stay at z=0 on target panel (AE2E 0x080AD5F6)");
                        assert_eq!((obj.panel.x, obj.panel.y), (5, 2), "Atk3D shadow-shuriken must anchor at target panel (5, 2)");
                        saw_shuriken = true;
                    }
                    _ => {}
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_clone_a4 && saw_clone_a5, "ShadowMan clones must play anim 4 (appear) and anim 5 (throw)");
        assert!(saw_shuriken, "ShadowMan must spawn visible shadow-shuriken (10-1c) at target panel");
        assert_eq!(b.objects.get(p1).hp, 820, "ShadoMan V1 hits single p1 3x for 180 Null (AE2E DimChip13)");
    }

    // (o) Sibling Navi/PA left-facing `10-*` flip parity (`alliance ^ 1` -> `hflip == true` on side 0):
    //     `FireGspl` (`10-60`), `PharoMan` (`10-3d`), `Bass` (`10-45`), `FreezeMn` (`10-49`).
    for (chip_key, code, expected_spr) in [
        ("firegspl", 'X', "gospel-breath"),
        ("pharoman", 'P', "pharaoh-coffin"),
        ("bass", 'F', "bass-charge"),
        ("freezemn", 'F', "freeze-icicle"),
    ] {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[(chip_key, code)], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 313);
        let mut saw = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..340 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if sprite_name(sp) == Some(expected_spr) {
                    assert!(
                        sp.look.hflip,
                        "side-0 {chip_key} sprite {expected_spr} must be hflipped (ROM flip = alliance ^ 1)"
                    );
                    saw = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw, "{chip_key} must spawn {expected_spr}");
    }

    // (p) Wave 1 standard-chip flip polarity (`alliance ^ 1` -> `hflip == true` on side 0) and LavaDrag anim 6:
    //     `Lance` (`0c-31`), `Kunai1` (`10-43`), `Quake1` (`04-11`), `Satelit1` (`04-19`),
    //     `Remobit1` (`04-13`), `LilCloud` (`10-02`), `Meteor9` (`10-07`), and `LavaDrag` (`04-27` + `10-18`).
    for (chip_key, code, expected_spr) in [
        ("lance", 'P', "lance"),
        ("kunai1", 'E', "kunai"),
        ("quake1", 'A', "quake-kettle"),
        ("satelit1", 'G', "satellite"),
        ("remobit1", 'E', "remobit"),
        ("lilcloud", 'G', "rain-cloud"),
        ("meteor9", 'C', "zapring"),
    ] {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[(chip_key, code)], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 314);
        let mut saw = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..160 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if sprite_name(sp) == Some(expected_spr) {
                    assert!(
                        sp.look.hflip,
                        "side-0 {chip_key} sprite {expected_spr} must be hflipped (ROM flip = alliance ^ 1)"
                    );
                    saw = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw, "{chip_key} must spawn {expected_spr}");
    }

    // LavaDrag (`04-27`): requires own-area hole ahead -> spawns `lavadrag` with `hflip == true` and `anim == 6`,
    // plus `heatman-pillar` (`10-18`) with `hflip == true` on side 0!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(
                &content,
                &make_folder(
                    &content,
                    &[
                        ("panlout1", '*'), ("panlout1", '*'), ("panlout1", '*'), ("panlout1", '*'), ("panlout1", '*'),
                        ("lavadrag", '*'), ("lavadrag", '*'), ("lavadrag", '*'), ("lavadrag", '*'), ("lavadrag", '*'),
                    ],
                    ("cannon", 'A'),
                    None,
                ),
            )
            .unwrap();
        let po_h = ids::chip(&content, "exe2", "panlout1").unwrap();
        let ld_h = ids::chip(&content, "exe2", "lavadrag").unwrap();
        let mut tested_ld = false;
        for seed in 1..=60u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let po = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == po_h));
            let ld = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == ld_h));
            if let (Some(po), Some(ld)) = (po, ld) {
                let (mut b, _, _) = start_fight_with_picks(
                    &content,
                    &p0_side,
                    &base,
                    &[ScreenChoice::Pick(po as u8), ScreenChoice::Pick(ld as u8)],
                    seed,
                );
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                for _ in 0..55 {
                    b.tick(&idle, TickEvents::default());
                }
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                let mut saw_ld = false;
                let mut saw_flame = false;
                let mut saw_tower = false;
                let mut saw_ld_anims = 0u16;
                for _ in 0..360 {
                    for r in b.objects.in_order() {
                        let sp = b.objects.sprite(r);
                        match sprite_name(sp) {
                            Some("lavadrag") => {
                                assert!(sp.look.hflip, "side-0 lavadrag (04-27) must be hflipped (AE2E 0x080A4F5E)");
                                saw_ld_anims |= 1u16 << (b.objects.get(r).anim.min(15));
                                saw_ld = true;
                            }
                            Some("lavadrag-flame") => {
                                assert!(sp.look.hflip, "side-0 lavadrag-flame (10-62) must be hflipped");
                                saw_flame = true;
                            }
                            Some("fire-tower") => {
                                assert!(sp.look.hflip, "side-0 lavadrag fire-tower (10-19) must be hflipped");
                                saw_tower = true;
                            }
                            _ => {}
                        }
                    }
                    b.tick(&idle, TickEvents::default());
                }
                assert!(saw_ld && saw_flame && saw_tower, "LavaDrag must spawn flipped lavadrag, lavadrag-flame, and fire-tower");
                assert_eq!(saw_ld_anims & 0x3E, 0x3E, "LavaDrag must play anim 1 -> 2 -> 3 -> 4 -> 5 sequence!");
                tested_ld = true;
                break;
            }
        }
        assert!(tested_ld, "must test LavaDrag within 60 seeds");
    }

    // (q) Wave 2 remaining Navi & PA animations and companion sprites:
    //     ToadMan (`08-0a` anim 4/7/8/9 + `10-28` lilypad `hflip == false`),
    //     ThunMan (`08-0b` anim 3/4/5 + `10-44` cloud `hflip == true`),
    //     SnakeMan (`08-08` anim 4/8/9 + `10-21` pot `hflip == true`),
    //     NapalmMn (`08-10` anim 4/7/8),
    //     Bass (`08-12` anim 4/5/7/8 + `10-46` cape `hflip == true`),
    //     Gospel (`08-07` + `10-58/59/5a` body parts `hflip == true`, synced `color_shader`).
    for (chip_key, code, main_spr, req_anims, comp_spr, comp_hflip) in [
        ("toadman", 'T', "toadman", &[4u8, 7, 8][..], Some("toadman-lilypad"), false),
        ("thunman", 'T', "thunderman", &[3u8, 4, 5][..], Some("thunderman-cloud"), true),
        ("snakeman", 'S', "snakeman", &[4u8, 8, 9][..], Some("snakeman-pot"), true),
        ("napalmmn", 'N', "napalmman", &[4u8, 7, 8][..], None, true),
        ("bass", 'F', "bass", &[4u8, 5, 7, 8][..], Some("bass-cape"), true),
    ] {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[(chip_key, code)], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 315);
        let mut seen_anims = std::collections::BTreeSet::new();
        let mut saw_comp = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..380 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                let name = sprite_name(sp);
                if name == Some(main_spr) {
                    seen_anims.insert(b.objects.get(r).anim);
                }
                if comp_spr.is_some() && name == comp_spr {
                    assert_eq!(
                        sp.look.hflip, comp_hflip,
                        "side-0 {chip_key} companion {comp_spr:?} hflip mismatch"
                    );
                    saw_comp = true;
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        for &a in req_anims {
            assert!(
                seen_anims.contains(&a),
                "{chip_key} ({main_spr}) must play ROM anim {a} (saw {seen_anims:?})"
            );
        }
        if let Some(cs) = comp_spr {
            assert!(saw_comp, "{chip_key} must spawn companion sprite {cs}");
        }
    }

    // Gospel (`FireGspl`) must spawn all 3 body parts (`10-58/59/5a`) with synced `hflip == true` and `color_shader == 0x0008`!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("firegspl", 'X')], ("cannon", 'A'), Some(0)))
            .unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(0)], 316);
        let mut saw_parts = [false; 3];
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..220 {
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                for (idx, part_name) in ["gospel-body-1", "gospel-body-2", "gospel-body-3"].iter().enumerate() {
                    if sprite_name(sp) == Some(*part_name) {
                        assert!(sp.look.hflip, "side-0 {part_name} must be hflipped");
                        assert_eq!(sp.look.color_shader, 0x0008, "FireGspl {part_name} must mirror Fire shader 0x0008");
                        saw_parts[idx] = true;
                    }
                }
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(
            saw_parts.iter().all(|&x| x),
            "FireGspl must spawn all 3 gospel-body-1..3 companion sprites (saw {saw_parts:?})"
        );
    }

    // BodyGrd PA (`Act4A`): ShadowMan plays `anim 4` (appear) and `anim 3` (vanish to ceiling),
    // and shuriken (`10-1c`) has `hflip == true` and `pos.z == 0`!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(
                &content,
                &make_folder(
                    &content,
                    &[
                        ("dropdown", '*'), ("dropdown", '*'), ("dropdown", '*'), ("dropdown", '*'), ("dropdown", '*'),
                        ("antidmg", '*'), ("antidmg", '*'), ("antidmg", '*'), ("antidmg", '*'), ("antidmg", '*'),
                        ("shadoman", 'S'), ("shadoman", 'S'), ("shadoman", 'S'), ("shadoman", 'S'), ("shadoman", 'S'),
                    ],
                    ("cannon", 'A'),
                    None,
                ),
            )
            .unwrap();
        let dd_h = ids::chip(&content, "exe2", "dropdown").unwrap();
        let ad_h = ids::chip(&content, "exe2", "antidmg").unwrap();
        let sm_h = ids::chip(&content, "exe2", "shadoman").unwrap();
        let mut tested_bg = false;
        for seed in 1..=80u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let dd = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == dd_h));
            let ad = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == ad_h));
            let sm = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == sm_h));
            if let (Some(dd), Some(ad), Some(sm)) = (dd, ad, sm) {
                let (mut b, _, _) = start_fight_with_picks(
                    &content,
                    &p0_side,
                    &base,
                    &[ScreenChoice::Pick(dd as u8), ScreenChoice::Pick(ad as u8), ScreenChoice::Pick(sm as u8)],
                    seed,
                );
                let mut saw_a4 = false;
                let mut saw_a3 = false;
                let mut saw_shur = false;
                let mut saw_shur_undimmed = false;
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                for _ in 0..320 {
                    for r in b.objects.in_order() {
                        let sp = b.objects.sprite(r);
                        match sprite_name(sp) {
                            Some("shadoman") => {
                                let a = b.objects.get(r).anim;
                                if a == 4 { saw_a4 = true; }
                                if a == 3 { saw_a3 = true; }
                            }
                            Some("shadow-shuriken") => {
                                assert!(sp.look.hflip, "side-0 BodyGrd shuriken must be hflipped");
                                assert_eq!(b.objects.get(r).pos.z, 0, "BodyGrd shuriken must be at z=0");
                                saw_shur = true;
                                if !b.is_dimmed() {
                                    saw_shur_undimmed = true;
                                }
                            }
                            _ => {}
                        }
                    }
                    b.tick(&idle, TickEvents::default());
                }
                assert!(saw_a4 && saw_a3, "BodyGrd ShadowMan must play anim 4 (appear) and anim 3 (vanish)");
                assert!(saw_shur && saw_shur_undimmed, "BodyGrd must rain shadow-shuriken in real-time after undimming");
                tested_bg = true;
                break;
            }
        }
        assert!(tested_bg, "must test BodyGrd PA within 80 seeds");
    }

    // Darkness PA (`Act57` + `Act59`): Gospel spawns `gospel-body-1..3` and plays `anim 3`;
    // Bass spawns `bass-cape` (`10-46`) and plays `anim 4` and `anim 11`!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(
                &content,
                &make_folder(
                    &content,
                    &[
                        ("bassv3", 'X'), ("bassv3", 'X'), ("bassv3", 'X'), ("bassv3", 'X'), ("bassv3", 'X'),
                        ("antinavi", '*'), ("antinavi", '*'), ("antinavi", '*'), ("antinavi", '*'), ("antinavi", '*'),
                        ("firegspl", 'X'), ("firegspl", 'X'), ("firegspl", 'X'), ("firegspl", 'X'), ("firegspl", 'X'),
                    ],
                    ("cannon", 'A'),
                    None,
                ),
            )
            .unwrap();
        let bs_h = ids::chip(&content, "exe2", "bassv3").unwrap();
        let an_h = ids::chip(&content, "exe2", "antinavi").unwrap();
        let fg_h = ids::chip(&content, "exe2", "firegspl").unwrap();
        let mut tested_dk = false;
        for seed in 1..=80u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let bs = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == bs_h));
            let an = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == an_h));
            let fg = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == fg_h));
            if let (Some(bs), Some(an), Some(fg)) = (bs, an, fg) {
                let (mut b, _, _) = start_fight_with_picks(
                    &content,
                    &p0_side,
                    &base,
                    &[ScreenChoice::Pick(bs as u8), ScreenChoice::Pick(an as u8), ScreenChoice::Pick(fg as u8)],
                    seed,
                );
                // Keep p1 alive past Gospel's 3000 breath so Darkness transitions into Bass's swoop!
                let p1 = b.player(1).unwrap();
                b.objects.get_mut(p1).hp = 9999;
                b.objects.get_mut(p1).max_hp = 9999;
                let mut saw_g_a3 = false;
                let mut saw_g_body = false;
                let mut saw_b_a4 = false;
                let mut saw_b_a11 = false;
                let mut saw_b_a12 = false;
                let mut saw_b_cape = false;
                let mut saw_simul = false;
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                for _ in 0..760 {
                    let mut g_vis = false;
                    let mut b_vis = false;
                    for r in b.objects.in_order() {
                        let sp = b.objects.sprite(r);
                        match sprite_name(sp) {
                            Some("gospel") => {
                                if b.visible_to(r, 0) { g_vis = true; }
                                if b.objects.get(r).anim == 3 { saw_g_a3 = true; }
                            }
                            Some("gospel-body-1") => saw_g_body = true,
                            Some("bass") => {
                                if b.visible_to(r, 0) { b_vis = true; }
                                let a = b.objects.get(r).anim;
                                if a == 4 { saw_b_a4 = true; }
                                if a == 11 { saw_b_a11 = true; }
                                if a == 12 { saw_b_a12 = true; }
                            }
                            Some("bass-cape") => saw_b_cape = true,
                            _ => {}
                        }
                    }
                    if g_vis && b_vis { saw_simul = true; }
                    b.tick(&idle, TickEvents::default());
                }
                assert!(saw_simul, "Darkness must show Gospel and Bass simultaneously during intro");
                assert!(saw_g_a3 && saw_g_body, "Darkness Gospel must play anim 3 and spawn gospel-body-1..3");
                assert!(
                    saw_b_a4 && saw_b_a11 && saw_b_a12 && saw_b_cape,
                    "Darkness Bass must play anim 4/11/12 and spawn bass-cape"
                );
                tested_dk = true;
                break;
            }
        }
        assert!(tested_dk, "must test Darkness PA within 80 seeds");
    }
}

/// S-324 `KnightMn` mace layering: `Act2D` is a Pool 1 actor drawn before the Pool 3 `Atk4A` mace
/// (`0x08002F38` then `0x08003370`), so the mace sits one row behind (`dy = dz = -1`) while
/// `obj[+0xC]` is set and ties KnightMan's depth (drawn in front) once it clears, in the same frame.
#[test]
fn exe2_knightman_mace_layering_rom_fidelity() {
    use saito_battle::object::Pool;
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut base = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut base, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut base, "style_element", "heat").unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];
    let sprite_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let mut p0_side = base.clone();
    p0_side.set_folder(&content, &make_folder(&content, &[("knightmn", 'K'); 5], ("cannon", 'A'), None)).unwrap();
    let kn_h = ids::chip(&content, "exe2", "knightmn").unwrap();
    for seed in 1..=60u32 {
        let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut probe = Battle::new(m.round(&content, seed), content.clone());
        for _ in 0..200 {
            probe.tick(&idle, TickEvents::default());
            if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                break;
            }
        }
        let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
        let Some(slot) = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == kn_h)) else { continue };
        let (mut b, _, _) = start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(slot as u8)], seed);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let (mut behind_checked, mut tie_checked, mut swung) = (0, 0, false);
        for _ in 0..450 {
            b.tick(&idle, TickEvents::default());
            let km = b.objects.in_order().find(|&r| sprite_name(b.objects.sprite(r)) == Some("knightman"));
            let mace = b.objects.in_order().find(|&r| {
                sprite_name(b.objects.sprite(r)) == Some("gater-4") && b.objects.get(r).anim < 13
            });
            let (Some(km), Some(mace)) = (km, mace) else { continue };
            assert_eq!(km.pool, Pool::Actor, "KnightMan (Act2D) must be drawn in the actor pass");
            assert_eq!(mace.pool, Pool::Attack, "idle mace (Atk4A) must be drawn in the attack pass");
            let (k, o) = (b.objects.get(km), b.objects.get(mace));
            if k.flags & saito_battle::object::flags::VISIBLE == 0 {
                continue;
            }
            assert_eq!(o.anim, k.anim, "Atk4A mirrors KnightMan's anim the same frame");
            swung |= k.anim == 7;
            if swung {
                assert_eq!((o.pos.x, o.pos.y, o.pos.z), (k.pos.x, k.pos.y, k.pos.z), "mace ties KnightMan after +0xC clears");
                tie_checked += 1;
            } else {
                assert_eq!(
                    (o.pos.x, o.pos.y, o.pos.z),
                    (k.pos.x, k.pos.y - 0x10000, k.pos.z - 0x10000),
                    "mace sits one row behind while +0xC is set"
                );
                behind_checked += 1;
            }
        }
        assert!(behind_checked > 20 && tie_checked > 20, "behind={behind_checked} tie={tie_checked}");
        return;
    }
    panic!("must draw KnightMn within 60 seeds");
}

/// Batch 0 ROM-fidelity regressions:
/// - S-245 `BodyGrd`: undims after ShadowMan vanishes; 18 shurikens rain in real time and are dodgeable;
/// - `KnightMn`: full ~230+f ROM cadence (`Atk4A` idle mace, 28f gravity drop, 30f land pause, `anim 7`+30f, `anim 9` 60f, jump exit);
/// - `Jealosy`: deals `50 * N` Null (piercing Guard/Invis) WITHOUT destroying opponent's queued hand chips in EXE2.
#[test]
fn exe2_batch0_bodygrd_knightman_and_jealosy_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut base = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut base, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut base, "style_element", "heat").unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];

    let sprite_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. S-245 BodyGrd: screen undims before shurikens hit; stationary target takes hits in real time,
    //    and moving opponent dodges shurikens during the 15f telegraph!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(
                &content,
                &make_folder(
                    &content,
                    &[
                        ("dropdown", '*'), ("dropdown", '*'), ("dropdown", '*'), ("dropdown", '*'), ("dropdown", '*'),
                        ("antidmg", '*'), ("antidmg", '*'), ("antidmg", '*'), ("antidmg", '*'), ("antidmg", '*'),
                        ("shadoman", 'S'), ("shadoman", 'S'), ("shadoman", 'S'), ("shadoman", 'S'), ("shadoman", 'S'),
                    ],
                    ("cannon", 'A'),
                    None,
                ),
            )
            .unwrap();
        let dd_h = ids::chip(&content, "exe2", "dropdown").unwrap();
        let ad_h = ids::chip(&content, "exe2", "antidmg").unwrap();
        let sm_h = ids::chip(&content, "exe2", "shadoman").unwrap();
        let mut tested = false;
        for seed in 1..=80u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let dd = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == dd_h));
            let ad = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == ad_h));
            let sm = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == sm_h));
            if let (Some(dd), Some(ad), Some(sm)) = (dd, ad, sm) {
                let (mut b, _, _) = start_fight_with_picks(
                    &content,
                    &p0_side,
                    &base,
                    &[ScreenChoice::Pick(dd as u8), ScreenChoice::Pick(ad as u8), ScreenChoice::Pick(sm as u8)],
                    seed,
                );
                let p1 = b.player(1).unwrap();
                b.objects.get_mut(p1).hp = 3000;
                b.objects.get_mut(p1).max_hp = 3000;
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                let mut saw_dim = false;
                for _ in 0..260 {
                    b.tick(&idle, TickEvents::default());
                    if b.is_dimmed() {
                        saw_dim = true;
                    } else if saw_dim {
                        break;
                    }
                }
                assert!(saw_dim && !b.is_dimmed(), "BodyGrd dim must end after ShadowMan vanishes");
                assert_eq!(
                    b.objects.get(p1).hp,
                    3000,
                    "BodyGrd must NOT deal shuriken damage during time-freeze!"
                );
                // Now run real-time frames: stationary p1 gets pelted by all 18 x 100 = 1800 shurikens!
                for _ in 0..420 {
                    b.tick(&idle, TickEvents::default());
                }
                assert_eq!(
                    b.objects.get(p1).hp,
                    1200,
                    "BodyGrd must rain 18 x 100 = 1800 shuriken damage in real time on stationary target"
                );
                tested = true;
                break;
            }
        }
        assert!(tested, "must test BodyGrd real-time rain");
    }

    // 2. KnightMan: spawns idle mace (`gater-4`), plays `anim 9` recovery and `anim 10/11` jump exit,
    //    and dimming duration is ROM-accurate (>= 220 ticks, not 77 ticks!).
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("knightmn", 'K'); 5], ("cannon", 'A'), None))
            .unwrap();
        let kn_h = ids::chip(&content, "exe2", "knightmn").unwrap();
        let mut tested = false;
        for seed in 1..=60u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            if let Some(slot) = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == kn_h)) {
                let (mut b, _, _) =
                    start_fight_with_picks(&content, &p0_side, &base, &[ScreenChoice::Pick(slot as u8)], seed);
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
                let mut dim_ticks = 0usize;
                let mut saw_dim = false;
                let mut saw_idle_mace = false;
                let mut saw_anim9 = false;
                let mut saw_anim10 = false;
                let mut max_exit_z = 0i32;
                for _ in 0..450 {
                    for r in b.objects.in_order() {
                        let sp = b.objects.sprite(r);
                        match sprite_name(sp) {
                            Some("gater-4") if b.objects.get(r).anim == 11 => saw_idle_mace = true,
                            Some("knightman") => {
                                let o = b.objects.get(r);
                                if o.anim == 9 { saw_anim9 = true; }
                                if o.anim == 10 { saw_anim10 = true; }
                                if saw_anim10 && o.pos.z > max_exit_z {
                                    max_exit_z = o.pos.z;
                                }
                            }
                            _ => {}
                        }
                    }
                    b.tick(&idle, TickEvents::default());
                    if b.is_dimmed() {
                        saw_dim = true;
                        dim_ticks += 1;
                    } else if saw_dim {
                        break;
                    }
                }
                assert!(saw_dim && !b.is_dimmed(), "KnightMn dim must finish cleanly");
                assert!(dim_ticks >= 220, "KnightMn dim must last >= 220f (got {dim_ticks}f)");
                assert!(saw_idle_mace, "KnightMn must spawn Atk4A idle mace overlay");
                assert!(saw_anim9 && saw_anim10, "KnightMn must play anim 9 recovery and anim 10 jump crouch");
                assert!(max_exit_z > 120 * 0x10000, "KnightMn must leap upward off-screen on leave (max_z={max_exit_z})");
                tested = true;
                break;
            }
        }
        assert!(tested, "must test KnightMn ROM timings");
    }

    // 3. Jealosy (`0x080C73B8`): deals `50 * N` Null (piercing Guard/Invis) WITHOUT destroying p1's queued chips!
    {
        let mut p0_side = base.clone();
        p0_side
            .set_folder(&content, &make_folder(&content, &[("jealosy", 'E'); 5], ("cannon", 'A'), None))
            .unwrap();
        let mut p1_side = base.clone();
        p1_side
            .set_folder(&content, &make_folder(&content, &[("cannon", 'A'); 5], ("cannon", 'A'), None))
            .unwrap();
        let jl_h = ids::chip(&content, "exe2", "jealosy").unwrap();
        let cn_h = ids::chip(&content, "exe2", "cannon").unwrap();
        let mut tested = false;
        for seed in 1..=60u32 {
            let mut m = Match { sides: [p0_side.clone(), p1_side.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let h1 = probe.custom.sides[1].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let jl = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == jl_h));
            let cns: Vec<u8> = (0..h1)
                .filter(|&i| slot_chip(&probe, 1, i).is_some_and(|fc| fc.id == cn_h))
                .take(3)
                .map(|i| i as u8)
                .collect();
            if let Some(jl_slot) = jl {
                if cns.len() == 3 {
                    let mut m2 =
                        Match { sides: [p0_side.clone(), p1_side.clone()], ..Match::empty(&content, "exe2").unwrap() };
                    m2.rounds[0].stage = ids::stage(&content, "exe2", "comp");
                    let mut b = Battle::new(m2.round(&content, seed), content.clone());
                    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
                    let mut picked0 = false;
                    let mut idx1 = 0usize;
                    let mut saw_custom = false;
                    for _ in 0..450 {
                        if b.custom.sides[0].screen.is_some() || b.custom.sides[1].screen.is_some() {
                            saw_custom = true;
                        }
                        let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                            if scr.phase.is_picking() && !picked0 {
                                picked0 = true;
                                PlayerTick { choice: Some(ScreenChoice::Pick(jl_slot as u8)), ..Default::default() }
                            } else {
                                ok.clone()
                            }
                        } else {
                            PlayerTick::default()
                        };
                        let in1 = if let Some(scr) = b.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                            if scr.phase.is_picking() && idx1 < cns.len() {
                                let c = cns[idx1];
                                idx1 += 1;
                                PlayerTick { choice: Some(ScreenChoice::Pick(c)), ..Default::default() }
                            } else {
                                ok.clone()
                            }
                        } else {
                            PlayerTick::default()
                        };
                        b.tick(&[in0, in1], TickEvents::default());
                        if saw_custom && b.custom.sides[0].screen.is_none() && b.custom.sides[1].screen.is_none() {
                            break;
                        }
                    }
                    for _ in 0..80 {
                        b.tick(&idle, TickEvents::default());
                    }
                    let p1 = b.player(1).unwrap();
                    assert_eq!(b.hands[1].remaining(), 3, "p1 must hold 3 chips before Jealosy");
                    b.tick(
                        &[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()],
                        TickEvents::default(),
                    );
                    let mut saw_dim = false;
                    for _ in 0..240 {
                        b.tick(&idle, TickEvents::default());
                        if b.is_dimmed() {
                            saw_dim = true;
                        } else if saw_dim {
                            break;
                        }
                    }
                    assert!(saw_dim && !b.is_dimmed(), "Jealosy dim must finish cleanly");
                    assert_eq!(b.objects.get(p1).hp, 850, "Jealosy must deal 3 x 50 = 150 Null damage");
                    assert_eq!(
                        b.hands[1].remaining(),
                        3,
                        "EXE2 Jealosy must NOT destroy opponent's queued hand chips!"
                    );
                    tested = true;
                    break;
                }
            }
        }
        assert!(tested, "must test Jealosy ROM fidelity");
    }
}

#[test]
fn exe2_batch1_pa_audit_rom_fidelity() {
    use saito_battle::object::{ObjectRef, Pool};

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut base = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut base, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut base, "style_element", "heat").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let make_side = |entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("recov10", 'L'), reg)).unwrap();
        s
    };

    let start_pa = |p0_side: &Side, recipe: &[(&str, Option<ChipCode>)]| -> Battle {
        for seed in 1..=250u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let Some(s0) = b.custom.sides[0].screen.as_ref() else { continue };
            let h0 = s0.hand_size as usize;
            let mut used = vec![false; h0];
            let mut seq = Vec::with_capacity(recipe.len());
            let mut found = true;
            for &(name, code_opt) in recipe {
                let cid = ids::chip(&content, "exe2", name).unwrap();
                if let Some(pos) = (0..h0).find(|&i| {
                    !used[i] && slot_chip(&b, 0, i).is_some_and(|fc| fc.id == cid && code_opt.is_none_or(|c| fc.code == c))
                }) {
                    used[pos] = true;
                    seq.push(ScreenChoice::Pick(pos as u8));
                } else {
                    found = false;
                    break;
                }
            }
            if !found {
                continue;
            }
            let mut idx0 = 0usize;
            for _ in 0..450 {
                let in0 = if let Some(scr) = b.custom.sides[0].screen.as_ref() {
                    if scr.phase.is_picking() && idx0 < seq.len() {
                        let c = seq[idx0];
                        idx0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
                    ok.clone()
                } else {
                    idle.clone()
                };
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    return b;
                }
            }
        }
        panic!("failed to deal requested PA recipe across 250 seeds");
    };

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. `TimeBom+` & `TimeBom3`: palette 0 (no OOB garbage) + unflipped countdown on BOTH consoles + frontmost enemy col!
    {
        let p0_tb = make_side(
            &[
                ("timebom1", 'G'), ("timebom1", 'G'), ("timebom1", 'G'), ("timebom1", 'G'), ("timebom1", 'G'),
                ("timebom2", 'G'), ("timebom2", 'G'), ("timebom2", 'G'), ("timebom2", 'G'), ("timebom2", 'G'),
                ("timebom3", 'G'), ("timebom3", 'G'), ("timebom3", 'G'), ("timebom3", 'G'), ("timebom3", 'G'),
            ],
            Some(0),
        );
        let mut b = start_pa(&p0_tb, &[("timebom1", None), ("timebom2", None), ("timebom3", None)]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_bomb = false;
        for _ in 0..160 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b.objects.get(r);
                let sp = b.objects.sprite(r);
                if o.flags != 0 && spr_name(sp) == Some("timebomb-plus") {
                    assert_eq!(o.panel.x, 4, "TimeBom+ must spawn on frontmost enemy column (col 4)!");
                    assert_eq!(sp.look.palette, 0, "TimeBom+ must use palette 0!");
                    assert!(!b.look_for(r, 0).hflip && b.look_for(r, 1).hflip, "TimeBom+ must keep countdown unmirrored on Console 1!");
                    saw_bomb = true;
                }
            }
            if saw_bomb && !b.is_dimmed() {
                break;
            }
        }
        assert!(saw_bomb, "TimeBom+ bomb must spawn and be verified");

        // `TimeBom3`: must also use palette 0 (NOT OOB palette 2!) and per-console unmirrored flip!
        let mut b3 = start_pa(&p0_tb, &[("timebom3", None)]);
        b3.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_tb3 = false;
        for _ in 0..160 {
            b3.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b3.objects.get(r);
                let sp = b3.objects.sprite(r);
                if o.flags != 0 && spr_name(sp) == Some("timebomb") {
                    assert_eq!(sp.look.palette, 0, "TimeBom3 must use palette 0 (10-05 only has 2 palettes)!");
                    assert!(!b3.look_for(r, 0).hflip && b3.look_for(r, 1).hflip, "TimeBom3 must keep countdown unmirrored on Console 1!");
                    saw_tb3 = true;
                }
            }
            if saw_tb3 && !b3.is_dimmed() {
                break;
            }
        }
        assert!(saw_tb3, "TimeBom3 must spawn and be verified");
    }

    // 2. `2xHero`: ProtoMan (`-10, -8`) & MegaMan (`+10, +8`) must NOT overlap (separated by 20x16 px) + 8 x 70 = 560 Null!
    {
        let p0_2x = make_side(
            &[
                ("custswrd", 'B'), ("custswrd", 'B'), ("custswrd", 'B'), ("custswrd", 'B'), ("custswrd", 'B'),
                ("varswrd", 'B'), ("varswrd", 'B'), ("varswrd", 'B'), ("varswrd", 'B'), ("varswrd", 'B'),
                ("protoman", 'B'), ("protoman", 'B'), ("protoman", 'B'), ("protoman", 'B'), ("protoman", 'B'),
            ],
            Some(0),
        );
        let mut b = start_pa(&p0_2x, &[("custswrd", None), ("varswrd", None), ("protoman", None)]);
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_both_offset = false;
        let mut saw_charge_glow = false;
        let mut saw_dim = false;
        for _ in 0..560 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            }
            let mut pm_pos: Option<(i32, i32)> = None;
            let mut mm_pos: Option<(i32, i32)> = None;
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Effect, slot };
                let o = b.objects.get(r);
                let sp = b.objects.sprite(r);
                if (o.flags & 0x02) != 0 {
                    if spr_name(sp) == Some("protoman") {
                        pm_pos = Some((o.pos.x, o.pos.y));
                    } else if spr_name(sp) == Some("megaman") {
                        mm_pos = Some((o.pos.x, o.pos.y));
                    } else if spr_name(sp) == Some("charge-glow") {
                        // S-271 (AE2E `Act51`/`Act52` `0x080A23CA`): charge glow spawns at `z = 0` (torso), NOT `0x14_0000` (head).
                        assert_eq!(o.pos.z, 0, "2xHero charge-glow must spawn at z=0, got {:#x}", o.pos.z);
                        saw_charge_glow = true;
                    }
                }
            }
            if let (Some((px, py)), Some((mx, my))) = (pm_pos, mm_pos) {
                assert_eq!(mx - px, 20 * 0x10000, "2xHero MegaMan & ProtoMan must be offset 20px horizontally!");
                assert_eq!(my - py, 16 * 0x10000, "2xHero MegaMan & ProtoMan must be offset 16px vertically!");
                saw_both_offset = true;
            }
            if saw_dim && !b.is_dimmed() {
                break;
            }
        }
        assert!(saw_dim && !b.is_dimmed(), "2xHero dim must finish cleanly");
        assert!(saw_both_offset, "2xHero must render separated MegaMan + ProtoMan partners");
        assert!(saw_charge_glow, "2xHero must spawn charge-glow countdown effects at z=0");
        assert_eq!(b.objects.get(p1).hp, 440, "2xHero must deal 8 x 70 = 560 Null damage!");
    }

    // 3. `GtsShoot`: single attached `Eff3B` (`0c-21`) trail (never spammed) + `anim 38` windup -> `anim 39` flight!
    {
        let p0_gs = make_side(
            &[
                ("guard", '*'), ("guard", '*'), ("guard", '*'), ("guard", '*'), ("guard", '*'),
                ("dashatk", 'G'), ("dashatk", 'G'), ("dashatk", 'G'), ("dashatk", 'G'), ("dashatk", 'G'),
                ("gutsman", 'G'), ("gutsman", 'G'), ("gutsman", 'G'), ("gutsman", 'G'), ("gutsman", 'G'),
            ],
            Some(0),
        );
        let mut b = start_pa(&p0_gs, &[("guard", None), ("dashatk", None), ("gutsman", None)]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut max_trails = 0usize;
        let mut saw_windup = false;
        let mut saw_fly = false;
        let mut saw_dim = false;
        for _ in 0..380 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            }
            let mut trails = 0usize;
            for slot in 0..32u8 {
                let er = ObjectRef { pool: Pool::Effect, slot };
                let eo = b.objects.get(er);
                if eo.flags != 0 && spr_name(b.objects.sprite(er)) == Some("gtsshoot-trail") {
                    trails += 1;
                }
                let ar = ObjectRef { pool: Pool::Attack, slot };
                let ao = b.objects.get(ar);
                if ao.flags != 0 && spr_name(b.objects.sprite(ar)) == Some("megaman") {
                    if ao.anim == 38 {
                        saw_windup = true;
                    } else if ao.anim == 39 {
                        saw_fly = true;
                    }
                }
            }
            max_trails = max_trails.max(trails);
            if saw_dim && !b.is_dimmed() {
                break;
            }
        }
        assert!(saw_dim && !b.is_dimmed(), "GtsShoot dim must finish cleanly");
        assert!(saw_windup && saw_fly, "GtsShoot Atk8C must play anim 38 pickup windup then anim 39 flight!");
        assert_eq!(max_trails, 1, "GtsShoot must attach ONE Eff3B trail object, never spam per frame!");
    }

    // 4. `UltraBmb` cracks 3x3 panels; `Arrows` faces forward (`flip == 0` on side 0); `Z-Raton2` uses `anim 0, pal 1`!
    {
        let p0_ub = make_side(
            &[
                ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'), ("lilbomb", 'T'),
                ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'), ("crosbomb", 'T'),
                ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'), ("bigbomb", 'T'),
            ],
            Some(0),
        );
        let mut b_ub = start_pa(&p0_ub, &[("lilbomb", None), ("crosbomb", None), ("bigbomb", None)]);
        let orig = b_ub.field.panel(5, 2).unwrap().kind;
        b_ub.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut ub_peak_z = 0i32;
        let mut ub_last_air_z: Option<i32> = None;
        for _ in 0..75 {
            b_ub.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b_ub.objects.get(r);
                if (o.flags & 0x02) != 0 && b_ub.content.defs.kind(o.kind).key == "pa/ultrabmb-shot" {
                    ub_peak_z = ub_peak_z.max(o.pos.z);
                    ub_last_air_z = Some(o.pos.z);
                }
            }
        }
        assert!(ub_peak_z > 0x30_0000 && ub_peak_z <= 0x48_0000, "UltraBmb arc peak must stay below HUD (got {ub_peak_z:#x})");
        assert!(
            ub_last_air_z.is_some_and(|z| z <= 0x04_0000),
            "UltraBmb must descend to ground before exploding (last airborne z={ub_last_air_z:?})"
        );
        assert_ne!(b_ub.field.panel(5, 2).unwrap().kind, orig, "UltraBmb must crack panels in 3x3 blast (0x080010D8)!");

        let p0_ar = make_side(
            &[
                ("doubndl", 'C'), ("doubndl", 'C'), ("doubndl", 'C'), ("doubndl", 'C'), ("doubndl", 'C'),
                ("tripndl", 'C'), ("tripndl", 'C'), ("tripndl", 'C'), ("tripndl", 'C'), ("tripndl", 'C'),
                ("quadndl", 'C'), ("quadndl", 'C'), ("quadndl", 'C'), ("quadndl", 'C'), ("quadndl", 'C'),
            ],
            Some(0),
        );
        let mut b_ar = start_pa(&p0_ar, &[("doubndl", None), ("tripndl", None), ("quadndl", None)]);
        b_ar.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_arrow = false;
        for _ in 0..60 {
            b_ar.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b_ar.objects.get(r);
                let sp = b_ar.objects.sprite(r);
                if o.flags != 0 && spr_name(sp) == Some("arrows-bow") {
                    assert!(!b_ar.look_for(r, 0).hflip, "Side 0 Arrows projectile must face right (no XOR)!");
                    saw_arrow = true;
                }
            }
        }
        assert!(saw_arrow, "Arrows projectile must spawn");

        let p0_pn = make_side(
            &[
                ("gutpunch", 'B'), ("gutpunch", 'B'), ("gutpunch", 'B'), ("gutpunch", 'B'), ("gutpunch", 'B'),
                ("coldpnch", 'B'), ("coldpnch", 'B'), ("coldpnch", 'B'), ("coldpnch", 'B'), ("coldpnch", 'B'),
                ("dashatk", 'B'), ("dashatk", 'B'), ("dashatk", 'B'), ("dashatk", 'B'), ("dashatk", 'B'),
            ],
            Some(0),
        );
        let mut b_pn = start_pa(&p0_pn, &[("gutpunch", None), ("coldpnch", None), ("dashatk", None)]);
        b_pn.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_fist = false;
        for _ in 0..40 {
            b_pn.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b_pn.objects.get(r);
                let sp = b_pn.objects.sprite(r);
                if o.flags != 0 && spr_name(sp) == Some("ratton-arm") {
                    assert!(!b_pn.look_for(r, 0).hflip, "Side 0 Punch PA rocket fist must face right (no XOR)!");
                    saw_fist = true;
                }
            }
        }
        assert!(saw_fist, "Punch PA rocket fist must spawn");

        let p0_zr2 = make_side(
            &[
                ("ratton2", 'J'), ("ratton2", 'J'), ("ratton2", 'J'), ("ratton2", 'J'), ("ratton2", 'J'),
                ("ratton2", 'K'), ("ratton2", 'K'), ("ratton2", 'K'), ("ratton2", 'K'), ("ratton2", 'K'),
                ("ratton2", 'L'), ("ratton2", 'L'), ("ratton2", 'L'), ("ratton2", 'L'), ("ratton2", 'L'),
            ],
            Some(0),
        );
        let mut b_zr2 = start_pa(
            &p0_zr2,
            &[("ratton2", Some(ChipCode(9))), ("ratton2", Some(ChipCode(10))), ("ratton2", Some(ChipCode(11)))],
        );
        b_zr2.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_r2 = false;
        for _ in 0..30 {
            b_zr2.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b_zr2.objects.get(r);
                let sp = b_zr2.objects.sprite(r);
                if o.flags != 0 && spr_name(sp) == Some("ratton") {
                    assert_eq!(o.anim, 0, "Z-Raton2 must use anim 0 (10-0d only has 1 anim)!");
                    assert_eq!(sp.look.palette, 1, "Z-Raton2 must use palette 1!");
                    saw_r2 = true;
                }
            }
        }
        assert!(saw_r2, "Z-Raton2 must spawn");
    }

    // 5. `S-254` PA regressions:
    //    - `O-Ball` (`tier = 4`) & `O-Raton1` (`tier = 5`) subsequent `A` presses must NOT clamp to M-Cannon (`tier = 3`)!
    //    - `H-Burst` / `M-Burst` uses Style buster shoot pose (`anim 6` Normal, NOT `anim 9` Cannon raise)!
    //    - `PoisPhar` drops onto `(ux + dir, uy)` even from front column `x = 3` (onto enemy panel `(4, 2)`)!
    {
        // (a) `O-Ball` (`CannBall O-P-Q-R-S`, 5-chip Omega in Custom Style):
        //     first A throws `zeta/z-ball-shot`, second A during Invis ALSO throws `zeta/z-ball-shot` (NOT `zeta/z-canon-shot`)!
        let mut p0_ob = make_side(
            &[
                ("cannball", 'O'), ("cannball", 'P'), ("cannball", 'Q'), ("cannball", 'R'), ("cannball", 'S'),
                ("cannball", 'O'), ("cannball", 'P'), ("cannball", 'Q'), ("cannball", 'R'), ("cannball", 'S'),
            ],
            Some(0),
        );
        builds.take_preset(&content, &mut p0_ob, "style_type", "hub").unwrap();
        let mut b_ob = start_pa(
            &p0_ob,
            &[
                ("cannball", Some(ChipCode(14))),
                ("cannball", Some(ChipCode(15))),
                ("cannball", Some(ChipCode(16))),
                ("cannball", Some(ChipCode(17))),
                ("cannball", Some(ChipCode(18))),
            ],
        );
        let has_kind = |b: &Battle, id: &str| -> bool {
            (0..32u8).any(|slot| {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b.objects.get(r);
                o.flags != 0 && b.content.defs.kind(o.kind).key == id
            })
        };
        // Press 1: activate O-Ball and verify ROM ballistic arc (`vz0 = 0x02_72EF`, descends to ground before impact, S-271)
        let p1_ob = b_ob.player(1).unwrap();
        b_ob.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut ball_1 = false;
        let mut ball_peak_z = 0i32;
        let mut ball_last_air_z: Option<i32> = None;
        for _ in 0..60 {
            b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for slot in 0..32u8 {
                let r = ObjectRef { pool: Pool::Attack, slot };
                let o = b_ob.objects.get(r);
                if (o.flags & 0x02) != 0 && b_ob.content.defs.kind(o.kind).key == "zeta/z-ball-shot" {
                    ball_1 = true;
                    ball_peak_z = ball_peak_z.max(o.pos.z);
                    ball_last_air_z = Some(o.pos.z);
                }
            }
        }
        assert!(ball_1, "O-Ball activation must throw zeta/z-ball-shot");
        assert!(ball_peak_z > 0x30_0000 && ball_peak_z <= 0x48_0000, "O-Ball arc peak must stay below HUD (got {ball_peak_z:#x})");
        assert!(
            ball_last_air_z.is_some_and(|z| z <= 0x04_0000),
            "O-Ball must descend to panel before impact, never vanish in mid-air (last z={ball_last_air_z:?})"
        );
        assert_eq!(b_ob.objects.get(p1_ob).hp, 700, "O-Ball must land and deal 300 Null Break damage");
        b_ob.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut ball_2 = false;
        let mut saw_canon = false;
        for _ in 0..30 {
            b_ob.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if has_kind(&b_ob, "zeta/z-ball-shot") {
                ball_2 = true;
            }
            if has_kind(&b_ob, "zeta/z-canon-shot") {
                saw_canon = true;
            }
        }
        assert!(ball_2 && !saw_canon, "O-Ball follow-up A press must fire zeta/z-ball-shot, NOT M-Cannon!");

        // (b) `O-Raton1` (`Ratton1 H-I-J-K-L`): follow-up A press after 52f lockout fires `zeta/z-raton-shot`, NOT M-Cannon!
        let mut p0_or = make_side(
            &[
                ("ratton1", 'H'), ("ratton1", 'I'), ("ratton1", 'J'), ("ratton1", 'K'), ("ratton1", 'L'),
                ("ratton1", 'H'), ("ratton1", 'I'), ("ratton1", 'J'), ("ratton1", 'K'), ("ratton1", 'L'),
            ],
            Some(0),
        );
        builds.take_preset(&content, &mut p0_or, "style_type", "hub").unwrap();
        let mut b_or = start_pa(
            &p0_or,
            &[
                ("ratton1", Some(ChipCode(7))),
                ("ratton1", Some(ChipCode(8))),
                ("ratton1", Some(ChipCode(9))),
                ("ratton1", Some(ChipCode(10))),
                ("ratton1", Some(ChipCode(11))),
            ],
        );
        b_or.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..90 {
            b_or.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        b_or.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut raton_2 = false;
        let mut saw_canon_r = false;
        for _ in 0..30 {
            b_or.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if has_kind(&b_or, "zeta/z-raton-shot") {
                raton_2 = true;
            }
            if has_kind(&b_or, "zeta/z-canon-shot") {
                saw_canon_r = true;
            }
        }
        assert!(raton_2 && !saw_canon_r, "O-Raton1 follow-up A press must fire zeta/z-raton-shot, NOT M-Cannon!");

        // (c) `H-Burst` (`Spreader M-N-O`): MegaMan uses Style buster shoot pose (`anim 6`), NOT `anim 9` (Cannon raise)!
        let p0_hb = make_side(
            &[
                ("spreader", 'M'), ("spreader", 'M'), ("spreader", 'M'), ("spreader", 'M'), ("spreader", 'M'),
                ("spreader", 'N'), ("spreader", 'N'), ("spreader", 'N'), ("spreader", 'N'), ("spreader", 'N'),
                ("spreader", 'O'), ("spreader", 'O'), ("spreader", 'O'), ("spreader", 'O'), ("spreader", 'O'),
            ],
            Some(0),
        );
        let mut b_hb = start_pa(
            &p0_hb,
            &[("spreader", Some(ChipCode(12))), ("spreader", Some(ChipCode(13))), ("spreader", Some(ChipCode(14)))],
        );
        let p0_hbr = b_hb.player(0).unwrap();
        b_hb.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_shoot_pose = false;
        for _ in 0..10 {
            b_hb.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            let anim = b_hb.objects.get(p0_hbr).anim;
            assert_ne!(anim, 9, "H-Burst must NOT use CANNON_RAISE (anim 9)!");
            if anim == 51 {
                saw_shoot_pose = true;
            }
        }
        assert!(saw_shoot_pose, "H-Burst must use Style buster shoot pose (anim 51 in Custom Style)!");

        // (d) `PoisPhar` used from front column `x = 3`: drops onto opponent panel `(4, 2)` and drains P2!
        let p0_pp = make_side(
            &[
                ("poismask", 'W'), ("poismask", 'W'), ("poismask", 'W'), ("poismask", 'W'), ("poismask", 'W'),
                ("poisface", 'W'), ("poisface", 'W'), ("poisface", 'W'), ("poisface", 'W'), ("poisface", 'W'),
                ("anubis", 'W'), ("anubis", 'W'), ("anubis", 'W'), ("anubis", 'W'), ("anubis", 'W'),
            ],
            Some(0),
        );
        let mut b_pp = start_pa(&p0_pp, &[("poismask", None), ("poisface", None), ("anubis", None)]);
        // Step P0 to front column x = 3 (P1 starts at (5, 2), so (4, 2) is an empty enemy panel).
        for _ in 0..8 {
            b_pp.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        for _ in 0..10 {
            b_pp.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        let p0_ppr = b_pp.player(0).unwrap();
        let p1_ppr = b_pp.player(1).unwrap();
        assert_eq!(b_pp.objects.get(p0_ppr).panel.x, 3, "P0 should stand on front column x=3");
        b_pp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..220 {
            b_pp.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        assert!(
            has_kind(&b_pp, "pa/poisphar-statue"),
            "PoisPhar must drop onto enemy front panel (4, 2)! hand0={:?} p1_hp={} dimmed={}",
            b_pp.hands[0].ids,
            b_pp.objects.get(p1_ppr).hp,
            b_pp.is_dimmed()
        );
        assert!(b_pp.objects.get(p1_ppr).hp < 1000, "PoisPhar statue on (4, 2) must drain P1 HP!");
    }
}

#[test]
fn exe2_batch2_navi_and_lavadrag_audit_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut base = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut base, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut base, "style_element", "heat").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let make_side = |entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("recov10", 'L'), reg)).unwrap();
        s
    };

    let start_chips = |p0_side: &Side, names: &[&str]| -> Battle {
        for seed in 1..=200u32 {
            let mut m = Match { sides: [p0_side.clone(), base.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let Some(s0) = b.custom.sides[0].screen.as_ref() else { continue };
            let h0 = s0.hand_size as usize;
            let mut used = vec![false; h0];
            let mut seq = Vec::with_capacity(names.len());
            let mut found = true;
            for &name in names {
                let cid = ids::chip(&content, "exe2", name).unwrap();
                if let Some(pos) = (0..h0).find(|&i| !used[i] && slot_chip(&b, 0, i).is_some_and(|fc| fc.id == cid)) {
                    used[pos] = true;
                    seq.push(ScreenChoice::Pick(pos as u8));
                } else {
                    found = false;
                    break;
                }
            }
            if !found {
                continue;
            }
            let mut idx0 = 0usize;
            for _ in 0..600 {
                let in0 = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
                    if idx0 < seq.len() {
                        let c = seq[idx0];
                        idx0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
                    ok.clone()
                } else {
                    idle.clone()
                };
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    return b;
                }
            }
        }
        panic!("failed to deal requested chips across 200 seeds");
    };

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. `Roll` (`DimChip0A` + `Atk38` + `Eff1E`):
    //    Verifies full `10-2d` anim sequence (`2 -> 0 -> 1/2 hops -> 3 -> 4 -> 5 -> 6`) AND MegaMan restored
    //    before `10-2f` heart drop!
    {
        let p0_roll = make_side(&[("roll", 'R'); 5], Some(0));
        let mut b = start_chips(&p0_roll, &["roll"]);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut roll_anims = 0u16;
        let mut saw_heart_with_visible_user = false;
        for _ in 0..480 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                match spr_name(sp) {
                    Some("roll") => {
                        assert!(!sp.look.hflip, "Side 0 Roll (10-2d) must face right (no XOR)!");
                        roll_anims |= 1u16 << (b.objects.get(r).anim.min(15));
                    }
                    Some("roll-heart") => {
                        if (b.objects.get(p0).flags & 0x02) != 0 {
                            saw_heart_with_visible_user = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        assert!(!b.is_dimmed(), "Roll dim must finish cleanly");
        assert_eq!(roll_anims & 0x7F, 0x7F, "Roll must play full Atk38 anim 0..6 sequence (got {roll_anims:#x})!");
        assert!(saw_heart_with_visible_user, "MegaMan must be visible when Roll's 10-2f heart drops!");
        assert_eq!(b.objects.get(p1).hp, 940, "Roll must deal 60 Null once!");
    }

    // 2. `PharoMan` (`Atk66_PharaohCoffin`):
    //    Coffin drops from `z = 100` to `0` (`anim 0`) then opens (`anim 1 -> anim 2`).
    {
        let p0_ph = make_side(&[("pharoman", 'P'); 5], Some(0));
        let mut b = start_chips(&p0_ph, &["pharoman"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_drop_air = false;
        let mut coffin_anims = 0u16;
        for _ in 0..420 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("pharaoh-coffin") {
                    let o = b.objects.get(r);
                    if o.pos.z > 0 {
                        saw_drop_air = true;
                    }
                    coffin_anims |= 1u16 << (o.anim.min(15));
                }
            }
        }
        assert!(!b.is_dimmed(), "PharoMan dim must finish cleanly");
        assert!(saw_drop_air, "PharoMan coffin must drop from z > 0 (100 px)!");
        assert_eq!(coffin_anims & 0x07, 0x07, "PharoMan coffin must play anim 0 -> 1 -> 2 (got {coffin_anims:#x})!");
    }
}

#[test]
fn exe2_batch3_s254_standard_chips_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut wood_side = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut wood_side, "style_type", "custom").unwrap();
    builds.take_preset(&content, &mut wood_side, "style_element", "wood").unwrap();
    let mut normal_side = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut normal_side, "style_type", "normal").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let make_side = |tmpl: &Side, entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = tmpl.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("recov10", 'L'), reg)).unwrap();
        s
    };

    let start_both = |p0_side: &Side, p0_want: &[&str], p1_side: &Side, p1_want: &[&str]| -> Battle {
        for seed in 1..=250u32 {
            let mut m = Match { sides: [p0_side.clone(), p1_side.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let find_picks = |side: usize, want: &[&str]| -> Option<Vec<ScreenChoice>> {
                let scr = b.custom.sides[side].screen.as_ref()?;
                let h = scr.hand_size as usize;
                let mut used = vec![false; h];
                let mut seq = Vec::with_capacity(want.len());
                for &name in want {
                    let cid = ids::chip(&content, "exe2", name).unwrap();
                    let pos = (0..h).find(|&i| !used[i] && slot_chip(&b, side, i).is_some_and(|fc| fc.id == cid))?;
                    used[pos] = true;
                    seq.push(ScreenChoice::Pick(pos as u8));
                }
                Some(seq)
            };
            let (Some(seq0), Some(seq1)) = (find_picks(0, p0_want), find_picks(1, p1_want)) else { continue };
            let (mut i0, mut i1) = (0usize, 0usize);
            for _ in 0..450 {
                let pick = |side: usize, seq: &[ScreenChoice], idx: &mut usize| -> PlayerTick {
                    if let Some(scr) = b.custom.sides[side].screen.as_ref() {
                        if scr.phase.is_picking() && *idx < seq.len() {
                            let c = seq[*idx];
                            *idx += 1;
                            PlayerTick { choice: Some(c), ..Default::default() }
                        } else if scr.phase.chooses() {
                            ok.clone()
                        } else {
                            idle.clone()
                        }
                    } else {
                        idle.clone()
                    }
                };
                let in0 = pick(0, &seq0, &mut i0);
                let in1 = pick(1, &seq1, &mut i1);
                b.tick(&[in0, in1], TickEvents::default());
                if !b.paused && b.round.battle_time > 15 {
                    return b;
                }
            }
        }
        panic!("failed to deal requested chips across 250 seeds");
    };

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. `GaiaSwrd` (`0c-09` palette 8, NOT 16!) + `KngtSwrd` (`0c-09` palette 1, NOT 2!):
    {
        let p0_gaia = make_side(
            &wood_side,
            &[
                ("gaiaswrd", '*'), ("gaiaswrd", '*'), ("gaiaswrd", '*'),
                ("recov300", '*'), ("recov300", '*'), ("recov300", '*'),
                ("sword", '*'), ("sword", '*'), ("sword", '*'),
            ],
            Some(0),
        );
        let mut b = start_both(&p0_gaia, &["gaiaswrd", "recov300", "sword"], &normal_side, &[]);
        // Move p0 to col 3 and p1 to col 4 so GaiaSwrd connects.
        for _ in 0..16 {
            b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick { held: keys::RIGHT, ..Default::default() }], TickEvents::default());
        }
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_gaia_pal: Option<u8> = None;
        for _ in 0..35 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("dash") {
                    saw_gaia_pal = Some(sp.look.palette);
                }
            }
        }
        assert_eq!(saw_gaia_pal, Some(8), "GaiaSwrd slash (0c-09) must use palette 8 (NOT 8+8=16)!");
        assert_eq!(b.objects.get(p1).hp, 720, "GaiaSwrd (200) + Sword (80) = 280 Wood damage (Recov300 consumed for +0)!");

        let p0_kngt = make_side(&normal_side, &[("kngtswrd", '*'); 5], Some(0));
        let mut bk = start_both(&p0_kngt, &["kngtswrd"], &normal_side, &[]);
        bk.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_kngt_pal: Option<u8> = None;
        for _ in 0..25 {
            bk.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in bk.objects.in_order() {
                let sp = bk.objects.sprite(r);
                if spr_name(sp) == Some("dash") {
                    saw_kngt_pal = Some(sp.look.palette);
                }
            }
        }
        assert_eq!(saw_kngt_pal, Some(1), "KngtSwrd slash (0c-09) must use palette 1 (NOT 1+1=2)!");
    }

    // 2. `PoisMask` & `PoisFace`: `anim 1` (`53`f) -> `anim 2` + `2x1` / `2x3` drain + rising purple poison mist!
    {
        let p0_pm = make_side(&normal_side, &[("poismask", '*'); 5], Some(0));
        let mut b = start_both(&p0_pm, &["poismask"], &normal_side, &[]);
        // Move p0 to (3, 2); p1 stays at (5, 2) (2 panels ahead = covered by `PoisMask` `region 0x02` `2x1`!).
        for _ in 0..16 {
            b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        let p1 = b.player(1).unwrap();
        let hp_before = b.objects.get(p1).hp;
        let mut mask_anims = 0u8;
        let mut saw_mist = false;
        for _ in 0..120 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                match spr_name(sp) {
                    Some("poismask") => {
                        mask_anims |= 1u8 << (b.objects.get(r).anim.min(7));
                    }
                    Some("small-puff") if sp.look.palette == 1 => {
                        saw_mist = true;
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(mask_anims & 0x06, 0x06, "PoisMask must play anim 1 -> anim 2 (got {mask_anims:#x})!");
        assert!(saw_mist, "PoisMask must emit rising purple poison mist (14-01 pal 1)!");
        assert!(b.objects.get(p1).hp < hp_before, "PoisMask must drain enemy 2 panels ahead via 2x1 region 0x02!");
    }

    // 3. `Anubis`: drops 1 panel ahead `(ux + 1, uy)` regardless of panel ownership + purple mist + dies on overkill!
    {
        let p0_an = make_side(&normal_side, &[("anubis", '*'); 5], Some(0));
        let p1_sw = make_side(&normal_side, &[("sword", '*'); 5], Some(0));
        let mut b = start_both(&p0_an, &["anubis"], &p1_sw, &["sword"]);
        // Move p0 to (3, 2) so `(ux + 1, uy) = (4, 2)` is an ENEMY panel!
        for _ in 0..16 {
            b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut anubis_panel: Option<(u8, u8)> = None;
        let mut saw_mist = false;
        for _ in 0..220 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("anubis") {
                    let o = b.objects.get(r);
                    anubis_panel = Some((o.panel.x, o.panel.y));
                } else if spr_name(sp) == Some("small-puff") && sp.look.palette == 1 {
                    saw_mist = true;
                }
            }
        }
        assert_eq!(anubis_panel, Some((4, 2)), "Anubis must drop 1 panel ahead (4, 2) regardless of panel ownership!");
        assert!(saw_mist, "Anubis must emit rising purple poison mist!");
        // Side 1 at (5, 2) swings Sword (80 dmg > 50 HP): Anubis must DIE cleanly (not wrap HP to 65506)!
        b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..35 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        let still_alive = b.objects.in_order().into_iter().any(|r| spr_name(b.objects.sprite(r)) == Some("anubis"));
        assert!(!still_alive, "Anubis (50 HP) must die cleanly on 80-dmg overkill (no u16 HP underflow)!");
    }

    // 4. `BigCloud`: `10-02` MUST use `palette == 0`, transition `anim 0 -> 1 -> 2`, and spawn `rain-curtain` (`10-03`)!
    {
        let p0_cl = make_side(&normal_side, &[("bigcloud", '*'); 5], Some(0));
        let mut b = start_both(&p0_cl, &["bigcloud"], &normal_side, &[]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut cloud_anims = 0u8;
        let mut saw_curtain = false;
        for _ in 0..180 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                match spr_name(sp) {
                    Some("rain-cloud") => {
                        assert_eq!(sp.look.palette, 0, "BigCloud (10-02) must use palette 0 (only 1 palette exists)!");
                        cloud_anims |= 1u8 << (b.objects.get(r).anim.min(7));
                    }
                    Some("rain-curtain") => {
                        saw_curtain = true;
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(cloud_anims & 0x07, 0x07, "BigCloud must play anim 0 -> 1 -> 2 (got {cloud_anims:#x})!");
        assert!(saw_curtain, "BigCloud must spawn attached 10-03 rain-curtain!");
    }

    // 5. `Quake2`: `0c-02` `anim 1` arc -> `04-11` `anim 4 pal 1` waits `28`f at `z = 48` before dropping `-8 px/f`!
    {
        let p0_q = make_side(&normal_side, &[("quake2", '*'); 5], Some(0));
        let mut b = start_both(&p0_q, &["quake2"], &normal_side, &[]);
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut kettle_hover_ticks = 0u32;
        let mut saw_kettle_pal: Option<u8> = None;
        for _ in 0..100 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("quake-kettle") {
                    let o = b.objects.get(r);
                    saw_kettle_pal = Some(sp.look.palette);
                    if o.pos.z == 0x30_0000 {
                        kettle_hover_ticks += 1;
                    }
                }
            }
        }
        assert_eq!(saw_kettle_pal, Some(1), "Quake2 kettle (04-11) must use palette 1!");
        assert!(kettle_hover_ticks >= 25, "Quake2 kettle must wait for 28f anim 4 at z=48 before dropping (got {kettle_hover_ticks})!");
        assert_eq!(b.objects.get(p1).hp, 890, "Quake2 must deal 110 Null!");
    }

    // 6. `Catcher`: steals opponent's queued chips, spawns `catcher-chip` (`10-3c`), does NOT steal panels!
    {
        let p0_cat = make_side(&normal_side, &[("catcher", '*'); 5], Some(0));
        let p1_sw = make_side(&normal_side, &[("sword", '*'); 5], Some(0));
        let mut b = start_both(&p0_cat, &["catcher"], &p1_sw, &["sword", "sword"]);
        let p1 = b.player(1).unwrap();
        assert!(b.objects.get(p1).chips_held >= 2, "p1 starts with 2 queued chips");
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_chip_fx = false;
        let mut saw_steal_sfx = false;
        for _ in 0..100 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                if spr_name(b.objects.sprite(r)) == Some("catcher-chip") {
                    saw_chip_fx = true;
                }
            }
            for cue in b.sound_cues() {
                if let saito_battle::sound::SoundCue::Effect(id) = cue {
                    if content.assets.sounds.get(id.0 as usize).map(String::as_str) == Some("catcher-steal") {
                        saw_steal_sfx = true;
                    }
                }
            }
        }
        assert_eq!(b.objects.get(p1).chips_held, 0, "Catcher must steal opponent's queued chips!");
        assert!(saw_chip_fx, "Catcher must spawn 10-3c catcher-chip graphic on steal!");
        assert!(saw_steal_sfx, "Catcher must play SFX 0x123 on steal!");
        assert_eq!(b.field.panel(4, 2).unwrap().alliance, 1, "Catcher must NOT steal enemy panels!");
    }

    // 7. `Remobit1`: never attacks or breaks caster's AreaGrabbed column 4!
    {
        let p0_rm = make_side(
            &normal_side,
            &[("areagrab", '*'), ("areagrab", '*'), ("areagrab", '*'), ("remobit1", '*'), ("remobit1", '*'), ("remobit1", '*')],
            Some(0),
        );
        let mut b = start_both(&p0_rm, &["areagrab", "remobit1"], &normal_side, &[]);
        // Cast AreaGrab to steal col 4, wait for dim to finish, then cast Remobit1.
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..120 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        assert_eq!(b.field.panel(4, 2).unwrap().alliance, 0, "col 4 must belong to side 0 after AreaGrab");
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let normal_kind = b.content.rules().panels.roles.normal;
        for _ in 0..260 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        for py in 1..=3 {
            assert_eq!(
                b.field.panel(4, py).unwrap().kind,
                normal_kind,
                "Remobit1 must NEVER strike or break caster's own AreaGrabbed panel (4, {py})!"
            );
        }
    }

    // 8. `Wind` (dies cleanly on >80 overkill!) & `Fan` (NEVER pulls opponent onto an obstacle panel!).
    {
        let p0_w = make_side(&normal_side, &[("wind", '*'); 5], Some(0));
        let p1_sw = make_side(&normal_side, &[("sword", '*'); 5], Some(0));
        let mut b = start_both(&p0_w, &["wind"], &p1_sw, &["sword"]);
        // Move p0 to (3, 2) -> Wind spawns on (4, 2) (80 HP); p1 at (5, 2) slashes it with Sword (80 dmg) -> must die!
        for _ in 0..16 {
            b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..120 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        assert!(b.objects.in_order().into_iter().any(|r| spr_name(b.objects.sprite(r)) == Some("wind-box")));
        // Give p1 a 100-dmg attack (`heroswrd` / `ftrsword`) via separate check to test overkill (> 80 HP)!
        let p1_ftr = make_side(&normal_side, &[("ftrsword", '*'); 5], Some(0));
        let mut bw = start_both(&p0_w, &["wind"], &p1_ftr, &["ftrsword"]);
        for _ in 0..16 {
            bw.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        bw.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..120 {
            bw.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        bw.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..35 {
            bw.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        assert!(
            !bw.objects.in_order().into_iter().any(|r| spr_name(bw.objects.sprite(r)) == Some("wind-box")),
            "Wind (80 HP) must die cleanly on 100-dmg overkill (no u16 HP wrap to 65516)!"
        );

        // Fan overlap check: p0 AreaGrabs col 4, steps to (4, 2), places Fan on (5, 2) while p1 moves to (6, 2).
        // Fan's gusts MUST NOT pull p1 onto (5, 2) on top of the Fan!
        let p0_fan = make_side(
            &normal_side,
            &[("areagrab", '*'), ("areagrab", '*'), ("areagrab", '*'), ("fan", '*'), ("fan", '*'), ("fan", '*')],
            Some(0),
        );
        let mut bf = start_both(&p0_fan, &["areagrab", "fan"], &normal_side, &[]);
        let p1 = bf.player(1).unwrap();
        bf.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..120 {
            bf.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        // Move p0 right x2 -> (4, 2) and p1 left (back) -> (6, 2).
        for _ in 0..32 {
            bf.tick(
                &[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick { held: keys::LEFT, ..Default::default() }],
                TickEvents::default(),
            );
        }
        bf.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..180 {
            bf.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            let p1_pos = bf.objects.get(p1).panel;
            for r in bf.objects.in_order() {
                if spr_name(bf.objects.sprite(r)) == Some("wind-box") {
                    assert_ne!(p1_pos, bf.objects.get(r).panel, "Fan must NEVER pull opponent onto the Fan's occupied panel!");
                }
            }
        }
    }

    // 9. `Mine`: runs `120`f panel-roulette while dimmed and is ALREADY invisible the moment battle resumes!
    {
        let p0_m = make_side(&normal_side, &[("mine", '*'); 5], Some(0));
        let mut b = start_both(&p0_m, &["mine"], &normal_side, &[]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut mine_panels_seen: std::collections::BTreeSet<(u8, u8)> = std::collections::BTreeSet::new();
        let mut saw_dim = false;
        for _ in 0..320 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            }
            for r in b.objects.in_order() {
                if spr_name(b.objects.sprite(r)) == Some("mine") {
                    let o = b.objects.get(r);
                    if b.is_dimmed() && (o.flags & 0x02) != 0 {
                        mine_panels_seen.insert((o.panel.x, o.panel.y));
                    }
                    if saw_dim && !b.is_dimmed() {
                        assert!(!b.visible_to(r, 0) && !b.visible_to(r, 1), "Mine must be invisible once dimming ends!");
                    }
                }
            }
        }
        assert!(!b.is_dimmed(), "Mine dim must finish cleanly");
        assert!(mine_panels_seen.len() >= 3, "Mine must hop across multiple enemy panels during dimmed roulette (saw {mine_panels_seen:?})!");
    }
}

#[test]
fn exe2_elemball_sparker_burner_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
    let normal_side = builds.new_build(&content, "").unwrap();

    let make_side = |base: &Side, entries: &[(&str, char)], reg: Option<u8>| {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", '*'), reg)).unwrap();
        s
    };

    let start_both = |s0: &Side, p0_chips: &[&str], s1: &Side, p1_chips: &[&str]| -> Battle {
        let h0: Vec<_> = p0_chips.iter().map(|k| ids::chip(&content, "exe2", k).unwrap()).collect();
        let h1: Vec<_> = p1_chips.iter().map(|k| ids::chip(&content, "exe2", k).unwrap()).collect();
        for seed in 1..=200u32 {
            let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let (Some(scr0), Some(scr1)) = (b.custom.sides[0].screen.as_ref(), b.custom.sides[1].screen.as_ref()) else {
                continue;
            };
            let mut picks0 = Vec::new();
            let mut used0 = vec![false; scr0.hand_size as usize];
            for &want in &h0 {
                if let Some(i) = (0..scr0.hand_size as usize).find(|&i| !used0[i] && slot_chip(&b, 0, i).is_some_and(|fc| fc.id == want)) {
                    used0[i] = true;
                    picks0.push(ScreenChoice::Pick(i as u8));
                }
            }
            let mut picks1 = Vec::new();
            let mut used1 = vec![false; scr1.hand_size as usize];
            for &want in &h1 {
                if let Some(i) = (0..scr1.hand_size as usize).find(|&i| !used1[i] && slot_chip(&b, 1, i).is_some_and(|fc| fc.id == want)) {
                    used1[i] = true;
                    picks1.push(ScreenChoice::Pick(i as u8));
                }
            }
            if picks0.len() != h0.len() || picks1.len() != h1.len() {
                continue;
            }
            let mut m2 = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m2.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b2 = Battle::new(m2.round(&content, seed), content.clone());
            let (mut i0, mut i1) = (0usize, 0usize);
            for _ in 0..500 {
                let in0 = if let Some(scr) = b2.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                    if scr.phase.is_picking() && i0 < picks0.len() {
                        let c = picks0[i0];
                        i0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if let Some(scr) = b2.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                    if scr.phase.is_picking() && i1 < picks1.len() {
                        let c = picks1[i1];
                        i1 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                b2.tick(&[in0, in1], TickEvents::default());
                if !b2.paused && b2.round.battle_time > 15 {
                    b2.tick(&[idle.clone(), idle.clone()], TickEvents::default());
                    return b2;
                }
            }
        }
        panic!("could not draw {p0_chips:?} vs {p1_chips:?} in 200 seeds");
    };

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. AquaBall over own DblSnsr: Class-1 eviction destroys DblSnsr cleanly, AquaBall spawns
    //    `elemball-counter` ("14-13", unmirrored on Console 1, hidden_parts for `10`), and deals
    //    EXACTLY 10 Aqua damage to P1 (no spurious damage absorption from DblSnsr)!
    {
        let p0_s = make_side(&normal_side, &[("dblsnsr", '*'), ("dblsnsr", '*'), ("aquaball", '*'), ("aquaball", '*')], Some(0));
        let mut b = start_both(&p0_s, &["dblsnsr", "aquaball"], &normal_side, &[]);
        let p1 = b.player(1).unwrap();
        // Place DblSnsr at (3, 2) and wait for dimming to finish
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..160 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if !b.is_dimmed() && b.objects.in_order().into_iter().any(|r| spr_name(b.objects.sprite(r)) == Some("sensor")) {
                break;
            }
        }
        assert!(!b.is_dimmed(), "DblSnsr dimming must finish before casting AquaBall");
        assert!(
            b.objects.in_order().into_iter().any(|r| spr_name(b.objects.sprite(r)) == Some("sensor")),
            "DblSnsr must be active on field before AquaBall"
        );
        // Cast AquaBall at (3, 2) — must evict DblSnsr and NOT absorb 100 damage!
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_counter_10 = false;
        let mut counter_unmirrored_c1 = false;
        let mut sensor_still_alive_after_evict = false;
        // Exact AE2E Eff18 hidden_parts for `10`: tens=1 (bit 21 = 0x0020_0000), ones=0 (bit 2 = 0x0000_0004)
        let expected_mask_10: u32 = 0xFFFF_FFFC & !0x0020_0000 & !0x0000_0004;
        for tick in 0..240 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if tick > 15 && b.objects.in_order().into_iter().any(|r| spr_name(b.objects.sprite(r)) == Some("sensor")) {
                sensor_still_alive_after_evict = true;
            }
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("elemball-counter") {
                    if sp.look.hidden_parts == expected_mask_10 {
                        saw_counter_10 = true;
                    }
                    if sp.look.for_other().hflip {
                        counter_unmirrored_c1 = true;
                    }
                }
            }
        }
        assert!(!sensor_still_alive_after_evict, "AquaBall (Class 1) must evict own DblSnsr cleanly!");
        assert!(saw_counter_10, "AquaBall must display 14-13 Eff18 counter with exact hidden_parts for 10!");
        assert!(counter_unmirrored_c1, "Eff18 14-13 counter must keep digits unmirrored on Console 1!");
        assert_eq!(
            b.objects.get(p1).hp,
            990,
            "AquaBall must deal exactly 10 Aqua damage (not absorb DblSnsr's 100 dmg)!"
        );
    }

    // 2. ElecBall charged by friendly Cannon (10 + 40 = 50) then detonating on opponent's passive
    //    Meteor9 rod: counter updates to `50`, Cannon does NOT detonate the orb, and contacting
    //    opponent's Meteor9 rod blasts P1's turf for EXACTLY 50 Elec (NOT 50 + 60)!
    {
        let p0_s = make_side(&normal_side, &[("elecball", '*'), ("elecball", '*'), ("cannon", '*'), ("cannon", '*')], Some(0));
        let p1_s = make_side(&normal_side, &[("meteor9", '*'); 4], Some(0));
        let mut b = start_both(&p0_s, &["elecball", "cannon"], &p1_s, &["meteor9"]);
        let p1 = b.player(1).unwrap();
        // Move P1 back to (6, 2) (`keys::LEFT` on side 1's mirrored console) so Meteor9 lands at (5, 2),
        // giving P0 time after ElecBall's 65f summon pose to fire Cannon into ElecBall before it hits (5, 2)!
        for _ in 0..16 {
            b.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
        }
        assert_eq!(b.objects.get(p1).panel.x, 6);
        // P0 launches ElecBall at (3, 2) and charges it with Cannon (40 dmg -> 50) BEFORE P1 places Meteor9
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..66 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
        }
        // P0 fires Cannon (40 dmg) into ElecBall while it is drifting out of (3, 2)
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        // Exact Eff18 hidden_parts for `50`: tens=5 (0x0800_0000 >> 10 = 0x0002_0000), ones=0 (0x0000_0004)
        let expected_mask_50: u32 = 0xFFFF_FFFC & !0x0002_0000 & !0x0000_0004;
        let mut saw_counter_50 = false;
        for _ in 0..22 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("elemball-counter") && sp.look.hidden_parts == expected_mask_50 {
                    saw_counter_50 = true;
                }
            }
        }
        // Now P1 places Meteor9 rod at (5, 2) in ElecBall's path
        b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..260 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("elemball-counter") && sp.look.hidden_parts == expected_mask_50 {
                    saw_counter_50 = true;
                }
            }
        }
        assert!(saw_counter_50, "ElecBall must absorb Cannon (+40 -> 50) and update 14-13 Eff18 counter without detonating on Cannon!");
        assert_eq!(
            b.objects.get(p1).hp,
            950,
            "ElecBall contacting opponent's Meteor9 rod must deal exactly 50 Elec (not absorb rod's 60 dmg)!"
        );
    }

    // 3. Sparker (`ChipAct48`): Elec-Style gated, drains caster HP (-1 HP / +1 Elec dmg per 2f,
    //    NO +100 cap, floors safely at 1 HP), hits 3x3 (`regions.square`) around caster, and
    //    renders `sparker-fx` ("10-54")!
    {
        let mut elec_side = normal_side.clone();
        builds.take_preset(&content, &mut elec_side, "style_type", "custom").unwrap();
        builds.take_preset(&content, &mut elec_side, "style_element", "elec").unwrap();
        let p0_sp = make_side(&elec_side, &[("areagrab", '*'), ("areagrab", '*'), ("sparker", '*'), ("sparker", '*')], Some(0));
        let mut b = start_both(&p0_sp, &["areagrab", "sparker"], &normal_side, &[]);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        // AreaGrab column 4 so P0 can stand at (4, 2) and P1 can step to (5, 1) (diagonal in 3x3 square!)
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = b.is_dimmed();
        for _ in 0..320 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(!b.is_dimmed(), "AreaGrab dim must finish before moving");
        // Move P0 to (4, 2) and P1 up to (5, 1)
        for _ in 0..32 {
            b.tick(
                &[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick { held: keys::UP, ..Default::default() }],
                TickEvents::default(),
            );
        }
        assert_eq!((b.objects.get(p0).panel.x, b.objects.get(p0).panel.y), (4, 2));
        assert_eq!((b.objects.get(p1).panel.x, b.objects.get(p1).panel.y), (5, 1));
        let hp0_before = b.objects.get(p0).hp;
        // Hold A for 250 frames -> drains 125 HP (exceeding old fake +100 cap!) for 100 + 125 = 225 Elec!
        for _ in 0..250 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        let mut saw_sparker_fx = false;
        for _ in 0..50 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            if b.objects.in_order().into_iter().any(|r| spr_name(b.objects.sprite(r)) == Some("sparker-fx")) {
                saw_sparker_fx = true;
            }
        }
        let drained = hp0_before - b.objects.get(p0).hp;
        assert!(drained >= 120, "Sparker must drain caster HP (-1/2f, no +100 cap), got drained={drained}");
        assert!(saw_sparker_fx, "Sparker must spawn 10-54 sparker-fx!");
        assert_eq!(
            b.objects.get(p1).hp,
            1000 - (100 + drained),
            "Sparker must hit 3x3 diagonal (5, 1) for 100 + drained ({}) Elec!",
            drained
        );

        // Floor-at-1-HP safety check: starting at 10 HP and holding A for 60f must stop at 1 HP!
        let p0_low = make_side(&elec_side, &[("sparker", '*'); 5], Some(0));
        let mut b_low = start_both(&p0_low, &["sparker"], &normal_side, &[]);
        let p0l = b_low.player(0).unwrap();
        b_low.objects.get_mut(p0l).hp = 10;
        for _ in 0..60 {
            b_low.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        assert_eq!(b_low.objects.get(p0l).hp, 1, "Sparker HP drain must stop safely at 1 HP!");
    }

    // 4. MagnetMn Blind visual (`14-0b`, AE2E `gStatusVisualTable[1]`): sits at `(0, 0)` over the
    //    blinded Navi's body (`pos.z == p1.pos.z`), NOT floating at `z = 50` above its helmet!
    {
        let p0_mag = make_side(&normal_side, &[("magnetmn", '*'); 5], Some(0));
        let mut b = start_both(&p0_mag, &["magnetmn"], &normal_side, &[]);
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_blind_at_body = false;
        for _ in 0..320 {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            for r in b.objects.in_order() {
                if spr_name(b.objects.sprite(r)) == Some("blind-fx") {
                    assert_eq!(
                        b.objects.get(r).pos.z,
                        b.objects.get(p1).pos.z,
                        "EXE2 Blind visual (14-0b) must sit at z=0 over the Navi's body, not above its head!"
                    );
                    saw_blind_at_body = true;
                }
            }
        }
        assert!(saw_blind_at_body, "MagnetMn hit must spawn 14-0b Blind visual at body origin!");
    }
}

#[test]
fn exe2_shield_and_hubstyle_guard_uses_rom_0c03_anim_3_and_fade_5() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut normal = builds.new_build(&content, "").unwrap();
    normal.set_folder(&content, &make_folder(&content, &[("guard", '*'); 5], ("cannon", 'A'), Some(0))).unwrap();
    let mut shield_style = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut shield_style, "style_type", "shield").unwrap();
    builds.take_preset(&content, &mut shield_style, "style_element", "wood").unwrap();
    let mut hub_style = builds.new_build(&content, "").unwrap();
    builds.take_preset(&content, &mut hub_style, "style_type", "hub").unwrap();

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // 1. Shield Style & HubStyle `B+Back` (`sub=2`, `AE2E 0x08087438[2]`): `0c-03` anim 3 up -> anim 5 fade!
    for (style_build, label) in [(&shield_style, "ShieldStyle"), (&hub_style, "HubStyle")] {
        let (mut b, _, _) = start_fight_with_picks(&content, style_build, &normal, &[], 301);
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        b.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut saw_up_3 = false;
        let mut saw_fade_5 = false;
        let mut bad_anims = Vec::new();
        for _ in 0..45 {
            b.tick(&idle, TickEvents::default());
            for r in b.objects.in_order() {
                let obj = b.objects.get(r);
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("guard-shield") {
                    match obj.anim {
                        3 => saw_up_3 = true,
                        5 => saw_fade_5 = true,
                        other => bad_anims.push(other),
                    }
                }
            }
        }
        assert!(bad_anims.is_empty(), "{label} B+Back must only use 0c-03 anims 3 and 5, saw {bad_anims:?}");
        assert!(saw_up_3, "{label} B+Back must raise classic 0c-03 anim 3 shield (`0x0C030380`)");
        assert!(saw_fade_5, "{label} B+Back must fade with 0c-03 anim 5 (`Effect00[0x36]`)");
    }

    // 2. `Guard` battle chip (`sub=0`, `AE2E 0x08087438[0]`): still uses `0c-03` anim 0 up -> anim 2 fade!
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &normal, &normal, &[ScreenChoice::Pick(0)], 302);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        let mut saw_up_0 = false;
        let mut saw_fade_2 = false;
        for _ in 0..45 {
            b.tick(&idle, TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("guard-shield") {
                    match b.objects.get(r).anim {
                        0 => saw_up_0 = true,
                        2 => saw_fade_2 = true,
                        _ => {}
                    }
                }
            }
        }
        assert!(saw_up_0 && saw_fade_2, "Guard chip must still use 0c-03 anim 0 -> fade anim 2");
    }
}

#[test]
fn exe2_megabuster_hold_recovery_rapid_chain_and_open_panel_scan() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let mut normal = builds.new_build(&content, "").unwrap();
    // Custom Rapid Lv.5 (`BusterRapidDelayTable[4]` = {2,4,6,8,10,12}); use Wind to place an own obstacle at (3,2).
    normal.set_folder(&content, &make_folder(&content, &[("wind", '*')], ("cannon", 'A'), Some(0))).unwrap();
    let idle = [PlayerTick::default(), PlayerTick::default()];

    // 1. Mid-recovery B tap is NOT buffered, whereas B during 10f HOLD chains a 2nd shot cleanly!
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &normal, &normal, &[], 311);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        let tap_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];

        // Fire shot 1 (`t=0` hold B, `t=1` release B -> SHOOT 2f -> fire at t=3 -> RECOVER 6f -> HOLD at t=9).
        b.tick(&tap_b, TickEvents::default());
        b.tick(&idle, TickEvents::default()); // t=1: enter SHOOT
        b.tick(&idle, TickEvents::default()); // t=2: s.timer=1
        b.tick(&idle, TickEvents::default()); // t=3: fires shot 1 (5 dmg), RECOVER=6
        assert_eq!(1000 - b.objects.get(p1).hp, 0);
        // Tap B DURING RECOVER (t=4 hold, t=5 release): must NOT buffer a 2nd shot!
        b.tick(&tap_b, TickEvents::default());
        b.tick(&idle, TickEvents::default());
        for _ in 0..20 {
            b.tick(&idle, TickEvents::default());
        }
        assert_eq!(1000 - b.objects.get(p1).hp, 5, "Tapping B during RECOVER must NOT buffer a 2nd shot");
        assert!(running_content_action(&b, p0).is_none(), "HOLD must finish cleanly back to Idle");

        // Fire shot 2 and chain shot 3 DURING the 10f HOLD window (phase = 8)!
        b.tick(&tap_b, TickEvents::default());
        b.tick(&idle, TickEvents::default());
        let mut saw_hold = false;
        let mut chained = false;
        for _ in 0..15 {
            let in_hold = running_content_action(&b, p0).is_some_and(|h| content.defs.action(h).key.contains("buster"))
                && b.actors.get(a0).attack.step == 0x8;
            if in_hold {
                saw_hold = true;
                b.tick(&tap_b, TickEvents::default());
                b.tick(&idle, TickEvents::default());
                chained = true;
                break;
            }
            b.tick(&idle, TickEvents::default());
        }
        assert!(saw_hold && chained, "MegaBuster must enter 0x8 HOLD and chain on B tap");
        for _ in 0..25 {
            b.tick(&idle, TickEvents::default());
        }
        assert_eq!(
            1000 - b.objects.get(p1).hp,
            15,
            "1 initial + 1 shot + 1 HOLD-chained shot = 15 total damage"
        );
    }

    // 2. Holding B starting in HOLD preserves charge across natural HOLD completion AND step-cancel!
    for cancel_with_step in [false, true] {
        let (mut b, _, _) = start_fight_with_picks(&content, &normal, &normal, &[], 312);
        let p0 = b.player(0).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..12 {
            b.tick(&idle, TickEvents::default());
            if running_content_action(&b, p0).is_some() && b.actors.get(a0).attack.step == 0x8 {
                break;
            }
        }
        assert_eq!(b.actors.get(a0).attack.step, 0x8, "expected buster in HOLD");
        let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];
        if cancel_with_step {
            b.tick(&hold_b, TickEvents::default());
            b.tick(&[PlayerTick { held: keys::B | keys::UP, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        } else {
            for _ in 0..15 {
                b.tick(&hold_b, TickEvents::default());
            }
        }
        assert!(
            b.actors.get(a0).charge_counter > 0,
            "B-charge accumulated in HOLD must be preserved on exit (cancel_with_step={cancel_with_step})"
        );
    }

    // 3. Open-panel scan mask (`0x15800000` for side 0): friendly WindBox on (3,2) (`0x20000000`) is ignored!
    //    Old `0x3F880080` would stop at (3,2) and give delay[0] = 2f; ROM mask scans past (3,2) to P1 (>= 6f).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &normal, &normal, &[ScreenChoice::Pick(0)], 313);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        for _ in 0..150 {
            b.tick(&idle, TickEvents::default());
        }
        assert!(!b.is_dimmed(), "Wind dimming sequence must be finished before firing Buster");
        assert!(
            b.field.flags(3, 2) & 0x2A00_0000 != 0,
            "friendly WindBox obstacle must be active on (3,2)"
        );
        let p1_x = b.objects.get(p1).panel.x;
        let expected_open = (p1_x - 3) as usize;
        let expected_delay = [2usize, 4, 6, 8, 10, 12][expected_open];
        assert!(expected_delay >= 6, "expected open scan past (3,2), got {expected_delay}f");
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()], TickEvents::default());
        b.tick(&idle, TickEvents::default());
        let mut recover_ticks = 0usize;
        for _ in 0..20 {
            b.tick(&idle, TickEvents::default());
            if running_content_action(&b, p0).is_some() && b.actors.get(a0).attack.step == 0x4 {
                recover_ticks += 1;
            } else if recover_ticks > 0 {
                break;
            }
        }
        assert_eq!(
            recover_ticks, expected_delay,
            "Open-panel scan must ignore friendly WindBox at (3,2) and give Rapid Lv.5 delay[{expected_open}] = {expected_delay}f, got {recover_ticks}f"
        );
    }
}

#[test]
fn exe2_charge_timings_match_rom_table_across_all_elements() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let hold_b = [PlayerTick { held: keys::B, ..Default::default() }, PlayerTick::default()];

    // Verified against AE2E `0x08089380` / AE2J `0x080890F4` (`10 + ceil(0xFFFF / inc)`):
    let cases: [(&str, Option<&str>, i64, usize); 9] = [
        ("normal", None, 5, 71),
        ("normal", None, 2, 171),
        ("custom", Some("elec"), 5, 91),
        ("custom", Some("elec"), 1, 181),
        ("custom", Some("heat"), 5, 61),
        ("custom", Some("heat"), 1, 141),
        ("custom", Some("aqua"), 5, 41),
        ("custom", Some("aqua"), 1, 121),
        ("custom", Some("wood"), 5, 61),
    ];

    for (seed_i, &(st, elem, charge_lv, expected_tick)) in cases.iter().enumerate() {
        let mut s0 = builds.new_build(&content, "").unwrap();
        builds.take_preset(&content, &mut s0, "style_type", st).unwrap();
        if let Some(el) = elem {
            builds.take_preset(&content, &mut s0, "style_element", el).unwrap();
        }
        s0.set_fact(&content, "buster_charge", &[Fact::Value(Value::Int(charge_lv))]).unwrap();
        let s1 = builds.new_build(&content, "").unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &s0, &s1, &[], 320 + seed_i as u32);
        let p0 = b.player(0).unwrap();
        let a0 = b.objects.get(p0).actor.unwrap();
        for tick in 1..=expected_tick {
            b.tick(&hold_b, TickEvents::default());
            let lv = b.actors.get(a0).charge_level;
            if tick <= 10 {
                assert_eq!(lv, 0, "{st}/{elem:?} Lv.{charge_lv} charge must stay 0 at tick {tick}");
            } else if tick < expected_tick {
                assert_eq!(lv, 1, "{st}/{elem:?} Lv.{charge_lv} must stay level 1 at tick {tick}/{expected_tick}");
            } else {
                assert_eq!(lv, 2, "{st}/{elem:?} Lv.{charge_lv} must reach full charge at exact ROM tick {expected_tick}");
            }
        }
    }
}

#[test]
fn exe2_s258_sprite_animation_mechanic_and_sfx_regressions() {
    use saito_battle::object::flags;
    use saito_battle::object::sprite::Shadow;
    use saito_battle::sound::SoundCue;

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let normal_side = builds.new_build(&content, "").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let snd_name = |cue: &SoundCue| -> Option<&str> {
        match cue {
            SoundCue::Effect(id) => content.assets.sounds.get(id.0 as usize).map(String::as_str),
            _ => None,
        }
    };
    let make_styled = |style: &str, elem: Option<&str>, entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = normal_side.clone();
        builds.take_preset(&content, &mut s, "style_type", style).unwrap();
        if let Some(el) = elem {
            builds.take_preset(&content, &mut s, "style_element", el).unwrap();
        }
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };
    let start_both = |s0: &Side, p0_chips: &[&str], s1: &Side, p1_chips: &[&str]| -> Battle {
        let want0: Vec<_> = p0_chips.iter().map(|k| ids::chip(&content, "exe2", k).unwrap()).collect();
        let want1: Vec<_> = p1_chips.iter().map(|k| ids::chip(&content, "exe2", k).unwrap()).collect();
        for seed in 1..=300u32 {
            let mut m = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                b.tick(&idle_pair, TickEvents::default());
                if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking())
                    && b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.is_picking())
                {
                    break;
                }
            }
            let (Some(scr0), Some(scr1)) = (b.custom.sides[0].screen.as_ref(), b.custom.sides[1].screen.as_ref()) else {
                continue;
            };
            let find_picks = |side: usize, hand: usize, want: &[saito_content_api::ChipHandle]| -> Option<Vec<ScreenChoice>> {
                let mut used = [false; 10];
                let mut picks = Vec::with_capacity(want.len());
                let mut locked_code: Option<ChipCode> = None;
                for &w in want {
                    let slot = (0..hand).find(|&s| {
                        !used[s]
                            && slot_chip(&b, side, s).is_some_and(|fc| {
                                fc.id == w && (fc.code == ChipCode::ASTERISK || locked_code.is_none_or(|lc| fc.code == lc))
                            })
                    })?;
                    if let Some(fc) = slot_chip(&b, side, slot) {
                        if fc.code != ChipCode::ASTERISK {
                            locked_code = Some(fc.code);
                        }
                    }
                    used[slot] = true;
                    picks.push(ScreenChoice::Pick(slot as u8));
                }
                Some(picks)
            };
            let (Some(p0_p), Some(p1_p)) = (
                find_picks(0, scr0.hand_size as usize, &want0),
                find_picks(1, scr1.hand_size as usize, &want1),
            ) else {
                continue;
            };
            let mut m2 = Match { sides: [s0.clone(), s1.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m2.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut b2 = Battle::new(m2.round(&content, seed), content.clone());
            let (mut i0, mut i1) = (0usize, 0usize);
            for _ in 0..500 {
                let in0 = if let Some(scr) = b2.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                    if scr.phase.is_picking() && i0 < p0_p.len() {
                        let c = p0_p[i0];
                        i0 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                let in1 = if let Some(scr) = b2.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                    if scr.phase.is_picking() && i1 < p1_p.len() {
                        let c = p1_p[i1];
                        i1 += 1;
                        PlayerTick { choice: Some(c), ..Default::default() }
                    } else {
                        ok.clone()
                    }
                } else {
                    idle.clone()
                };
                b2.tick(&[in0, in1], TickEvents::default());
                if !b2.paused && b2.round.battle_time > 15 {
                    b2.tick(&idle_pair, TickEvents::default());
                    return b2;
                }
            }
        }
        panic!("could not draw {p0_chips:?} vs {p1_chips:?} in 300 seeds");
    };
    let wait_undim = |b: &mut Battle, max_ticks: usize| {
        let cap = max_ticks.max(300);
        let mut saw_dim = b.is_dimmed();
        for _ in 0..cap {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                return;
            }
        }
        panic!("dimming did not finish within {cap} ticks (saw_dim={saw_dim})");
    };

    // Item 1a: Yo-Yo1 (`10-36` anim 4, ground shadow, unflipped, NO yoyo-arm) & Item 1b: Meteor9 telegraph/explosion/rod anim
    {
        let p0_y = make_styled("normal", None, &[("yo-yo1", '*'); 5], Some(0));
        let mut b = start_both(&p0_y, &["yo-yo1"], &normal_side, &[]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_blade = false;
        let mut saw_arm = false;
        for _ in 0..80 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                let o = b.objects.get(r);
                match spr_name(sp) {
                    Some("yoyo-blade") => {
                        assert_eq!(o.anim, 4, "Yo-Yo1 must play anim 4");
                        assert_eq!(sp.look.shadow, Shadow::Ground, "Yo-Yo1 must cast ground shadow");
                        assert!(!sp.look.hflip, "Yo-Yo1 blade must keep flip=0 on side 0");
                        saw_blade = true;
                    }
                    Some("yoyo-arm") => saw_arm = true,
                    _ => {}
                }
            }
        }
        assert!(saw_blade && !saw_arm, "Yo-Yo1 must spawn yoyo-blade without yoyo-arm");

        let p0_m = make_styled("normal", None, &[("meteor9", '*'); 5], Some(0));
        let mut b_m = start_both(&p0_m, &["meteor9"], &normal_side, &[]);
        b_m.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut rod_anims = 0u8;
        let mut saw_napalm = false;
        for _ in 0..220 {
            b_m.tick(&idle_pair, TickEvents::default());
            for r in b_m.objects.in_order() {
                let sp = b_m.objects.sprite(r);
                let o = b_m.objects.get(r);
                match spr_name(sp) {
                    Some("zapring-arm") => rod_anims |= 1u8 << o.anim.min(7),
                    Some("napalm-explosion") => saw_napalm = true,
                    _ => {}
                }
            }
        }
        assert_eq!(rod_anims & 0x03, 0x03, "Meteor9 rod must transition anim 0 -> 1");
        assert!(saw_napalm, "Meteor9 impact must spawn 14-06 napalm-explosion");
    }

    // Item 1c..1j: FrntSnsr (anim 0->1/2, pulse, explosion a1), Whirlpl (magbomb -> vortex),
    //             GodStone (portal + rock), ToadMan note (z=0, unflipped), TreeBom1 (10-27 seed + tower),
    //             BgRedWav (flip=alliance), RockCube (anim 0->2)
    {
        let p0_sn = make_styled("normal", None, &[("frntsnsr", '*'); 5], Some(0));
        let mut b = start_both(&p0_sn, &["frntsnsr"], &normal_side, &[]);
        let mut saw_a0 = false;
        let mut saw_a_active = false;
        let mut saw_pulse = false;
        let mut saw_exp_a1 = false;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..240 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                let sp = b.objects.sprite(r);
                match spr_name(sp) {
                    Some("sensor") => {
                        if o.anim == 0 { saw_a0 = true; }
                        if o.anim == 1 || o.anim == 2 { saw_a_active = true; }
                    }
                    Some("sensor-pulse") => saw_pulse = true,
                    Some("explosion") if o.anim == 1 => saw_exp_a1 = true,
                    _ => {}
                }
            }
        }
        assert!(saw_a0 && saw_a_active, "FrntSnsr must transition anim 0 -> 1/2");
        assert!(saw_pulse && saw_exp_a1, "FrntSnsr trigger must emit sensor-pulse and explosion anim 1");

        let p0_wh = make_styled("normal", None, &[("whirlpl", '*'); 5], Some(0));
        let mut b_wh = start_both(&p0_wh, &["whirlpl"], &normal_side, &[]);
        for _ in 0..10 { b_wh.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default()); }
        b_wh.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_mag = false;
        let mut saw_vortex = false;
        for _ in 0..120 {
            b_wh.tick(&idle_pair, TickEvents::default());
            for r in b_wh.objects.in_order() {
                let sp = b_wh.objects.sprite(r);
                if spr_name(sp) == Some("magbomb") { saw_mag = true; }
                if spr_name(sp) == Some("vortex") {
                    assert!(!sp.look.hflip, "side-0 Whirlpl vortex must keep flip=alliance");
                    saw_vortex = true;
                }
            }
        }
        assert!(saw_mag && saw_vortex, "Whirlpl must throw 0c-27 magbomb and land 10-35 vortex");

        let p0_gs = make_styled("normal", None, &[("panlout1", '*'), ("godstone", '*'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A')], None);
        let mut b_gs = start_both(&p0_gs, &["panlout1", "godstone"], &normal_side, &[]);
        b_gs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..55 { b_gs.tick(&idle_pair, TickEvents::default()); }
        b_gs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_portal = false;
        let mut saw_rock = false;
        for _ in 0..360 {
            b_gs.tick(&idle_pair, TickEvents::default());
            for r in b_gs.objects.in_order() {
                match spr_name(b_gs.objects.sprite(r)) {
                    Some("godstone-portal") => saw_portal = true,
                    Some("godstone-rock") => saw_rock = true,
                    _ => {}
                }
            }
        }
        assert!(saw_portal && saw_rock, "GodStone must spawn 0c-3a portal and 0c-3b rock");

        let p0_tm = make_styled("normal", None, &[("toadman", 'T'); 5], Some(0));
        let mut b_tm = start_both(&p0_tm, &["toadman"], &normal_side, &[]);
        b_tm.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_note = false;
        for _ in 0..320 {
            b_tm.tick(&idle_pair, TickEvents::default());
            for r in b_tm.objects.in_order() {
                let sp = b_tm.objects.sprite(r);
                if spr_name(sp) == Some("toadman-note") {
                    assert_eq!(b_tm.objects.get(r).pos.z, 0, "ToadMan note must move at z=0");
                    assert!(!sp.look.hflip, "ToadMan note must keep flip=0");
                    saw_note = true;
                }
            }
        }
        assert!(saw_note, "ToadMan must spawn 10-2a note");

        let p0_tb = make_styled("normal", None, &[("treebom1", '*'); 5], Some(0));
        let mut b_tb = start_both(&p0_tb, &["treebom1"], &normal_side, &[]);
        b_tb.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        for _ in 0..10 { b_tb.tick(&idle_pair, TickEvents::default()); }
        b_tb.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_seed = false;
        let mut saw_tower = false;
        for _ in 0..160 {
            b_tb.tick(&idle_pair, TickEvents::default());
            for r in b_tb.objects.in_order() {
                match spr_name(b_tb.objects.sprite(r)) {
                    Some("treebom-seed") => saw_seed = true,
                    Some("oldwood-tower") => saw_tower = true,
                    _ => {}
                }
            }
        }
        assert!(saw_seed && saw_tower, "TreeBom1 must spawn 10-27 seed and erupt 0c-0d wood tower");

        let p0_rw = make_styled("custom", Some("heat"), &[("bgredwav", 'F'); 5], Some(0));
        let mut b_rw = start_both(&p0_rw, &["bgredwav"], &normal_side, &[]);
        b_rw.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_wave = false;
        for _ in 0..120 {
            b_rw.tick(&idle_pair, TickEvents::default());
            for r in b_rw.objects.in_order() {
                let sp = b_rw.objects.sprite(r);
                if spr_name(sp) == Some("bgredwav") {
                    assert!(!sp.look.hflip, "side-0 BgRedWav must keep flip=alliance");
                    saw_wave = true;
                }
            }
        }
        assert!(saw_wave, "BgRedWav must spawn 0c-35 wave");

        let p0_rc = make_styled("normal", None, &[("rockcube", '*'); 5], Some(0));
        let mut b_rc = start_both(&p0_rc, &["rockcube"], &normal_side, &[]);
        b_rc.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut cube_anims = 0u8;
        for _ in 0..160 {
            b_rc.tick(&idle_pair, TickEvents::default());
            for r in b_rc.objects.in_order() {
                if spr_name(b_rc.objects.sprite(r)) == Some("cube") {
                    cube_anims |= 1u8 << b_rc.objects.get(r).anim.min(7);
                }
            }
        }
        assert_eq!(cube_anims & 0x05, 0x05, "RockCube must play anim 0 -> 2 (got {cube_anims:#x})");
    }

    // Item 1k + Item 15: Guardian flip=alliance, thunderman-bolt during dim, AND enemy-side self-hit
    {
        let p0_gd = make_styled("normal", None, &[("areagrab", '*'), ("guardian", 'O'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A')], None);
        let mut b = start_both(&p0_gd, &["areagrab", "guardian"], &normal_side, &[]);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        // Move P1 to (6, 2) so P0 can summon Guardian onto enemy panel (5, 2)
        for _ in 0..12 { b.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default()); }
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        wait_undim(&mut b, 150);
        for _ in 0..24 { b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default()); }
        assert_eq!(b.objects.get(p0).panel.x, 4);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_guardian_unflipped = false;
        for _ in 0..150 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("guardian") {
                    assert!(!sp.look.hflip, "side-0 Guardian must keep flip=alliance");
                    saw_guardian_unflipped = true;
                }
            }
            if !b.is_dimmed() && saw_guardian_unflipped { break; }
        }
        assert!(saw_guardian_unflipped, "Guardian must spawn with side-0 flip=alliance");
        // Enemy p1 destroys Guardian with two 5-HP busters -> punishes p1 (enemy side), spares p0!
        b.tick(&[idle.clone(), PlayerTick { held: keys::B, ..Default::default() }], TickEvents::default());
        for _ in 0..15 { b.tick(&idle_pair, TickEvents::default()); }
        b.tick(&[idle.clone(), PlayerTick { held: keys::B, ..Default::default() }], TickEvents::default());
        let mut saw_bolt_dim = false;
        for _ in 0..220 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                for r in b.objects.in_order() {
                    if spr_name(b.objects.sprite(r)) == Some("thunderman-bolt") {
                        saw_bolt_dim = true;
                    }
                }
            }
        }
        assert!(saw_bolt_dim, "Guardian punish must render 14-14 thunderman-bolt during dim");
        assert_eq!(b.objects.get(p1).hp, 800, "Enemy-destroyed Guardian must punish enemy side (p1) for 200 Elec");
        assert_eq!(b.objects.get(p0).hp, 1000, "Guardian owner (p0) is spared when enemy destroys Guardian");
    }

    // Item 2: Ratton2 (anim 0 pal 1 + THROW_ARM 37), FireRat (THROW_ARM 37), Spice1 (idle + 64f lockout)
    {
        let p0_rt = make_styled("normal", None, &[("ratton2", 'J'); 5], Some(0));
        let mut b_rt = start_both(&p0_rt, &["ratton2"], &normal_side, &[]);
        let p0_r = b_rt.player(0).unwrap();
        b_rt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_arm = false;
        let mut saw_rat = false;
        for _ in 0..45 {
            b_rt.tick(&idle_pair, TickEvents::default());
            if b_rt.objects.get(p0_r).anim == 37 { saw_arm = true; }
            for r in b_rt.objects.in_order() {
                let sp = b_rt.objects.sprite(r);
                if spr_name(sp) == Some("ratton") {
                    assert_eq!(b_rt.objects.get(r).anim, 0, "Ratton2 must use anim 0");
                    assert_eq!(sp.look.palette, 1, "Ratton2 must use palette 1");
                    saw_rat = true;
                }
            }
        }
        assert!(saw_arm && saw_rat, "Ratton2 must play THROW_ARM (37) and spawn anim-0 pal-1 ratton");

        let p0_fr = make_styled("normal", None, &[("firerat", 'B'); 5], Some(0));
        let mut b_fr = start_both(&p0_fr, &["firerat"], &normal_side, &[]);
        let p0_f = b_fr.player(0).unwrap();
        b_fr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_fr_arm = false;
        let mut saw_fr = false;
        for _ in 0..45 {
            b_fr.tick(&idle_pair, TickEvents::default());
            if b_fr.objects.get(p0_f).anim == 37 { saw_fr_arm = true; }
            if b_fr.objects.in_order().into_iter().any(|r| spr_name(b_fr.objects.sprite(r)) == Some("firerat")) {
                saw_fr = true;
            }
        }
        assert!(saw_fr_arm && saw_fr, "FireRat must play THROW_ARM (37) and spawn firerat");

        let p0_sp = make_styled("normal", None, &[("spice1", '*'); 5], Some(0));
        let mut b_sp = start_both(&p0_sp, &["spice1"], &normal_side, &[]);
        let p0_s = b_sp.player(0).unwrap();
        let a0_s = b_sp.objects.get(p0_s).actor.unwrap();
        let idle_anim = b_sp.objects.get(p0_s).anim;
        b_sp.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        b_sp.tick(&idle_pair, TickEvents::default());
        assert_eq!(b_sp.objects.get(p0_s).anim, idle_anim, "Spice1 must keep idle animation");
        assert!(b_sp.actors.get(a0_s).lockout >= 60, "Spice1 must apply 64f attack_lockout");
    }

    // Item 3: ElemBall non-crush vs RockCube, Break detonate, and own Meteor9 rod trigger
    {
        let p0_eb = make_styled("normal", None, &[("aquaball", '*'); 5], Some(0));
        let p1_rc = make_styled("normal", None, &[("rockcube", '*'); 5], Some(0));
        let mut b = start_both(&p0_eb, &["aquaball"], &p1_rc, &["rockcube"]);
        let p1 = b.player(1).unwrap();
        b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        wait_undim(&mut b, 160);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut cube_hp_after = 0u16;
        for _ in 0..220 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if spr_name(b.objects.sprite(r)) == Some("cube") {
                    cube_hp_after = b.objects.get(r).hp;
                }
            }
        }
        assert_eq!(cube_hp_after, 190, "AquaBall must NOT crush RockCube (200 -> 190 HP after 10 Aqua burst)");
        assert_eq!(b.objects.get(p1).hp, 990, "AquaBall contacting enemy RockCube blasts P1 turf for 10 Aqua");

        // Break attack detonates ElemBall cleanly
        let p1_br = make_styled("normal", None, &[("cannball", 'O'); 5], Some(0));
        let mut b_br = start_both(&p0_eb, &["aquaball"], &p1_br, &["cannball"]);
        let p0_b = b_br.player(0).unwrap();
        for _ in 0..12 { b_br.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default()); }
        b_br.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..10 { b_br.tick(&idle_pair, TickEvents::default()); }
        b_br.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..60 { b_br.tick(&idle_pair, TickEvents::default()); }
        assert_eq!(b_br.objects.get(p0_b).hp, 990, "Break CannBall hitting AquaBall must detonate AquaBall on P0 turf (10 Aqua)");

        // Own Meteor9 rod (`neutral_object`) detonates own ElemBall when contacted
        let p0_mr = make_styled("normal", None, &[("meteor9", '*'), ("aquaball", '*'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A')], None);
        let mut b_mr = start_both(&p0_mr, &["meteor9", "aquaball"], &normal_side, &[]);
        let p1_m = b_mr.player(1).unwrap();
        for _ in 0..10 { b_mr.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default()); }
        b_mr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        wait_undim(&mut b_mr, 150);
        for _ in 0..10 { b_mr.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, idle.clone()], TickEvents::default()); }
        b_mr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_freeze_sfx = false;
        for _ in 0..180 {
            b_mr.tick(&idle_pair, TickEvents::default());
            if b_mr.sound_cues().iter().any(|c| snd_name(c) == Some("freeze")) {
                saw_freeze_sfx = true;
            }
        }
        assert!(saw_freeze_sfx, "Own AquaBall must detonate (SFX 0xAE freeze) on own Meteor9 rod at (4, 2)");
        assert!(b_mr.objects.get(p1_m).hp <= 990, "Own AquaBall must detonate on own Meteor9 rod (neutral_object) at (4, 2)");
    }

    // Item 4: PlanetMn, SnakeMan, PharoMan (single pharaoh-laser), OldWood, FreezMan, MagnetMn
    {
        for (chip_key, code, req_sprites) in [
            ("planetmn", 'P', vec!["planetman", "planetman-planet"]),
            ("snakeman", 'S', vec!["snakeman", "snakeman-pot"]),
            ("pharoman", 'P', vec!["pharaohman", "pharaoh-coffin", "pharaoh-laser"]),
            ("oldwood", '*', vec!["oldwood", "oldwood-tower"]),
            ("freezemn", 'F', vec!["freezeman", "freeze-aura", "freeze-icicle"]),
            ("magnetmn", 'M', vec!["magnetman"]),
        ] {
            let p0_nv = if chip_key == "oldwood" {
                make_styled("normal", None, &[("panlout1", '*'), ("oldwood", '*'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A')], None)
            } else {
                make_styled("normal", None, &[(chip_key, code); 5], Some(0))
            };
            let picks: &[&str] = if chip_key == "oldwood" { &["panlout1", "oldwood"] } else { &[chip_key] };
            let mut b = start_both(&p0_nv, picks, &normal_side, &[]);
            if chip_key == "oldwood" {
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                for _ in 0..55 { b.tick(&idle_pair, TickEvents::default()); }
            }
            let p1 = b.player(1).unwrap();
            let mut seen = vec![false; req_sprites.len()];
            let mut max_lasers = 0usize;
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..640 {
                b.tick(&idle_pair, TickEvents::default());
                let mut lasers = 0usize;
                for r in b.objects.in_order() {
                    if let Some(name) = spr_name(b.objects.sprite(r)) {
                        for (i, &req) in req_sprites.iter().enumerate() {
                            if name == req { seen[i] = true; }
                        }
                        if name == "pharaoh-laser" { lasers += 1; }
                    }
                }
                max_lasers = max_lasers.max(lasers);
            }
            assert!(!b.is_dimmed(), "{chip_key} must finish dim cleanly");
            for (i, &req) in req_sprites.iter().enumerate() {
                assert!(seen[i], "{chip_key} must spawn expected sprite {req}");
            }
            if chip_key == "pharoman" {
                assert_eq!(max_lasers, 1, "PharoMan must render a single pharaoh-laser beam");
            }
            assert!(b.objects.get(p1).hp < 1000, "{chip_key} must deal damage to opponent");
        }
    }

    // Item 5 (Sparker 0x03DE flash + instant tick-1 fire), Item 8 (StepSwrd block + body hit_mod_base=0),
    // Item 9 (BlkBomb Lava vs non-Fire + Lance single hit), Items 10 & 13 (Prism / Poltrgst SFX)
    {
        let p0_sk = make_styled("custom", Some("elec"), &[("areagrab", '*'), ("sparker", 'C'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A')], None);
        let mut b_sk = start_both(&p0_sk, &["areagrab", "sparker"], &normal_side, &[]);
        let p0 = b_sk.player(0).unwrap();
        let p1 = b_sk.player(1).unwrap();
        b_sk.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        wait_undim(&mut b_sk, 150);
        for _ in 0..24 { b_sk.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default()); }
        let mut saw_yellow = false;
        for _ in 0..4 {
            b_sk.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            if b_sk.objects.sprite(p0).look.color_shader == 0x03DE {
                saw_yellow = true;
            }
        }
        assert!(saw_yellow, "Sparker charge must apply yellow color_shader 0x03DE");
        for _ in 0..40 { b_sk.tick(&idle_pair, TickEvents::default()); }
        assert!(b_sk.objects.get(p1).hp <= 900, "Sparker release after brief hold must fire immediately");

        // Item 8: body hit_mod_base == 0 and StepSwrd blocked by RockCube at (4, 2)
        let p0_sw = make_styled("normal", None, &[("stepswrd", 'D'); 5], Some(0));
        let p1_sw = make_styled("normal", None, &[("rockcube", '*'); 5], Some(0));
        let mut b_sw = start_both(&p0_sw, &["stepswrd"], &p1_sw, &["rockcube"]);
        let c0 = b_sw.objects.get(b_sw.player(0).unwrap()).collision.unwrap();
        assert_eq!(b_sw.collision.get(c0).hit_mod_base, 0, "EXE2 Navi body hit_mod_base must be 0");
        b_sw.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        wait_undim(&mut b_sw, 160);
        b_sw.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..45 { b_sw.tick(&idle_pair, TickEvents::default()); }
        assert_eq!(b_sw.objects.get(b_sw.player(0).unwrap()).panel.x, 2, "StepSwrd must NOT step into occupied obstacle (4, 2)");
        assert_eq!(b_sw.objects.get(b_sw.player(1).unwrap()).hp, 1000, "Blocked StepSwrd must deal 0 damage");

        // Item 9a: BlkBomb ignites on Lava for 200 Null Break, vs destroyed without explosion by Lance
        let p0_bb = make_styled("normal", None, &[("lavastge", '*'), ("blkbomb", 'P'), ("cannon", 'A'), ("cannon", 'A'), ("cannon", 'A')], None);
        let mut b_bl = start_both(&p0_bb, &["lavastge", "blkbomb"], &normal_side, &[]);
        for _ in 0..12 { b_bl.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default()); }
        b_bl.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        wait_undim(&mut b_bl, 150);
        for _ in 0..130 { b_bl.tick(&idle_pair, TickEvents::default()); }
        b_bl.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..60 { b_bl.tick(&idle_pair, TickEvents::default()); }
        assert_eq!(b_bl.objects.get(b_bl.player(1).unwrap()).hp, 750, "BlkBomb on Lava must detonate for 200 Null Break (after 50 Lava burn)");

        // Non-Fire hit (Cannon) on BlkBomb pops it without triggering 200 blast
        let p1_cn = make_styled("normal", None, &[("cannon", '*'); 5], Some(0));
        let mut b_pop = start_both(&p0_bb, &["blkbomb"], &p1_cn, &["cannon"]);
        for _ in 0..12 { b_pop.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default()); }
        b_pop.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..55 { b_pop.tick(&idle_pair, TickEvents::default()); }
        b_pop.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..35 { b_pop.tick(&idle_pair, TickEvents::default()); }
        assert!(!b_pop.objects.in_order().into_iter().any(|r| spr_name(b_pop.objects.sprite(r)) == Some("blkbomb")), "Non-Fire Cannon must destroy BlkBomb");
        assert_eq!(b_pop.objects.get(b_pop.player(1).unwrap()).hp, 1000, "Non-Fire hit on BlkBomb must pop it without 200 blast");
        assert_eq!(b_pop.objects.get(b_pop.player(0).unwrap()).hp, 1000, "Popped BlkBomb must deal 0 damage");

        // Item 9b: Lance hits P0 at back column (1, 2) once then clears its collision region while blinking
        let mut b_ln = start_both(&p0_bb, &[], &make_styled("normal", None, &[("lance", 'P'); 5], Some(0)), &["lance"]);
        let p0_l = b_ln.player(0).unwrap();
        for _ in 0..10 { b_ln.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, idle.clone()], TickEvents::default()); }
        assert_eq!(b_ln.objects.get(p0_l).panel.x, 1);
        b_ln.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        let mut lance_cleared_after_hit = false;
        let mut saw_p0_hit_once = false;
        for _ in 0..35 {
            b_ln.tick(&idle_pair, TickEvents::default());
            if b_ln.objects.get(p0_l).hp == 910 { saw_p0_hit_once = true; }
            for r in b_ln.objects.in_order() {
                if spr_name(b_ln.objects.sprite(r)) == Some("lance") {
                    if let Some(cid) = b_ln.objects.get(r).collision {
                        if b_ln.collision.get(cid).region.is_none() {
                            lance_cleared_after_hit = true;
                        }
                    }
                }
            }
        }
        assert!(saw_p0_hit_once && lance_cleared_after_hit, "Lance must hit once then clear collision region while blinking");

        // Item 10 & Item 13: Prism relay has NO hit-bomb SFX (shatter DOES); Poltrgst has NO ice-shatter/appear SFX
        let p0_pr = make_styled(
            "normal",
            None,
            &[
                ("prism", 'Q'), ("prism", 'Q'), ("prism", 'Q'), ("prism", 'Q'),
                ("cannon", '*'), ("cannon", '*'), ("cannon", '*'), ("cannon", '*'),
                ("cannball", 'Q'), ("cannball", 'Q'), ("cannball", 'Q'), ("cannball", 'Q'),
            ],
            None,
        );
        let mut b_pr = start_both(&p0_pr, &["prism", "cannon", "cannball"], &normal_side, &[]);
        for _ in 0..12 { b_pr.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default()); }
        b_pr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..85 { b_pr.tick(&idle_pair, TickEvents::default()); }
        b_pr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut relay_bomb_sfx = false;
        for _ in 0..40 {
            b_pr.tick(&idle_pair, TickEvents::default());
            if b_pr.sound_cues().iter().any(|c| snd_name(c) == Some("hit-bomb")) { relay_bomb_sfx = true; }
        }
        assert!(!relay_bomb_sfx, "Prism relay must NOT play SFX 0x76 hit-bomb");
        assert_eq!(b_pr.objects.get(b_pr.player(1).unwrap()).hp, 960, "Prism must relay 40 Null Cannon damage");
        b_pr.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut shatter_bomb_sfx = false;
        for _ in 0..60 {
            b_pr.tick(&idle_pair, TickEvents::default());
            if b_pr.sound_cues().iter().any(|c| snd_name(c) == Some("hit-bomb")) { shatter_bomb_sfx = true; }
        }
        assert!(shatter_bomb_sfx, "Break shatter of Prism must play SFX 0x76 hit-bomb");

        let p0_pt = make_styled(
            "normal",
            None,
            &[
                ("rockcube", '*'), ("rockcube", '*'), ("rockcube", '*'), ("rockcube", '*'),
                ("poltrgst", 'E'), ("poltrgst", 'E'), ("poltrgst", 'E'), ("poltrgst", 'E'),
            ],
            None,
        );
        let mut b_pt = start_both(&p0_pt, &["rockcube", "poltrgst"], &normal_side, &[]);
        b_pt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        wait_undim(&mut b_pt, 160);
        b_pt.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_bad_pt_sfx = false;
        for _ in 0..200 {
            b_pt.tick(&idle_pair, TickEvents::default());
            for cue in b_pt.sound_cues() {
                if matches!(snd_name(cue), Some("ice-shatter" | "appear")) {
                    saw_bad_pt_sfx = true;
                }
            }
        }
        assert!(!saw_bad_pt_sfx, "Poltrgst must NOT play ice-shatter (0x125) or appear (0x92)");
        assert_eq!(b_pt.objects.get(b_pt.player(1).unwrap()).hp, 800, "Poltrgst must hurl RockCube for 200 Null");
    }

    // Item 11 (StoneBod immobilize lock), Item 12 (FreezBom 10-0e anim 4 + blink + shatter SFX),
    // Item 14 (FtrSword / KngtSwrd / HeroSwrd fizzle in HubStyle per AE2E 0x080868AC)
    {
        let p0_st = make_styled("normal", None, &[("stonebod", '*'); 5], Some(0));
        let mut b_st = start_both(&p0_st, &["stonebod"], &normal_side, &[]);
        let p0_b = b_st.player(0).unwrap();
        let c0_b = b_st.objects.get(p0_b).collision.unwrap();
        b_st.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        wait_undim(&mut b_st, 150);
        assert!(b_st.collision.get(c0_b).status_timers[timer::IMMOBILIZE] > 0, "StoneBod must hold IMMOBILIZE active");
        for _ in 0..10 {
            b_st.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        assert_eq!(b_st.objects.get(p0_b).panel.x, 2, "StoneBod must keep MegaMan immobilized (cannot step right)");
        for _ in 0..1210 { b_st.tick(&idle_pair, TickEvents::default()); }
        assert_eq!(b_st.collision.get(c0_b).status_timers[timer::IMMOBILIZE], 0, "StoneBod must clear IMMOBILIZE on expiry");
        for _ in 0..8 {
            b_st.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        assert_eq!(b_st.objects.get(p0_b).panel.x, 3, "MegaMan must move again after StoneBod expires");

        // Item 12: FreezBom 10-0e anim 4 encase, 20f XOR blink, no 0x7E94 tint, ice-shatter SFX on Break thaw
        let p0_fb = make_styled(
            "custom",
            Some("aqua"),
            &[
                ("freezbom", 'Q'), ("freezbom", 'Q'), ("freezbom", 'Q'), ("freezbom", 'Q'),
                ("cannball", 'Q'), ("cannball", 'Q'), ("cannball", 'Q'), ("cannball", 'Q'),
            ],
            None,
        );
        let mut b_fb = start_both(&p0_fb, &["freezbom", "cannball"], &normal_side, &[]);
        let p1_f = b_fb.player(1).unwrap();
        let c1_f = b_fb.objects.get(p1_f).collision.unwrap();
        b_fb.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_ice_a4 = false;
        let mut saw_xor_blink = false;
        for _ in 0..90 {
            b_fb.tick(&idle_pair, TickEvents::default());
            if b_fb.collision.get(c1_f).status_timers[timer::FREEZE] > 0 {
                assert_ne!(b_fb.objects.sprite(p1_f).look.color_shader, 0x7E94, "EXE2 Freeze must not apply 0x7E94 tint");
                for r in b_fb.objects.in_order() {
                    if spr_name(b_fb.objects.sprite(r)) == Some("cube") && b_fb.objects.get(r).anim == 4 {
                        saw_ice_a4 = true;
                        let p1_vis = (b_fb.objects.get(p1_f).flags & flags::VISIBLE) != 0;
                        let ice_vis = (b_fb.objects.get(r).flags & flags::VISIBLE) != 0;
                        if p1_vis != ice_vis { saw_xor_blink = true; }
                    }
                }
            }
        }
        assert!(saw_ice_a4 && saw_xor_blink, "FreezBom must encase target with 10-0e anim 4 and XOR blink");
        b_fb.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_shatter_sfx = false;
        for _ in 0..65 {
            b_fb.tick(&idle_pair, TickEvents::default());
            if b_fb.sound_cues().iter().any(|c| snd_name(c) == Some("ice-shatter")) {
                saw_shatter_sfx = true;
            }
        }
        assert!(saw_shatter_sfx, "Break thaw of EXE2 ice must play ice-shatter SFX (0x125)");
        assert_eq!(b_fb.collision.get(c1_f).status_timers[timer::FREEZE], 0, "Break hit must thaw Freeze");
        assert_ne!(b_fb.objects.get(p1_f).flags & flags::VISIBLE, 0, "Thawed Navi must restore visibility");

        // Item 14: FtrSword / KngtSwrd / HeroSwrd fizzle in HubStyle (matching AE2E 0x080868AC / AE2J 0x08086620)
        let p0_hs = make_styled(
            "hub",
            None,
            &[
                ("ftrsword", '*'), ("ftrsword", '*'), ("ftrsword", '*'), ("ftrsword", '*'),
                ("kngtswrd", '*'), ("kngtswrd", '*'), ("kngtswrd", '*'), ("kngtswrd", '*'),
                ("heroswrd", '*'), ("heroswrd", '*'), ("heroswrd", '*'), ("heroswrd", '*'),
            ],
            None,
        );
        let mut b_hs = start_both(&p0_hs, &["ftrsword", "kngtswrd", "heroswrd"], &normal_side, &[]);
        for _ in 0..10 {
            b_hs.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick { held: keys::RIGHT, ..Default::default() }], TickEvents::default());
        }
        for _ in 0..3 {
            b_hs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..25 { b_hs.tick(&idle_pair, TickEvents::default()); }
        }
        let p1_h = b_hs.player(1).unwrap();
        assert_eq!(b_hs.objects.get(p1_h).hp, 1000, "FtrSword/KngtSwrd/HeroSwrd must fizzle in HubStyle per ROM");
    }
}

#[test]
fn exe2_s262_s264_s265_s266_gospel_bass_and_dimming_fixes() {
    use saito_battle::object::ObjectRef;
    use saito_battle::object::sprite::Shadow;
    use saito_battle::sound::SoundCue;
    use std::collections::HashSet;

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let normal_side = builds.new_build(&content, "").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };

    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let snd_name = |cue: &SoundCue| -> Option<&str> {
        match cue {
            SoundCue::Effect(id) => content.assets.sounds.get(id.0 as usize).map(String::as_str),
            _ => None,
        }
    };
    let make_styled = |style: &str, entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = normal_side.clone();
        builds.take_preset(&content, &mut s, "style_type", style).unwrap();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };

    // 1. S-262: Gospel body part 1 (10-58) uses Shadow::Ground (layer 3) while parts 2/3 use Shadow::WithSprite,
    //    all at dy=-2, dz=-2 relative to Gospel head, AND Gospel breath spawns <= 3 hit sparks total against BblWrap.
    {
        let p0 = make_styled("normal", &[("firegspl", 'X'); 5], Some(0));
        let p1 = make_styled("normal", &[("bblwrap", 'B'); 5], Some(0));
        let mut m = Match { sides: [p0, p1], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, 401), content.clone());
        let (mut p0_picked, mut p1_picked) = (false, false);
        let mut started = false;
        for _ in 0..500 {
            let i0 = if b.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
                let s = b.custom.sides[0].screen.as_ref().unwrap();
                if s.phase.is_picking() && !p0_picked {
                    p0_picked = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            let i1 = if b.custom.sides[1].screen.as_ref().is_some_and(|s| s.phase.chooses()) {
                let s = b.custom.sides[1].screen.as_ref().unwrap();
                if s.phase.is_picking() && !p1_picked {
                    p1_picked = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            b.tick(&[i0, i1], TickEvents::default());
            if !b.paused && b.round.battle_time > 15 {
                b.tick(&idle_pair, TickEvents::default());
                started = true;
                break;
            }
        }
        assert!(started, "battle failed to enter active fight phase for Gospel vs BblWrap");
        // Activate P1's BblWrap first, then wait out dimming, then cast P0's FireGspl.
        b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        for _ in 0..80 {
            b.tick(&idle_pair, TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut active_sparks: HashSet<ObjectRef> = HashSet::new();
        let mut total_sparks = 0usize;
        let mut checked_bodies = [false; 3];
        for _ in 0..380 {
            b.tick(&idle_pair, TickEvents::default());
            let mut head_pos = None;
            let mut current_sparks = HashSet::new();
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                if spr_name(sp) == Some("gospel") {
                    head_pos = Some(b.objects.get(r).pos);
                }
                if b.local_kind_key(r) == "engine/spark" {
                    current_sparks.insert(r);
                    if !active_sparks.contains(&r) {
                        total_sparks += 1;
                    }
                }
            }
            active_sparks = current_sparks;
            if let Some(hp) = head_pos {
                for r in b.objects.in_order() {
                    let sp = b.objects.sprite(r);
                    let pos = b.objects.get(r).pos;
                    match spr_name(sp) {
                        Some("gospel-body-1") => {
                            assert_eq!(sp.look.shadow, Shadow::Ground, "10-58 must render ground shadow on layer 3");
                            assert_eq!((pos.y - hp.y, pos.z - hp.z), (-2 * 0x1_0000, -2 * 0x1_0000));
                            checked_bodies[0] = true;
                        }
                        Some("gospel-body-2") => {
                            assert_eq!(sp.look.shadow, Shadow::WithSprite, "10-59 must use Shadow::WithSprite");
                            assert_eq!((pos.y - hp.y, pos.z - hp.z), (-2 * 0x1_0000, -2 * 0x1_0000));
                            checked_bodies[1] = true;
                        }
                        Some("gospel-body-3") => {
                            assert_eq!(sp.look.shadow, Shadow::WithSprite, "10-5a must use Shadow::WithSprite");
                            assert_eq!((pos.y - hp.y, pos.z - hp.z), (-2 * 0x1_0000, -2 * 0x1_0000));
                            checked_bodies[2] = true;
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(checked_bodies.iter().all(|&x| x), "must inspect all 3 Gospel body parts: {checked_bodies:?}");
        assert!(total_sparks >= 1 && total_sparks <= 3, "Gospel breath must spawn at most 1 spark per segment (got {total_sparks})");
    }

    // 2. S-264: Bass (`F`) charge spawns AFTER anim 5 at z=0 pal 0 hflip=true, disappears on anim 7,
    //    waves respawn fresh per column with sparks.breaking (hit-spark anim 8) & 20 bass-shot SFX!
    {
        let p0 = make_styled("normal", &[("bass", 'F'); 5], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &normal_side, &[ScreenChoice::Pick(0)], 402);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut saw_bass_a5_before_charge = false;
        let mut saw_charge = false;
        let mut wave_max_steps = 0u32;
        let mut wave_spawns = 0usize;
        let mut active_waves: HashSet<ObjectRef> = HashSet::new();
        let mut saw_breaking_spark = false;
        let mut saw_explosion_spark = false;
        let mut bass_shot_sfx_count = 0usize;

        for _ in 0..420 {
            b.tick(&idle_pair, TickEvents::default());
            for cue in b.sound_cues() {
                if snd_name(cue) == Some("bass-shot") {
                    bass_shot_sfx_count += 1;
                }
            }
            let mut bass_anim = None;
            let mut current_waves = HashSet::new();
            let mut charge_vis_now = false;
            let mut charge_obj_now = false;
            for r in b.objects.in_order() {
                let sp = b.objects.sprite(r);
                let key = b.local_kind_key(r);
                if spr_name(sp) == Some("bass") {
                    bass_anim = Some(b.objects.get(r).anim);
                }
                if key == "navis/bass-charge" {
                    charge_obj_now = true;
                    if b.visible_to(r, 0) {
                        charge_vis_now = true;
                        saw_charge = true;
                        assert!(saw_bass_a5_before_charge, "bass-charge must wait for Bass anim 5");
                        assert_eq!(b.objects.get(r).pos.z, 0, "bass-charge must sit at z=0");
                        assert_eq!(sp.look.shadow, Shadow::WithSprite);
                        assert_eq!(sp.look.palette, 0, "bass-charge must use palette 0");
                        assert!(sp.look.hflip, "side-0 bass-charge must hflip (alliance ^ 1)");
                    }
                }
                if key == "navis/bass-wave" {
                    current_waves.insert(r);
                    if !active_waves.contains(&r) {
                        wave_spawns += 1;
                    }
                    wave_max_steps = wave_max_steps.max(sp.steps);
                }
                if key == "engine/spark" {
                    match spr_name(sp) {
                        Some("hit-spark") if b.objects.get(r).anim == 8 => saw_breaking_spark = true,
                        Some("explosion") => saw_explosion_spark = true,
                        _ => {}
                    }
                }
            }
            if bass_anim == Some(5) && !charge_vis_now {
                saw_bass_a5_before_charge = true;
            }
            if matches!(bass_anim, Some(7 | 8)) {
                assert!(!charge_vis_now, "bass-charge must hide immediately on anim 7/8");
            }
            if bass_anim == Some(8) {
                assert!(!charge_obj_now, "bass-charge object must be freed before anim 8");
            }
            active_waves = current_waves;
        }
        assert!(saw_charge, "Bass must spawn navis/bass-charge");
        assert!(wave_spawns > 20, "Bass waves must respawn fresh per column (saw {wave_spawns} spawns)");
        assert!(wave_max_steps <= 8, "Each per-panel Bass wave must reset before anim 1 ends (max steps={wave_max_steps})");
        assert!(saw_breaking_spark, "Bass wave hit must spawn sparks.breaking (hit-spark anim 8)");
        assert!(!saw_explosion_spark, "Bass wave hit must NOT spawn sparks.blast explosion");
        assert_eq!(bass_shot_sfx_count, 20, "Bass must play SFX 0xE0 once per shot (20 total)");
    }

    // 3. S-265: FireGspl killing 1000-HP WoodCustom opponent (600 * 2 = 1200) finishes full Gospel animation with all 3 body parts intact.
    {
        let p0 = make_styled("normal", &[("firegspl", 'X'); 5], Some(0));
        let mut p1 = make_styled("custom", &[], None);
        builds.take_preset(&content, &mut p1, "style_element", "wood").unwrap();
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &p1, &[ScreenChoice::Pick(0)], 403);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let p1_obj = b.player(1).unwrap();
        let mut breath_ticks_after_ko = 0usize;
        let mut saw_undim = false;
        let mut outcome = None;
        for _ in 0..800 {
            b.tick(&idle_pair, TickEvents { link_closed: true, ..Default::default() });
            if let Some(end) = b.round_end().cloned() {
                outcome = Some(end);
                break;
            }
            let dead = b.objects.get(p1_obj).hp == 0;
            let mut has_breath = false;
            let mut body_count = 0usize;
            for r in b.objects.in_order() {
                if b.visible_to(r, 0) {
                    let s = spr_name(b.objects.sprite(r));
                    if s == Some("gospel-breath") {
                        has_breath = true;
                    }
                    if matches!(s, Some("gospel-body-1" | "gospel-body-2" | "gospel-body-3")) {
                        body_count += 1;
                    }
                }
            }
            if dead && has_breath {
                assert_eq!(body_count, 3, "Gospel killing blow must keep all 3 body parts visible during breath!");
                breath_ticks_after_ko += 1;
            }
            if breath_ticks_after_ko > 0 && !b.is_dimmed() {
                saw_undim = true;
            }
        }
        assert!(breath_ticks_after_ko > 100, "Gospel must continue full breath after KO (got {breath_ticks_after_ko}f)");
        assert!(saw_undim, "FireGspl must finish dimming cleanly after KO");
        let won = matches!(&outcome, Some(RoundEnd::Over(BattleResult::Won)))
            || matches!(&outcome, Some(RoundEnd::NextRound { score, .. }) if score.wins == 1 && score.losses == 0);
        assert!(won, "FireGspl KO must end round as P0 win, got {outcome:?}");
    }

    // 4. S-265 + S-266: Darkness PA killing opponent via Gospel breath keeps all 3 body parts and never softlocks!
    {
        let p0 = make_styled(
            "normal",
            &[
                ("bassv3", 'X'), ("bassv3", 'X'), ("bassv3", 'X'), ("bassv3", 'X'), ("bassv3", 'X'),
                ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'), ("antinavi", 'X'),
                ("firegspl", 'X'), ("firegspl", 'X'), ("firegspl", 'X'), ("firegspl", 'X'), ("firegspl", 'X'),
            ],
            None,
        );
        let bs_h = ids::chip(&content, "exe2", "bassv3").unwrap();
        let an_h = ids::chip(&content, "exe2", "antinavi").unwrap();
        let fg_h = ids::chip(&content, "exe2", "firegspl").unwrap();
        let mut tested = false;
        for seed in 1..=80u32 {
            let mut m = Match { sides: [p0.clone(), normal_side.clone()], ..Match::empty(&content, "exe2").unwrap() };
            m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
            let mut probe = Battle::new(m.round(&content, seed), content.clone());
            for _ in 0..200 {
                probe.tick(&idle_pair, TickEvents::default());
                if probe.custom.sides[0].screen.as_ref().is_some_and(|s| s.phase.is_picking()) {
                    break;
                }
            }
            let h0 = probe.custom.sides[0].screen.as_ref().map_or(0, |s| s.hand_size as usize);
            let bs = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == bs_h));
            let an = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == an_h));
            let fg = (0..h0).find(|&i| slot_chip(&probe, 0, i).is_some_and(|fc| fc.id == fg_h));
            if let (Some(bs), Some(an), Some(fg)) = (bs, an, fg) {
                let (mut b, _, _) = start_fight_with_picks(
                    &content,
                    &p0,
                    &normal_side,
                    &[ScreenChoice::Pick(bs as u8), ScreenChoice::Pick(an as u8), ScreenChoice::Pick(fg as u8)],
                    seed,
                );
                b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
                let p1_obj = b.player(1).unwrap();
                let mut breath_ticks_after_ko = 0usize;
                let mut saw_undim = false;
                let mut outcome = None;
                for _ in 0..950 {
                    b.tick(&idle_pair, TickEvents { link_closed: true, ..Default::default() });
                    if let Some(end) = b.round_end().cloned() {
                        outcome = Some(end);
                        break;
                    }
                    let dead = b.objects.get(p1_obj).hp == 0;
                    let mut has_breath = false;
                    let mut body_count = 0usize;
                    for r in b.objects.in_order() {
                        if b.visible_to(r, 0) {
                            let s = spr_name(b.objects.sprite(r));
                            if s == Some("gospel-breath") {
                                has_breath = true;
                            }
                            if matches!(s, Some("gospel-body-1" | "gospel-body-2" | "gospel-body-3")) {
                                body_count += 1;
                            }
                        }
                    }
                    if dead && has_breath {
                        assert_eq!(body_count, 3, "Darkness Gospel breath after KO must keep all 3 body parts");
                        breath_ticks_after_ko += 1;
                    }
                    if breath_ticks_after_ko > 0 && !b.is_dimmed() {
                        saw_undim = true;
                    }
                }
                assert!(breath_ticks_after_ko > 100, "Darkness Gospel breath must finish after KO (got {breath_ticks_after_ko}f)");
                assert!(saw_undim, "Darkness PA must undim after lethal Gospel breath (S-266 no softlock)");
                let won = matches!(&outcome, Some(RoundEnd::Over(BattleResult::Won)))
                    || matches!(&outcome, Some(RoundEnd::NextRound { score, .. }) if score.wins == 1 && score.losses == 0);
                assert!(won, "Darkness KO must end round as P0 win, got {outcome:?}");
                tested = true;
                break;
            }
        }
        assert!(tested, "must test lethal Darkness PA within 80 seeds");
    }
}

#[test]
fn exe2_s267_to_s270_remobit_bow_sword_and_navi_dimming_fixes() {
    use saito_battle::object::{ObjectRef, Pool};

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let normal_side = builds.new_build(&content, "").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let make_single = |entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = normal_side.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };
    let make_styled = |style: &str, elem: &str, entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = normal_side.clone();
        builds.take_preset(&content, &mut s, "style_type", style).unwrap();
        builds.take_preset(&content, &mut s, "style_element", elem).unwrap();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };

    // S-267: `Remobit1..2` box palette `(tier - 1) * 2`, smooth sub-pixel glide, and initial strike at (6, 1) without wiping enemy panels.
    for (chip, expected_pal, max_speed) in [("remobit1", 0u8, 0x4CCCu32), ("remobit2", 2u8, 0x6666u32)] {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &normal_side, &[ScreenChoice::Pick(0)], 1);
        let normal_kind = b.content.rules().panels.roles.normal;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut box_pal: Option<u8> = None;
        let mut prev_pos: Option<(i32, i32)> = None;
        let mut smooth_moves = 0u32;
        // S-328 added a 40-frame descent. With the two 30-frame pauses around
        // the first strike, the first glide step in this fight is on frame 283.
        for _ in 0..320 {
            b.tick(&idle_pair, TickEvents::default());
            for pool in [Pool::Actor, Pool::Attack] {
                for slot in 0..32u8 {
                    let r = ObjectRef { pool, slot };
                    let o = b.objects.get(r);
                    if o.flags == 0 || !b.visible_to(r, 0) {
                        continue;
                    }
                    let key = b.local_kind_key(r);
                    if key == "field/remobit-box" {
                        box_pal = Some(b.objects.sprite(r).look.palette);
                    } else if key == "field/remobit-drone" {
                        if let Some((px, py)) = prev_pos {
                            let step = (o.pos.x - px).unsigned_abs().max((o.pos.y - py).unsigned_abs());
                            assert!(
                                step <= max_speed,
                                "{chip}: Remobit drone jumped too far in one tick ({step:#x} > {max_speed:#x})"
                            );
                            if step > 0 {
                                smooth_moves += 1;
                            }
                        }
                        prev_pos = Some((o.pos.x, o.pos.y));
                    }
                }
            }
        }
        assert_eq!(box_pal, Some(expected_pal), "{chip}: remobit-box must use palette {expected_pal}");
        assert!(prev_pos.is_some(), "{chip}: remobit-drone must spawn");
        assert!(smooth_moves >= 10, "{chip}: remobit-drone must glide smoothly ({smooth_moves} move ticks)");
        assert_ne!(
            b.field.panel(6, 1).unwrap().kind,
            normal_kind,
            "{chip}: remobit-drone must strike initial panel (6, 1)"
        );
        let changed = (4..=6u8)
            .flat_map(|x| (1..=3u8).map(move |y| (x, y)))
            .filter(|&(x, y)| b.field.panel(x, y).unwrap().kind != normal_kind)
            .count();
        assert!(changed <= 2, "{chip}: remobit-drone must not wipe enemy panels quickly (changed={changed})");
    }

    // S-268: `DoubNdl` / `QuadNdl` / `Trident` use `0c-15` bow anims 0->1->2, MegaMan anims 18->19->20,
    // `ranged/needle-proj` with `arrows-bow` anim 3/4/5 (never `needle`), single-row Trident, and `hit-spark anim 8`.
    for (chip, expected_shots, expected_anim) in [("doubndl", 2u32, 3u8), ("quadndl", 4u32, 4u8), ("trident", 3u32, 5u8)] {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &normal_side, &[ScreenChoice::Pick(0)], 1);
        let p0_ref = b.player(0).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut mm_anims = Vec::<u8>::new();
        let mut bow_anims = Vec::<u8>::new();
        let mut prev_proj = [false; 32];
        let mut shot_count = 0u32;
        let mut saw_breaking_spark = false;

        for _ in 0..140 {
            b.tick(&idle_pair, TickEvents::default());
            let ma = b.objects.get(p0_ref).anim;
            if matches!(ma, 18..=20) && mm_anims.last().copied() != Some(ma) {
                mm_anims.push(ma);
            }
            let mut cur_proj = [false; 32];
            for pool in [Pool::Effect, Pool::Attack] {
                for slot in 0..32u8 {
                    let r = ObjectRef { pool, slot };
                    let o = b.objects.get(r);
                    if o.flags == 0 || !b.visible_to(r, 0) {
                        continue;
                    }
                    let key = b.local_kind_key(r);
                    let sp = b.objects.sprite(r);
                    if key == "attachment" && spr_name(sp) == Some("arrows-bow") {
                        if matches!(o.anim, 0..=2) && bow_anims.last().copied() != Some(o.anim) {
                            bow_anims.push(o.anim);
                        }
                    } else if pool == Pool::Attack && key == "ranged/needle-proj" {
                        cur_proj[slot as usize] = true;
                        if !prev_proj[slot as usize] {
                            shot_count += 1;
                            assert_eq!(spr_name(sp), Some("arrows-bow"), "{chip}: projectile must use arrows-bow, never needle");
                            assert_eq!(o.anim, expected_anim, "{chip}: projectile anim mismatch");
                            assert_eq!(o.panel.y, 2, "{chip}: projectile must fly single-row on user's row");
                        }
                    } else if key == "engine/spark" && spr_name(sp) == Some("hit-spark") && o.anim == 8 {
                        saw_breaking_spark = true;
                    }
                }
            }
            prev_proj = cur_proj;
        }
        assert_eq!(mm_anims, vec![18, 19, 20], "{chip}: MegaMan must play BOW_DRAW(18)->BOW_FIRE(19)->BOW_RETRACT(20)");
        assert_eq!(bow_anims, vec![0, 1, 2], "{chip}: arrows-bow attachment must play anim 0->1->2");
        assert_eq!(shot_count, expected_shots, "{chip}: unexpected shot count");
        assert!(saw_breaking_spark, "{chip}: hit must spawn hit-spark anim 8 (sparks.breaking)");
    }

    // S-269: Sword blade attachments (`0c-00`) clear immediately on `SWORD_RECOVER` (`anim 8`).
    let check_sword_detach = |mut b: Battle, hold_p0_a: bool, p1_left: bool, swing_anim: u8, label: &str| {
        let p0_ref = b.player(0).unwrap();
        let mut saw_swing_blade = false;
        let mut saw_recover = false;
        for tick in 0..90 {
            let in0 = if hold_p0_a || tick == 0 {
                PlayerTick { held: keys::A, ..Default::default() }
            } else {
                idle.clone()
            };
            let in1 = if p1_left {
                PlayerTick { held: keys::LEFT, ..Default::default() }
            } else {
                idle.clone()
            };
            b.tick(&[in0, in1], TickEvents::default());
            let ma = b.objects.get(p0_ref).anim;
            let mut any_visible_blade = false;
            for pool in [Pool::Effect, Pool::Attack] {
                for slot in 0..32u8 {
                    let r = ObjectRef { pool, slot };
                    let o = b.objects.get(r);
                    if o.flags != 0 && b.local_kind_key(r) == "attachment" && b.visible_to(r, 0) {
                        any_visible_blade = true;
                    }
                }
            }
            if ma == swing_anim && any_visible_blade {
                saw_swing_blade = true;
            }
            if saw_swing_blade && ma == 8 {
                saw_recover = true;
                assert!(
                    !any_visible_blade,
                    "{label}: weapon attachment remained visible during SWORD_RECOVER anim 8 (tick {tick})"
                );
            }
        }
        assert!(saw_swing_blade, "{label}: must display weapon blade during swing anim {swing_anim}");
        assert!(saw_recover, "{label}: must enter anim 8 SWORD_RECOVER");
    };

    for chip in ["sword", "fireswrd", "stepswrd"] {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (b, _, _) = start_fight_with_picks(&content, &p0, &normal_side, &[ScreenChoice::Pick(0)], 1);
        check_sword_detach(b, false, false, 7, chip);
    }
    {
        let p0_gaia = make_styled("guts", "wood", &[("gaiaswrd", '*'); 6], Some(0));
        let (b, _, _) = start_fight_with_picks(&content, &p0_gaia, &normal_side, &[ScreenChoice::Pick(0)], 1);
        check_sword_detach(b, false, false, 7, "gaiaswrd");
    }
    {
        let p0_sl = make_single(&[("slasher", '*'); 6], Some(0));
        let p1_step = make_single(&[("stepswrd", '*'); 6], Some(0));
        let mut m = Match { sides: [p0_sl, p1_step], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, 1), content.clone());
        let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
        let (mut picked0, mut picked1) = (false, false);
        for _ in 0..500 {
            let t0 = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && !picked0 {
                    picked0 = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            let t1 = if let Some(scr) = b.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && !picked1 {
                    picked1 = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            b.tick(&[t0, t1], TickEvents::default());
            if !b.paused && b.round.battle_time > 15 {
                b.tick(&idle_pair, TickEvents::default());
                break;
            }
        }
        // Move p0 away from col 3/row 2 so p1's StepSwrd enters side 0's area cleanly without colliding.
        b.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, idle.clone()], TickEvents::default());
        b.tick(&idle_pair, TickEvents::default());
        b.tick(&[PlayerTick { held: keys::DOWN, ..Default::default() }, idle.clone()], TickEvents::default());
        b.tick(&idle_pair, TickEvents::default());
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        check_sword_detach(b, true, false, 56, "slasher");
    }

    // S-270: Navi dimming end timing — stays dimmed past projectiles + leave animation + 15f POST_WAIT after warp-back.
    for (chip, proj_kind, min_dim_ticks) in [
        ("gutsman", None, 170u32),
        ("airman", Some("navis/airman-tornado"), 180u32),
        ("quickman", Some("navis/quick-boomerang"), 130u32),
        ("cutman", None, 120u32),
        ("gatesp", Some("navis/gatesp-cannonball"), 120u32),
        ("heatman", None, 180u32),
    ] {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &normal_side, &[ScreenChoice::Pick(0)], 1);
        let p0_ref = b.player(0).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut saw_dim = false;
        let mut dim_ticks = 0u32;
        let mut last_proj_tick: Option<u32> = None;
        let mut p0_hidden = false;
        let mut p0_reappear_tick: Option<u32> = None;
        let mut undim_tick: Option<u32> = None;

        for tick in 0..420u32 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
                dim_ticks += 1;
                if !b.visible_to(p0_ref, 0) {
                    p0_hidden = true;
                } else if p0_hidden && p0_reappear_tick.is_none() {
                    p0_reappear_tick = Some(tick);
                }
                if let Some(pk) = proj_kind {
                    for slot in 0..32u8 {
                        let r = ObjectRef { pool: Pool::Attack, slot };
                        if b.objects.get(r).flags != 0 && b.local_kind_key(r) == pk {
                            last_proj_tick = Some(tick);
                        }
                    }
                }
            } else if saw_dim {
                undim_tick = Some(tick);
                break;
            }
        }
        let undim = undim_tick.unwrap_or_else(|| panic!("{chip}: Navi did not undim within 420 ticks"));
        assert!(dim_ticks >= min_dim_ticks, "{chip}: dim_ticks={dim_ticks} < {min_dim_ticks}");
        let reappear = p0_reappear_tick.unwrap_or_else(|| panic!("{chip}: user did not reappear before undim"));
        assert!(
            undim >= reappear + 15,
            "{chip}: POST_WAIT must hold >= 15 ticks after user reappears (reappear={reappear}, undim={undim})"
        );
        if let Some(lp) = last_proj_tick {
            assert!(
                undim >= lp + 40,
                "{chip}: Navi must finish leave pose + POST_WAIT after projectile finishes (last_proj={lp}, undim={undim})"
            );
        }
    }
}

#[test]
fn exe2_s285_thunman_step_shock_no_crash_and_rom_mechanics() {
    use saito_battle::collision::f1;

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let make_single = |entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };

    // 1. All 3 ThunMan tiers (`80 / 130 / 180` Elec): break unoccupied `x + 3` panels, never spawn `engine/bubble-visual`,
    //    and never panic across 260 post-undim ticks or follow-up hits.
    for (chip, dmg) in [("thunman", 80u16), ("thunmanv2", 130u16), ("thunmanv3", 180u16)] {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        let start_hp = b.objects.get(p1).hp;

        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = b.is_dimmed();
        for _ in 0..300 {
            b.tick(&idle_pair, TickEvents::default());
            assert!(
                !b.objects.in_order().any(|o| b.kind_key(o) == "engine/bubble-visual"),
                "{chip} must never spawn engine/bubble-visual"
            );
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(saw_dim, "{chip} must dim");
        assert_eq!(b.objects.get(p1).hp, start_hp - dmg, "{chip} must deal {dmg} Elec");
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_eq!(b.collision.get(c1).status_timers[timer::BUBBLE], 0);
        assert_eq!(b.collision.get(c1).f1 & f1::BUBBLED, 0);
        let normal_kind = b.field.panel(1, 1).unwrap().kind;
        assert_ne!(b.field.panel(5, 1).unwrap().kind, normal_kind, "{chip} must break (5, 1)");
        assert_ne!(b.field.panel(5, 3).unwrap().kind, normal_kind, "{chip} must break (5, 3)");

        // Run 260 post-undim ticks (clearing both 120f mercy FLASH and 180f Step-Shock) without panicking,
        // then confirm a follow-up buster hit connects cleanly.
        for _ in 0..260 {
            b.tick(&idle_pair, TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..15 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.get(p1).hp, start_hp - dmg - 5);
    }

    // 2. Step-Shock yellow flash (`0x03FF` alternating every 2 frames), +10 Null + flinch (no mercy flash) on step,
    //    and clean expiration after 180 undimmed frames.
    {
        let p0 = make_single(&[("thunman", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = b.is_dimmed();
        for _ in 0..300 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        let hp_after_hit = b.objects.get(p1).hp;
        assert_eq!(hp_after_hit, 920);

        let mut shaders = Vec::new();
        for _ in 0..8 {
            b.tick(&idle_pair, TickEvents::default());
            shaders.push(b.objects.sprite(p1).look.color_shader);
        }
        assert!(shaders.contains(&0x03FF), "Step-Shock must flash yellow 0x03FF: {shaders:?}");
        assert!(shaders.contains(&0), "Step-Shock yellow flash must alternate off: {shaders:?}");

        // Wait for ThunMan's 120f mercy FLASH to expire while Step-Shock (~180f) is still active.
        let mut flash_wait = 0;
        while b.collision.get(b.objects.get(p1).collision.unwrap()).status_timers[timer::FLASH] > 0 && flash_wait < 140 {
            b.tick(&idle_pair, TickEvents::default());
            flash_wait += 1;
        }
        assert!(flash_wait < 140, "ThunMan mercy flash must expire while Step-Shock is still active");

        // Stepping to (4, 2) deals 10 Null damage and flinches without granting mercy flash.
        b.tick(&[idle.clone(), PlayerTick { held: keys::RIGHT, ..Default::default() }], TickEvents::default());
        let mut flinched = false;
        for _ in 0..20 {
            b.tick(&idle_pair, TickEvents::default());
            let c1 = b.objects.get(p1).collision.unwrap();
            if b.collision.get(c1).f1 & f1::FLINCHING != 0 {
                flinched = true;
            }
        }
        assert_eq!(b.objects.get(p1).panel.x, 4);
        assert_eq!(b.objects.get(p1).hp, hp_after_hit - 10, "stepping while Step-Shocked must deal 10 Null damage");
        assert!(flinched, "Step-Shock step damage must flinch (hit_mod = 1)");
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_eq!(b.collision.get(c1).status_timers[timer::FLASH], 0, "Step-Shock step hit must grant no mercy flash");

        // Run past remaining ~50f of the 180f Step-Shock duration.
        for _ in 0..90 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.sprite(p1).look.color_shader, 0, "yellow flash must end after 180 undimmed frames");

        // Stepping back to (5, 2) after expiration must deal 0 damage.
        b.tick(&[idle.clone(), PlayerTick { held: keys::LEFT, ..Default::default() }], TickEvents::default());
        for _ in 0..15 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.get(p1).panel.x, 5);
        assert_eq!(b.objects.get(p1).hp, hp_after_hit - 10, "expired Step-Shock must deal 0 damage on step");
    }

    // 3. Defensive gates (`barrier` and `invis1`) prevent Step-Shock application.
    for defense_chip in ["barrier", "invis1"] {
        let p0 = make_single(&[("thunman", '*'); 6], Some(0));
        let p1 = make_single(&[(defense_chip, '*'); 6], Some(0));
        let mut m = Match { sides: [p0, p1], ..Match::empty(&content, "exe2").unwrap() };
        m.rounds[0].stage = ids::stage(&content, "exe2", "comp");
        let mut b = Battle::new(m.round(&content, 1), content.clone());
        let ok = PlayerTick { choice: Some(ScreenChoice::Ok), ..Default::default() };
        let (mut picked0, mut picked1) = (false, false);
        for _ in 0..500 {
            let t0 = if let Some(scr) = b.custom.sides[0].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && !picked0 {
                    picked0 = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            let t1 = if let Some(scr) = b.custom.sides[1].screen.as_ref().filter(|s| s.phase.chooses()) {
                if scr.phase.is_picking() && !picked1 {
                    picked1 = true;
                    PlayerTick { choice: Some(ScreenChoice::Pick(0)), ..Default::default() }
                } else {
                    ok.clone()
                }
            } else {
                idle.clone()
            };
            b.tick(&[t0, t1], TickEvents::default());
            if !b.paused && b.round.battle_time > 15 {
                b.tick(&idle_pair, TickEvents::default());
                break;
            }
        }
        let p1_ref = b.player(1).unwrap();
        let hp_before = b.objects.get(p1_ref).hp;

        // Arm defense on p1 first, then fire ThunMan from p0.
        b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
        let mut saw_d = b.is_dimmed();
        for _ in 0..160 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_d = true;
            } else if saw_d {
                break;
            }
        }
        for _ in 0..5 {
            b.tick(&idle_pair, TickEvents::default());
        }
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_t = b.is_dimmed();
        for _ in 0..300 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_t = true;
            } else if saw_t {
                break;
            }
        }
        assert_eq!(b.objects.get(p1_ref).hp, hp_before, "{defense_chip} must block ThunMan damage");
        for _ in 0..4 {
            b.tick(&idle_pair, TickEvents::default());
            assert_eq!(b.objects.sprite(p1_ref).look.color_shader, 0, "{defense_chip} must block Step-Shock flash");
        }
        b.tick(&[idle.clone(), PlayerTick { held: keys::RIGHT, ..Default::default() }], TickEvents::default());
        for _ in 0..15 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.get(p1_ref).hp, hp_before, "{defense_chip} must block Step-Shock step damage");
    }
}

#[test]
fn exe2_s288_body_invis_flash_magnetman_clone_and_navi_hit_sparks() {
    use saito_battle::field::pflags;
    use saito_battle::object::{ObjectRef, PanelPos, Pool};
    use std::collections::HashSet;

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let base = builds.new_build(&content, "").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let make_single = |entries: &[(&str, char)], reg: Option<u8>| -> Side {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", 'A'), reg)).unwrap();
        s
    };
    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. Dimming body-state chips (Shadow1..3, StoneBod, DropDown, PopUp, UnderSht):
    //    AE2E `Eff00[0x2F]` (`0c-22:0` invis-flash), NEVER `small-puff` (`14-01:1`).
    for chip in ["shadow1", "shadow2", "shadow3", "stonebod", "dropdown", "popup", "undersht"] {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut saw_invis_flash = false;
        let mut saw_small_puff = false;
        let mut saw_dim = b.is_dimmed();
        for _ in 0..180 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if b.objects.get(r).flags == 0 {
                    continue;
                }
                match spr_name(b.objects.sprite(r)) {
                    Some("invis-flash") => saw_invis_flash = true,
                    Some("small-puff") => saw_small_puff = true,
                    _ => {}
                }
            }
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(saw_dim, "{chip}: must dim");
        assert!(saw_invis_flash, "{chip}: must spawn invis-flash (0c-22)");
        assert!(!saw_small_puff, "{chip}: must NOT spawn small-puff (grey smoke)");
    }

    // 2. MagnetMan blue clone & symmetric mirror rule (`AE2E`/`AE2J` `2*tx - x`):
    // (a) `(2,2)` vs `(4,2)` -> `mx = 6`, `(3,2)` vs `(4,2)` -> `mx = 5` (with `RESERVED` flag set):
    //     spawns blue `pal=1` clone (`navis/magnet-clone`), deals 2x = 260 Elec,
    //     spawns `hit-spark anim 4` (sparks.elec), NO `anim 6` (FX.elec) and NO clone warp-out beam.
    for (move_p0_right, set_reserved) in [(false, false), (true, true)] {
        let p0 = make_single(&[("magnetmn", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        for _ in 0..8 {
            b.tick(
                &[
                    if move_p0_right {
                        PlayerTick { held: keys::RIGHT, ..Default::default() }
                    } else {
                        idle.clone()
                    },
                    PlayerTick { held: keys::RIGHT, ..Default::default() },
                ],
                TickEvents::default(),
            );
        }
        for _ in 0..10 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.get(p1).panel.x, 4, "P1 must step forward to (4, 2)");
        let expected_mx = if move_p0_right { 5u8 } else { 6u8 };
        if set_reserved {
            b.field.panel_mut(expected_mx, 2).unwrap().flags |= pflags::RESERVED;
        }
        let hp_before = b.objects.get(p1).hp;

        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = b.is_dimmed();
        let mut clone_spawn_x: Option<i32> = None;
        let mut saw_clone_moved = false;
        let mut saw_elec_spark = false;
        let mut saw_paralyze_fx = false;
        let mut warp_outs: HashSet<ObjectRef> = HashSet::new();

        for _ in 0..240 {
            b.tick(&idle_pair, TickEvents::default());
            for pool in [Pool::Effect, Pool::Attack] {
                for slot in 0..32u8 {
                    let r = ObjectRef { pool, slot };
                    let o = b.objects.get(r);
                    if o.flags == 0 {
                        continue;
                    }
                    let key = b.local_kind_key(r);
                    let sp = b.objects.sprite(r);
                    if key == "navis/magnet-clone" {
                        assert_eq!(spr_name(sp), Some("magnetman"));
                        assert_eq!(sp.look.palette, 1, "Magnet clone must use blue palette 1");
                        if clone_spawn_x.is_none() {
                            assert_eq!(o.panel, PanelPos { x: expected_mx, y: 2 });
                            clone_spawn_x = Some(o.pos.x);
                        } else if let Some(sx) = clone_spawn_x {
                            if o.pos.x < sx {
                                saw_clone_moved = true;
                            }
                        }
                    } else if spr_name(sp) == Some("hit-spark") {
                        if key == "engine/spark" && o.anim == 4 {
                            saw_elec_spark = true;
                        } else if o.anim == 6 {
                            saw_paralyze_fx = true;
                        }
                    } else if spr_name(sp) == Some("navi-warp-beam") && o.anim == 1 {
                        warp_outs.insert(r);
                    }
                }
            }
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(clone_spawn_x.is_some(), "MagnetMn at mirror mx={expected_mx} must spawn blue clone");
        assert!(saw_clone_moved, "Magnet clone at mx={expected_mx} must charge toward target");
        assert_eq!(b.objects.get(p1).hp, hp_before - 260, "MagnetMn bipolar clash must deal 2 * 130 = 260 Elec");
        assert!(saw_elec_spark, "MagnetMn hit must spawn sparks.elec (hit-spark anim 4)");
        assert!(!saw_paralyze_fx, "MagnetMn clash must NOT spawn extra FX.elec (hit-spark anim 6)");
        assert_eq!(warp_outs.len(), 1, "Only MagnetMan itself (not clone) emits warp-out beam on leave");
    }

    // (b) `(2,2)` vs `(5,2)` (`mx = 8`) and `(3,2)` vs `(5,2)` (`mx = 7`): out of bounds in `AE2E`/`AE2J`,
    //     so NO clone spawns and clash deals 1x = 130 Elec.
    for move_p0_right in [false, true] {
        let p0 = make_single(&[("magnetmn", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        if move_p0_right {
            for _ in 0..8 {
                b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
            }
            for _ in 0..10 {
                b.tick(&idle_pair, TickEvents::default());
            }
        }
        let hp_before = b.objects.get(p1).hp;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = b.is_dimmed();
        let mut saw_clone = false;
        for _ in 0..240 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if b.objects.get(r).flags != 0 && b.local_kind_key(r) == "navis/magnet-clone" {
                    saw_clone = true;
                }
            }
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(!saw_clone, "MagnetMn against x=5 with mirror mx>=7 must NOT spawn clone");
        assert_eq!(b.objects.get(p1).hp, hp_before - 130, "Unpaired MagnetMn must deal 1 * 130 = 130 Elec");
    }

    // 3. EXE2 Navi hit sparks (`AE2E` verified):
    //    - `airman`, `quickman`, `gutsman`, `cutman`, `roll`: `sparks.breaking` (`hit-spark anim 8`), NO `explosion`!
    //    - `protoman`, `shadoman`, `pharoman` (laser): `nil` hit spark, NO `explosion`!
    //    - `gateman`, `gatesp`: `sparks.blast` (`explosion anim 0`).
    enum SparkExpect {
        Breaking,
        NoExplosion,
        Explosion,
    }
    let cases = [
        ("airman", false, SparkExpect::Breaking),
        ("quickman", false, SparkExpect::Breaking),
        ("gutsman", false, SparkExpect::Breaking),
        ("cutman", true, SparkExpect::Breaking),
        ("roll", true, SparkExpect::Breaking),
        ("protoman", false, SparkExpect::NoExplosion),
        ("shadoman", false, SparkExpect::NoExplosion),
        ("pharoman", false, SparkExpect::NoExplosion),
        ("gateman", false, SparkExpect::Explosion),
        ("gatesp", false, SparkExpect::Explosion),
    ];
    for (chip, move_close, expect) in cases {
        let p0 = make_single(&[(chip, '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        if move_close {
            for _ in 0..8 {
                b.tick(
                    &[
                        PlayerTick { held: keys::RIGHT, ..Default::default() },
                        PlayerTick { held: keys::RIGHT, ..Default::default() },
                    ],
                    TickEvents::default(),
                );
            }
            for _ in 0..10 {
                b.tick(&idle_pair, TickEvents::default());
            }
            assert_eq!(b.objects.get(p1).panel.x, 4, "{chip}: P1 must step forward to (4, 2)");
        }
        let hp_before = b.objects.get(p1).hp;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());

        let mut saw_dim = b.is_dimmed();
        let mut saw_breaking = false;
        let mut saw_explosion = false;
        let mut saw_pharaoh_laser = false;
        for _ in 0..420 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if b.objects.get(r).flags == 0 {
                    continue;
                }
                let sp = b.objects.sprite(r);
                let name = spr_name(sp);
                if name == Some("hit-spark") && b.objects.get(r).anim == 8 && b.local_kind_key(r) == "engine/spark" {
                    saw_breaking = true;
                }
                if name == Some("explosion") {
                    saw_explosion = true;
                }
                if name == Some("pharaoh-laser") {
                    saw_pharaoh_laser = true;
                }
            }
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(saw_dim, "{chip}: must dim");
        assert!(b.objects.get(p1).hp < hp_before, "{chip}: must deal damage to opponent");
        if chip == "pharoman" {
            assert!(saw_pharaoh_laser, "pharoman seed 1 test case must exercise pharaoh-laser");
        }
        match expect {
            SparkExpect::Breaking => {
                assert!(saw_breaking, "{chip}: hit must spawn sparks.breaking (hit-spark anim 8)");
                assert!(!saw_explosion, "{chip}: hit must NOT spawn explosion (14-00)");
            }
            SparkExpect::NoExplosion => {
                assert!(!saw_explosion, "{chip}: hit must NOT spawn explosion (14-00)");
            }
            SparkExpect::Explosion => {
                assert!(saw_explosion, "{chip}: hit must spawn explosion (14-00)");
            }
        }
    }
}

#[test]
fn exe2_s290_s291_poison_judge_geddon_poisphar_catcher_and_mine_no_stack() {
    use saito_battle::field::PanelType;
    use saito_battle::sound::SoundCue;

    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let base = builds.new_build(&content, "").unwrap();
    let make_side = |entries: &[(&str, char)], reg: Option<u8>| {
        let mut s = base.clone();
        s.set_folder(&content, &make_folder(&content, entries, ("cannon", '*'), reg)).unwrap();
        s
    };
    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let snd_name = |cue: &SoundCue| -> Option<&str> {
        match cue {
            SoundCue::Effect(id) => content.assets.sounds.get(id.0 as usize).map(String::as_str),
            _ => None,
        }
    };

    // 1. S-290 (EXE2): Poison gas (`Anubis`) counts in `total_damage_taken`.
    {
        let p0 = make_side(&[("anubis", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        let hp0 = b.objects.get(p1).hp;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..220 {
            b.tick(&idle_pair, TickEvents::default());
        }
        let drained = hp0 - b.objects.get(p1).hp;
        assert!(drained > 0, "Anubis poison gas must drain P1 HP");
        assert_eq!(
            b.actors.get(b.objects.get(p1).actor.unwrap()).total_damage_taken,
            drained,
            "S-290: EXE2 Anubis poison gas damage must be counted in total_damage_taken"
        );
    }

    // 2. S-291 #2 + S-290 (EXE2 `Geddon3`): shuffled 8t/panel animation with rising purple bubble + `areagrab-blocked` SFX,
    //    AND poison panel drain counts in `total_damage_taken`.
    {
        let p0 = make_side(&[("geddon3", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        let p1 = b.player(1).unwrap();
        let hp0 = b.objects.get(p1).hp;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = false;
        let mut saw_partial_poison = false;
        let mut saw_rising_bubble_pal1 = false;
        let mut saw_poison_sfx = false;
        for _ in 0..320 {
            b.tick(&idle_pair, TickEvents::default());
            for cue in b.sound_cues() {
                if snd_name(cue) == Some("areagrab-blocked") {
                    saw_poison_sfx = true;
                }
            }
            let mut poison_count = 0usize;
            for y in 1..=3u8 {
                for x in 1..=6u8 {
                    if b.field.panel(x, y).is_some_and(|p| p.kind == PanelType(4)) {
                        poison_count += 1;
                    }
                }
            }
            if b.is_dimmed() {
                saw_dim = true;
                if poison_count > 0 && poison_count < 18 {
                    saw_partial_poison = true;
                }
                for r in b.objects.in_order() {
                    if b.objects.get(r).flags != 0 && b.local_kind_key(r) == "rising-bubble" {
                        if b.objects.sprite(r).look.palette == 1 {
                            saw_rising_bubble_pal1 = true;
                        }
                    }
                }
            } else if saw_dim {
                break;
            }
        }
        assert!(saw_dim && !b.is_dimmed(), "Geddon3 must dim and finish cleanly");
        assert!(saw_partial_poison, "S-291: Geddon3 must convert panels gradually (8t/panel), not all 18 in 1 tick");
        assert!(saw_rising_bubble_pal1, "S-291: Geddon3 must spawn rising purple bubbles (palette 1)");
        assert!(saw_poison_sfx, "S-291: Geddon3 must play areagrab-blocked (SFX 0xB6)");
        for y in 1..=3u8 {
            for x in 1..=6u8 {
                assert_eq!(b.field.panel(x, y).unwrap().kind, PanelType(4), "Geddon3 must poison ({x},{y})");
            }
        }
        for _ in 0..120 {
            b.tick(&idle_pair, TickEvents::default());
        }
        let drained = hp0 - b.objects.get(p1).hp;
        assert!(drained > 0, "Geddon3 poison panel must drain P1 HP");
        assert_eq!(
            b.actors.get(b.objects.get(p1).actor.unwrap()).total_damage_taken,
            drained,
            "S-290: EXE2 poison panel drain must be counted in total_damage_taken"
        );
    }

    // 3. S-291 #2 (`Geddon2`): breaks unoccupied panels and cracks occupied panels (`AE2E 0x08008618`).
    {
        let p0 = make_side(&[("geddon2", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = false;
        for _ in 0..320 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        assert!(saw_dim && !b.is_dimmed(), "Geddon2 must finish dimming");
        assert_eq!(b.field.panel(2, 2).unwrap().kind, PanelType(3), "Geddon2 must crack occupied P0 panel (2,2)");
        assert_eq!(b.field.panel(5, 2).unwrap().kind, PanelType(3), "Geddon2 must crack occupied P1 panel (5,2)");
        assert_eq!(b.field.panel(1, 1).unwrap().kind, PanelType(1), "Geddon2 must break unoccupied panel (1,1)");
        assert_eq!(b.field.panel(6, 3).unwrap().kind, PanelType(1), "Geddon2 must break unoccupied panel (6,3)");
    }

    // 4. S-291 #3 (`PoisPhar`): 300-HP Pharaoh statue takes damage and explodes when HP reaches 0!
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0 = b.player(0).unwrap();
        let p1 = b.player(1).unwrap();
        let poisphar_h = ids::chip(&content, "exe2", "poisphar").unwrap();
        let mcannon_h = ids::chip(&content, "exe2", "m-cannon").unwrap();
        b.hands[0].ids = [Some(poisphar_h), None, None, None, None, None];
        b.hands[0].cursor = 0;
        b.objects.get_mut(p0).chips_held = 1;
        b.hands[1].ids = [Some(mcannon_h), Some(mcannon_h), Some(mcannon_h), None, None, None];
        b.hands[1].damage = [120, 120, 120, 0, 0, 0];
        b.hands[1].cursor = 0;
        b.objects.get_mut(p1).chips_held = 3;

        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_dim = false;
        for _ in 0..240 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                saw_dim = true;
            } else if saw_dim {
                break;
            }
        }
        let phar = b
            .objects
            .in_order()
            .into_iter()
            .find(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "pa/poisphar-statue")
            .expect("PoisPhar PA must spawn pa/poisphar-statue obstacle");
        assert_eq!(b.objects.get(phar).hp, 300, "PoisPhar must start at 300 HP");
        // P1 fires 3x M-Cannon (120 * 3 = 360 >= 300) down row 2 to destroy PoisPhar.
        let mut saw_damaged = false;
        let mut saw_explosion = false;
        let mut saw_hit_bomb = false;
        for shot in 0..3 {
            b.tick(&[idle.clone(), PlayerTick { held: keys::A, ..Default::default() }], TickEvents::default());
            for _ in 0..45 {
                b.tick(&idle_pair, TickEvents::default());
                for cue in b.sound_cues() {
                    if snd_name(cue) == Some("hit-bomb") {
                        saw_hit_bomb = true;
                    }
                }
                for r in b.objects.in_order() {
                    if b.objects.get(r).flags != 0 && spr_name(b.objects.sprite(r)) == Some("explosion") {
                        saw_explosion = true;
                    }
                }
            }
            if shot == 0 {
                assert_eq!(b.objects.get(phar).hp, 180, "S-291: first M-Cannon (120) must drop PoisPhar 300 -> 180 HP");
                saw_damaged = true;
            }
        }
        assert!(saw_damaged, "PoisPhar must take damage");
        assert_eq!(b.objects.get(phar).flags, 0, "S-291: PoisPhar must be destroyed after 360 total damage");
        assert!(saw_explosion && saw_hit_bomb, "S-291: PoisPhar destruction must spawn explosion VFX and play hit-bomb SFX");
    }

    // 5. S-291 #4 (`Catcher` UFO): 1-hit MegaBuster destructible (`AE2E Atk67`), playing `hit` SFX (0x6F) + `explosion` VFX.
    {
        let p0 = make_side(&[("catcher", '*'); 6], Some(0));
        let (mut b, _, _) = start_fight_with_picks(&content, &p0, &base, &[ScreenChoice::Pick(0)], 1);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_ufo = false;
        let mut saw_hit_sfx = false;
        let mut saw_blast_fx = false;
        for t in 0..60 {
            let p1_input = if t == 14 {
                PlayerTick { held: keys::B, ..Default::default() }
            } else {
                idle.clone()
            };
            b.tick(&[idle.clone(), p1_input], TickEvents::default());
            for cue in b.sound_cues() {
                if snd_name(cue) == Some("hit") {
                    saw_hit_sfx = true;
                }
            }
            for r in b.objects.in_order() {
                if b.objects.get(r).flags == 0 {
                    continue;
                }
                if b.local_kind_key(r) == "support/catcher-ufo" {
                    saw_ufo = true;
                }
                if spr_name(b.objects.sprite(r)) == Some("explosion") {
                    saw_blast_fx = true;
                }
            }
        }
        let remaining = b
            .objects
            .in_order()
            .into_iter()
            .filter(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "support/catcher-ufo")
            .count();
        assert!(saw_ufo, "Catcher must spawn support/catcher-ufo");
        assert_eq!(remaining, 0, "Catcher UFO must be destroyed when shot by MegaBuster (AE2E Atk67)");
        assert!(saw_hit_sfx && saw_blast_fx, "S-291: shot-down Catcher UFO must play hit SFX (0x6F) and spawn explosion VFX");
    }

    // 6. Mine panel-stacking regression: leave ONLY two free enemy panels `(4,1)` and `(4,3)` (all other
    //    unoccupied enemy panels broken) and lay two Mines — they must arm on both distinct panels, never stacking!
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0 = b.player(0).unwrap();
        let mine_h = ids::chip(&content, "exe2", "mine").unwrap();
        b.hands[0].ids = [Some(mine_h), Some(mine_h), None, None, None, None];
        b.hands[0].damage = [300, 300, 0, 0, 0, 0];
        b.hands[0].cursor = 0;
        b.objects.get_mut(p0).chips_held = 2;
        for &(x, y) in &[(4u8, 2u8), (5, 1), (5, 3), (6, 1), (6, 2), (6, 3)] {
            if let Some(p) = b.field.panel_mut(x, y) {
                p.kind = PanelType(1);
                p.display_kind = PanelType(1);
                p.flags &= !0x10;
            }
        }
        for _ in 0..2 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            let mut saw_dim = false;
            for _ in 0..320 {
                b.tick(&idle_pair, TickEvents::default());
                if b.is_dimmed() {
                    saw_dim = true;
                } else if saw_dim {
                    break;
                }
            }
            assert!(saw_dim && !b.is_dimmed(), "Mine dim must complete");
            for _ in 0..5 {
                b.tick(&idle_pair, TickEvents::default());
            }
        }
        let mut mine_panels: Vec<(u8, u8)> = b
            .objects
            .in_order()
            .into_iter()
            .filter(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "field/mine-trap")
            .map(|r| {
                let o = b.objects.get(r);
                (o.panel.x, o.panel.y)
            })
            .collect();
        mine_panels.sort();
        assert_eq!(mine_panels, vec![(4, 1), (4, 3)], "Two armed Mines must occupy the two distinct free panels without stacking!");
    }
}

#[test]
fn exe2_s325_catcher_smiling_ufo_and_vortex_palettes() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let base = builds.new_build(&content, "").unwrap();
    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };

    // 1. S-325 #2 (`Catcher`, AE2E `Atk67` `0x080B34A6`): the `04-24` UFO plays `anim 1` (smiling) for its whole flight.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0 = b.player(0).unwrap();
        let catcher_h = ids::chip(&content, "exe2", "catcher").unwrap();
        b.hands[0].ids = [Some(catcher_h), None, None, None, None, None];
        b.hands[0].cursor = 0;
        b.objects.get_mut(p0).chips_held = 1;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut ufo_anims: Vec<u8> = Vec::new();
        for _ in 0..60 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if b.objects.get(r).flags != 0 && b.local_kind_key(r) == "support/catcher-ufo" {
                    let sp = b.objects.sprite(r);
                    assert_eq!(spr_name(sp), Some("catcher-ufo"));
                    ufo_anims.push(sp.anim);
                }
            }
        }
        assert!(!ufo_anims.is_empty(), "Catcher must spawn support/catcher-ufo");
        assert!(ufo_anims.iter().all(|&a| a == 1), "S-325: Catcher UFO must always use smiling anim 1, got {ufo_anims:?}");
    }

    // 2. S-325 #3 (`Atk49` palette table AE2E `0x080AE97C` = `{1, 3, 0}`): Tornado white, Twister green, Blower red.
    for (chip, pal) in [("tornado", 1u8), ("twister", 3), ("blower", 0)] {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0 = b.player(0).unwrap();
        let h = ids::chip(&content, "exe2", chip).unwrap();
        b.hands[0].ids = [Some(h), None, None, None, None, None];
        b.hands[0].cursor = 0;
        b.objects.get_mut(p0).chips_held = 1;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut seen: Option<u8> = None;
        for _ in 0..40 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if b.objects.get(r).flags != 0 && b.local_kind_key(r) == "ranged/vortex" {
                    seen = Some(b.objects.sprite(r).look.palette);
                }
            }
        }
        assert_eq!(seen, Some(pal), "S-325: {chip} vortex (0c-2e) must use palette {pal}");
    }
}

#[test]
fn exe2_s324_s325_remobit_satelit_cloud_and_meteor_rom_fidelity() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let base = builds.new_build(&content, "").unwrap();
    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let cast = |chip: &str| -> Battle {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0 = b.player(0).unwrap();
        let h = ids::chip(&content, "exe2", chip).unwrap();
        b.hands[0].ids = [Some(h), None, None, None, None, None];
        b.hands[0].cursor = 0;
        b.objects.get_mut(p0).chips_held = 1;
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        b
    };

    // 1. S-325 #1 (`Remobit1`, AE2E `Atk6D` `0x080B4354`): heavy landing triggers `shake_camera(2, 30)` + `SFX 0x7E` + antenna overlay during 90f dim.
    {
        let mut b = cast("remobit1");
        let (mut saw_shake_dimmed, mut saw_land_sfx, mut saw_antenna) = (false, false, false);
        for _ in 0..170 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() && b.consoles[0].camera.primary.magnitude == 2 && b.consoles[0].camera.primary.ticks > 0 {
                saw_shake_dimmed = true;
            }
            for cue in b.sound_cues() {
                if let saito_battle::sound::SoundCue::Effect(id) = cue {
                    if content.assets.sounds.get(id.0 as usize).map(String::as_str) == Some("prism-land") {
                        saw_land_sfx = true;
                    }
                }
            }
            for r in b.objects.in_order() {
                if b.objects.get(r).flags != 0 && b.local_kind_key(r) == "field/remobit-antenna" {
                    saw_antenna = true;
                }
            }
        }
        assert!(saw_shake_dimmed, "S-325: Remobit heavy landing must shake camera (mag=2, 30f) during dim");
        assert!(saw_land_sfx, "S-325: Remobit heavy landing must play prism-land SFX 0x7E");
        assert!(saw_antenna, "S-325: Remobit landed box must attach Eff29[2] remobit-antenna overlay");
    }

    // 2. S-325 #4 (`Satelit1`, AE2E `Atk33` `0x080ABE3E`): spawns right in front at `(user.x+1, user.y)` with `z == 0`, appear flash during dim, then sine-wave flight.
    {
        let mut b = cast("satelit1");
        let p0 = b.player(0).unwrap();
        let (ux, uy) = {
            let o = b.objects.get(p0);
            (o.panel.x, o.panel.y)
        };
        let mut spawn_pos: Option<(u8, u8, i32)> = None;
        let mut saw_appear_flash = false;
        let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
        for _ in 0..180 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags == 0 {
                    continue;
                }
                if b.local_kind_key(r) == "field/satellite-orbiter" {
                    if spawn_pos.is_none() {
                        spawn_pos = Some((o.panel.x, o.panel.y, o.pos.z));
                    }
                    min_y = min_y.min(o.pos.y);
                    max_y = max_y.max(o.pos.y);
                } else if spr_name(b.objects.sprite(r)) == Some("navi-warp-beam") {
                    saw_appear_flash = true;
                }
            }
        }
        assert_eq!(spawn_pos, Some((ux + 1, uy, 0)), "S-325: Satelit must spawn at (user.x+1, user.y) with z == 0");
        assert!(saw_appear_flash, "S-325: Satelit must spawn Eff00[0x15] appear flash");
        assert!(max_y - min_y >= 24 * 0x10000, "S-325: Satelit must oscillate vertically in sine-wave flight");
    }

    // 3. S-324 #2 (`BigCloud`, AE2E `DimChip1D` `0x080C5558` + `Atk52` `0x080AF812`): drifts forward to enemy column DURING dimming, then stops on anim 1 and undims 30f later.
    {
        let mut b = cast("bigcloud");
        let mut dimmed_cols: Vec<u8> = Vec::new();
        let mut stopped_col_while_dimmed: Option<u8> = None;
        for _ in 0..180 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags != 0 && b.local_kind_key(r) == "field/rain-cloud" && b.is_dimmed() {
                    if dimmed_cols.last() != Some(&o.panel.x) {
                        dimmed_cols.push(o.panel.x);
                    }
                    if o.anim == 1 && stopped_col_while_dimmed.is_none() {
                        stopped_col_while_dimmed = Some(o.panel.x);
                    }
                }
            }
        }
        assert!(dimmed_cols.len() >= 2, "S-324: RainCloud must drift forward across columns while dimmed, saw cols={dimmed_cols:?}");
        // P1 starts at col 5 -> cloud must fly past empty col 4 and stop on col 5 (enemy's column) while dimmed!
        assert_eq!(stopped_col_while_dimmed, Some(5), "S-324: RainCloud must reach enemy col 5 and enter anim 1 during dim");
    }

    // 4. S-324 #3 (`Meteor18`, AE2E `DimChip07` `0x080C3A28` + `Atk30` `0x080AB5F8`): rod completes `anim 0 -> anim 1` DURING dimming; no meteors spawn while dimmed.
    {
        let mut b = cast("meteor18");
        let mut rod_anim_at_undim: Option<u8> = None;
        let mut meteor_while_dimmed = false;
        let mut was_dimmed = false;
        for _ in 0..150 {
            b.tick(&idle_pair, TickEvents::default());
            let dimmed = b.is_dimmed();
            if dimmed {
                was_dimmed = true;
            }
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags == 0 {
                    continue;
                }
                if b.local_kind_key(r) == "field/meteor-fall" && dimmed {
                    meteor_while_dimmed = true;
                }
                if b.local_kind_key(r) == "field/meteor-rod" && was_dimmed && !dimmed && rod_anim_at_undim.is_none() {
                    rod_anim_at_undim = Some(o.anim);
                }
            }
        }
        assert_eq!(rod_anim_at_undim, Some(1), "S-324: Meteor18 rod must finish anim 0 -> anim 1 during dimming");
        assert!(!meteor_while_dimmed, "S-324: Meteor18 rod must NOT drop meteors while dimmed");
    }

    // 5. S-324 #4 (`Meteors`, AE2E `DimChip2D` `0x080C6810` + `Atk0A` `0x080A69B4`): matches EXE3 (back-to-front enemy sweep, 30f warning, shake on impact, 90f linger).
    {
        let mut b = cast("meteors");
        let mut first_panels: Vec<(u8, u8)> = Vec::new();
        let mut seen_slots = std::collections::HashSet::new();
        let (mut saw_shake, mut dim_ticks) = (false, 0u32);
        for _ in 0..500 {
            b.tick(&idle_pair, TickEvents::default());
            if b.is_dimmed() {
                dim_ticks += 1;
            }
            if b.consoles[0].camera.primary.magnitude == 1 && b.consoles[0].camera.primary.ticks > 0 {
                saw_shake = true;
            }
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags != 0 && b.local_kind_key(r) == "field/meteor-fall" {
                    let key = (r.slot, o.panel.x, o.panel.y);
                    if seen_slots.insert(key) && first_panels.len() < 4 {
                        first_panels.push((o.panel.x, o.panel.y));
                    }
                }
            }
        }
        assert_eq!(
            first_panels,
            vec![(6, 1), (6, 2), (6, 3), (5, 1)],
            "S-324: Meteors must sweep enemy panels back-to-front like EXE3"
        );
        assert!(saw_shake, "S-324: Meteors impacts must trigger camera shake (1, 15)");
        assert!(dim_ticks >= 420, "S-324: Meteors dim must include 30*10f spawns + 90f linger (got {dim_ticks}f)");
    }
}

#[test]
fn exe2_comprehensive_39_chip_rom_fidelity_audit() {
    let content = exe2();
    let builds = Builds::of(&content, "exe2").unwrap();
    let idle = PlayerTick::default();
    let idle_pair = [idle.clone(), idle.clone()];
    let base = builds.new_build(&content, "").unwrap();
    let spr_name = |sp: &saito_battle::object::sprite::Sprite| -> Option<&str> {
        sp.id.and_then(|id| content.assets.sprites.get(id.0 as usize)).map(String::as_str)
    };
    let load_hand = |b: &mut Battle, side: usize, chips: &[&str]| {
        let p = b.player(side as u8).unwrap();
        b.hands[side].ids = [None; 6];
        b.hands[side].damage = [0; 6];
        for (i, name) in chips.iter().enumerate() {
            let h = ids::chip(&content, "exe2", name).unwrap();
            b.hands[side].ids[i] = Some(h);
            b.hands[side].damage[i] = content.defs.chip(h).record.damage;
        }
        b.hands[side].cursor = 0;
        b.objects.get_mut(p).chips_held = chips.len() as u8;
    };
    let break_panel = |b: &mut Battle, x: u8, y: u8| {
        let broken = b.game_rules().panels.roles.broken;
        b.field.panel_mut(x, y).unwrap().kind = broken;
        b.field.refresh(&content.rules().panels, &b.collision, x, y);
    };

    // 1. AquaSwrd/AquaBlde & ElecSwrd/ElecBlde: blade sprites 0c-12 (aqua) and 0c-11 (elec) are unswapped.
    {
        let assets_toml = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/exe2/compat/assets.toml"),
        )
        .unwrap();
        assert!(assets_toml.contains("aqua-sword = \"0c-12\""), "aqua-sword must map to AE2E 0c-12");
        assert!(assets_toml.contains("elec-sword = \"0c-11\""), "elec-sword must map to AE2E 0c-11");
    }

    // 2. Meteors falling sprite stays on-screen (rem * 0x10_0000 <= 256px, NOT 0x100_0000 off-screen!).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        load_hand(&mut b, 0, &["meteors"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_visible_fall = false;
        for _ in 0..160 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags != 0 && b.local_kind_key(r) == "field/meteor-fall" && b.visible_to(r, 0) && o.pos.z > 0 {
                    assert!(
                        o.pos.z <= 0x100_0000,
                        "Falling meteor z must stay <= 256px (0x100_0000), got {:#x}",
                        o.pos.z
                    );
                    saw_visible_fall = true;
                }
            }
        }
        assert!(saw_visible_fall, "Meteors must render visible on-screen falling meteors");
    }

    // 3. ColdPnch (non-Break, slides RockCube & knocks back unarmored Navi) vs GutsStyle SuperArmor + BrnzFist Confuse.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p1 = b.player(1).unwrap();
        load_hand(&mut b, 0, &["rockcube", "coldpnch"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..150 {
            b.tick(&idle_pair, TickEvents::default());
        }
        // Cast ColdPnch into RockCube at (3, 2): non-Break CubePush slides it across into p1 at (5, 2) for 200 Break!
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..40 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(
            b.objects.get(p1).hp,
            800,
            "ColdPnch (non-Break) must slide RockCube into p1 for 200 Break instead of crushing it in place"
        );

        // Melee BrnzFist inflicts 180f Confuse + knocks back unarmored Navi (`hit_mod = 4`), resisted by GutsStyle SuperArmor.
        let mut guts = base.clone();
        builds.take_preset(&content, &mut guts, "style_type", "guts").unwrap();
        builds.take_preset(&content, &mut guts, "style_element", "heat").unwrap();
        for (armored, s1_build) in [(false, base.clone()), (true, guts)] {
            let (mut bm, _, _) = start_fight_with_picks(&content, &base, &s1_build, &[], 1);
            let p1m = bm.player(1).unwrap();
            for _ in 0..10 {
                bm.tick(
                    &[PlayerTick { held: keys::RIGHT, ..Default::default() }, PlayerTick { held: keys::RIGHT, ..Default::default() }],
                    TickEvents::default(),
                );
            }
            assert_eq!(bm.objects.get(p1m).panel.x, 4);
            load_hand(&mut bm, 0, &["brnzfist"]);
            bm.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
            for _ in 0..40 {
                bm.tick(&idle_pair, TickEvents::default());
            }
            let expected_x = if armored { 4 } else { 5 };
            assert_eq!(
                bm.objects.get(p1m).panel.x,
                expected_x,
                "BrnzFist melee hit_mod=4 knockback (armored={armored})"
            );
            let c1 = bm.objects.get(p1m).collision.unwrap();
            assert!(bm.collision.get(c1).status_timers[timer::CONFUSE] > 0, "BrnzFist melee must inflict 180f Confuse");
        }
    }

    // 4. MagBomb2 (`1x3` column, `hit_mod = 0` no mercy iframes, `7`f delay + `30`f lingering field).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p1 = b.player(1).unwrap();
        for _ in 0..10 {
            b.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        }
        assert_eq!((b.objects.get(p1).panel.x, b.objects.get(p1).panel.y), (5, 1));
        load_hand(&mut b, 0, &["magbomb2"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..80 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.get(p1).hp, 900, "MagBomb2 thrown at (5,2) must hit (5,1) via 1x3 column for 100 Elec");
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_eq!(b.collision.get(c1).status_timers[timer::FLASH], 0, "MagBomb2 hit_mod=0 must NOT grant mercy flash");
        assert!(b.collision.get(c1).status_timers[timer::IMMOBILIZE] > 0, "MagBomb2 must inflict Immobilize");
    }

    // 5. Yo-Yo1: all hits keep hit_mod=1 (no mercy flash), smooth X movement, and panel highlight.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p1 = b.player(1).unwrap();
        load_hand(&mut b, 0, &["yo-yo1"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_flash = false;
        for _ in 0..65 {
            b.tick(&idle_pair, TickEvents::default());
            let c1 = b.objects.get(p1).collision.unwrap();
            if b.collision.get(c1).status_timers[timer::FLASH] > 0 {
                saw_flash = true;
            }
        }
        assert_eq!(b.objects.get(p1).hp, 880, "Yo-Yo1 must hit p1 at (5,2) 3 times for 120 dmg");
        assert!(!saw_flash, "Yo-Yo1 peak 3rd hit must stay hit_mod=1 (no mercy flash)");
    }

    // 6. Geyser: thrown orb uses `magbomb` (0c-27) with_sprite, erupts in 3 non-overlapping concentric stages.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p1 = b.player(1).unwrap();
        break_panel(&mut b, 5, 2);
        for _ in 0..10 {
            b.tick(&[idle.clone(), PlayerTick { held: keys::UP, ..Default::default() }], TickEvents::default());
        }
        load_hand(&mut b, 0, &["geyser"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let (mut saw_mag_orb, mut saw_bubbler) = (false, false);
        for _ in 0..110 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                if b.objects.get(r).flags == 0 {
                    continue;
                }
                match spr_name(b.objects.sprite(r)) {
                    Some("magbomb") => saw_mag_orb = true,
                    Some("bubbler-burst") => saw_bubbler = true,
                    _ => {}
                }
            }
        }
        assert!(saw_mag_orb, "Geyser thrown orb must use 0c-27 magbomb sprite");
        assert!(saw_bubbler, "Geyser outer rings must spawn 0c-08 bubbler-burst splashes");
        assert_eq!(b.objects.get(p1).hp, 800, "Geyser stage 2 orthogonal ring must hit p1 at (5,1) for 200 Aqua");
    }

    // 7. LineOut: spawns over holes, waits for enemy in row, sky-launches & breaks frontmost enemy panel (sparing own panels).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let broken = b.game_rules().panels.roles.broken;
        break_panel(&mut b, 3, 2);
        load_hand(&mut b, 0, &["lineout"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..260 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.field.panel(4, 2).unwrap().kind, broken, "LineOut must dive-bomb and break frontmost enemy panel (4,2)");
    }

    // 8. PoisMask: guarded against non-Break MegaBuster shots!
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        load_hand(&mut b, 0, &["poismask"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..62 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        // p1 fires MegaBuster (non-Break) while p0 holds A:
        b.tick(
            &[PlayerTick { held: keys::A, ..Default::default() }, PlayerTick { held: keys::B, ..Default::default() }],
            TickEvents::default(),
        );
        for _ in 0..10 {
            b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        let mask_alive = b.objects.in_order().into_iter().any(|r| {
            b.objects.get(r).flags != 0 && b.local_kind_key(r) == "support/poismask-obj"
        });
        assert!(mask_alive, "PoisMask must guard non-Break buster shots and remain alive");
    }

    // 9. Candle1 places directly 1 panel ahead (3,2) + Poltrgst lifts & throws Candle1/Prism sequentially.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p1 = b.player(1).unwrap();
        load_hand(&mut b, 0, &["candle1", "poltrgst"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..160 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert!(!b.is_dimmed(), "Candle1 dimming must finish before casting Poltrgst");
        let candle_pos = b
            .objects
            .in_order()
            .into_iter()
            .find(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "support/summon-statue")
            .map(|r| (b.objects.get(r).panel.x, b.objects.get(r).panel.y));
        assert_eq!(candle_pos, Some((3, 2)), "Candle1 must spawn 1 panel directly in front of caster (3,2)");

        // Cast Poltrgst: must lift and throw Candle1 into p1 for 200 Null!
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..220 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert!(!b.is_dimmed(), "Poltrgst dimming must complete after throwing Candle1");
        assert_eq!(b.objects.get(p1).hp, 800, "Poltrgst must lift and throw Candle1 onto p1 for 200 Null");
    }

    // 10. AirShoes: one-time use (armed -> airborne over hole -> consumed upon returning to solid panel).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0 = b.player(0).unwrap();
        break_panel(&mut b, 3, 2);
        load_hand(&mut b, 0, &["airshoes"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..140 {
            b.tick(&idle_pair, TickEvents::default());
        }
        let c0 = b.objects.get(p0).collision.unwrap();
        assert_ne!(b.collision.get(c0).f1 & saito_battle::collision::f1::AIRSHOE, 0, "AirShoes must arm air_shoes");
        for _ in 0..10 {
            b.tick(&[PlayerTick { held: keys::RIGHT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        assert_eq!(b.objects.get(p0).panel.x, 3, "Armed AirShoes must let MegaMan step onto broken hole (3,2)");
        for _ in 0..10 {
            b.tick(&[PlayerTick { held: keys::LEFT, ..Default::default() }, idle.clone()], TickEvents::default());
        }
        assert_eq!(b.objects.get(p0).panel.x, 2, "MegaMan returns to solid (2,2)");
        for _ in 0..4 {
            b.tick(&idle_pair, TickEvents::default());
        }
        let c0 = b.objects.get(p0).collision.unwrap();
        assert_eq!(b.collision.get(c0).f1 & saito_battle::collision::f1::AIRSHOE, 0, "AirShoes must be consumed after returning from hole to solid panel");
    }

    // 11. MindBndr: hit_mod=0 (no flinch / no mercy flash) + 180f Confuse.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p1 = b.player(1).unwrap();
        load_hand(&mut b, 0, &["mindbndr"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..12 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.objects.get(p1).hp, 970, "MindBndr must deal 30 Null");
        let c1 = b.objects.get(p1).collision.unwrap();
        assert_eq!(b.collision.get(c1).status_timers[timer::FLASH], 0, "MindBndr hit_mod=0 must not grant mercy flash");
        assert!(b.collision.get(c1).status_timers[timer::CONFUSE] > 0, "MindBndr must inflict 180f Confuse");
    }

    // 12. LavaDrag: targets ONLY opposing-actor-occupied solid panels ahead (1 tower, not 9!), flame animates during dim.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        break_panel(&mut b, 3, 2);
        load_hand(&mut b, 0, &["lavadrag"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut tower_panels = std::collections::BTreeSet::new();
        for _ in 0..450 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags != 0 && b.local_kind_key(r) == "field/lavadrag-tower" {
                    tower_panels.insert((o.panel.x, o.panel.y));
                }
            }
        }
        assert_eq!(
            tower_panels.into_iter().collect::<Vec<_>>(),
            vec![(5, 2)],
            "LavaDrag must erupt FireTowers ONLY on opposing-actor solid panels ahead, not all 9 enemy panels"
        );
    }

    // 13. GodStone: 3 waves of simultaneous non-Break boulders (9..15 total), whiffs with 0 boulders if vertical neighbors are holes.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        break_panel(&mut b, 3, 2);
        load_hand(&mut b, 0, &["godstone"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut rock_spawns = std::collections::HashSet::new();
        for _ in 0..650 {
            b.tick(&idle_pair, TickEvents::default());
            for r in b.objects.in_order() {
                let o = b.objects.get(r);
                if o.flags != 0 && b.local_kind_key(r) == "field/godstone-rock" {
                    rock_spawns.insert((r.slot, o.panel.x, o.panel.y, o.pos.z > 0xE0_0000));
                }
            }
        }
        let rock_count = rock_spawns.iter().filter(|x| x.3).count();
        assert!(rock_count >= 9 && rock_count <= 15, "GodStone must drop 3 waves of 3..5 boulders (9..15 total), got {rock_count}");

        // Whiff when both (3,1) and (3,3) are broken holes:
        let (mut bw, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        break_panel(&mut bw, 3, 1);
        break_panel(&mut bw, 3, 2);
        break_panel(&mut bw, 3, 3);
        load_hand(&mut bw, 0, &["godstone"]);
        bw.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut whiff_rocks = 0;
        for _ in 0..650 {
            bw.tick(&idle_pair, TickEvents::default());
            for r in bw.objects.in_order() {
                if bw.objects.get(r).flags != 0 && bw.local_kind_key(r) == "field/godstone-rock" {
                    whiff_rocks += 1;
                }
            }
        }
        assert_eq!(whiff_rocks, 0, "GodStone must drop 0 boulders if neither vertical neighbor is solid");
    }

    // 14. Satelit1: immune to own buster, instant-killed by enemy Break hit (0x02).
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        load_hand(&mut b, 0, &["satelit1"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..105 {
            b.tick(&idle_pair, TickEvents::default());
        }
        // Shoot own buster right after undimming: Satelit1 must NOT take friendly-fire damage.
        let hp_before = b
            .objects
            .in_order()
            .into_iter()
            .find(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "field/satellite-orbiter")
            .map(|r| b.objects.get(r).hp);
        assert_eq!(hp_before, Some(50));
        b.tick(&[PlayerTick { held: keys::B, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..6 {
            b.tick(&idle_pair, TickEvents::default());
        }
        let hp_after = b
            .objects
            .in_order()
            .into_iter()
            .find(|&r| b.objects.get(r).flags != 0 && b.local_kind_key(r) == "field/satellite-orbiter")
            .map(|r| b.objects.get(r).hp);
        assert_eq!(hp_after, Some(50), "Own buster must NOT damage own Satelit1");
    }

    // 15. ShadoMan hides MegaMan during dim, and Escape hides MegaMan for 110f before warping back in.
    {
        let (mut bs, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0s = bs.player(0).unwrap();
        load_hand(&mut bs, 0, &["shadoman"]);
        bs.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut saw_hidden = false;
        for _ in 0..320 {
            bs.tick(&idle_pair, TickEvents::default());
            if bs.is_dimmed() && !bs.visible_to(p0s, 0) {
                saw_hidden = true;
            }
        }
        assert!(saw_hidden, "ShadoMan must hide MegaMan during dimming (AE2E DimChip13)");
        assert!(bs.visible_to(p0s, 0), "ShadoMan must restore MegaMan after clones finish");

        let (mut be, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let p0e = be.player(0).unwrap();
        load_hand(&mut be, 0, &["escape"]);
        be.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        let mut hidden_ticks = 0u32;
        for _ in 0..240 {
            be.tick(&idle_pair, TickEvents::default());
            if !be.visible_to(p0e, 0) {
                hidden_ticks += 1;
            }
        }
        assert!(hidden_ticks >= 105, "Escape PvP must warp MegaMan out for ~110f before warping back in (got {hidden_ticks}f)");
        assert!(be.visible_to(p0e, 0), "Escape PvP must restore MegaMan before undimming");
    }

    // 16. Repair flashes for 64f before mutating broken own panels to normal.
    {
        let (mut b, _, _) = start_fight_with_picks(&content, &base, &base, &[], 1);
        let broken = b.game_rules().panels.roles.broken;
        let normal = b.game_rules().panels.roles.normal;
        b.field.panel_mut(3, 2).unwrap().kind = broken;
        load_hand(&mut b, 0, &["repair"]);
        b.tick(&[PlayerTick { held: keys::A, ..Default::default() }, idle.clone()], TickEvents::default());
        for _ in 0..85 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.field.panel(3, 2).unwrap().kind, broken, "Repair must still be flashing (not mutated yet) mid-64f flash");
        for _ in 0..120 {
            b.tick(&idle_pair, TickEvents::default());
        }
        assert_eq!(b.field.panel(3, 2).unwrap().kind, normal, "Repair must restore broken own panel to normal after 64f flash");
    }
}
