use std::collections::HashSet;
use std::io::Write;
use std::sync::{Arc, Mutex};

use saito_assets::Bundle;
use saito_battle::battle::{Battle, mode};
use saito_battle::content::{BackgroundId, Content};
use saito_battle::custom::screen::{Phase, SPECIAL_SLOT, SlotKind};
use saito_battle::custom::{BattleFolder, FolderChip, SavedFolder};
use saito_battle::input::{PlayerTick, ScreenChoice, keys};
use saito_battle::object::ObjectRef;
use saito_battle::rules::Fact;
use saito_battle::setup::RoundSetup;
use saito_content_api::{ChipHandle, Registry, Value};
use saito_frontend::Player;
use saito_frontend::driver::{
    ChipDraw, Driver, InFight, LivePlayer, OnCustomScreen, Opponent, Ran, Step, Stop, Training,
};
use saito_frontend::modern::{
    BACK_SPECIAL_MAX_CHARGES, BACK_SPECIAL_RECHARGE_TICKS, PRESETS, Preset, STEP_TICKS, mirror_word,
    preset_by_id, presets_for_game,
};
use saito_frontend::replay::{Info, MatchKind, Recorder, Replay, ReplayPlayer, play_out};
use saito_match::testing::{
    PlacedProgram, exe2_content, exe3_content, exe4_content, exe5_content, exe6_content, set_navicust,
};
use saito_match::{After, Match, Set};
use saito_render::Renderer;

fn dummy_renderer() -> Renderer {
    Renderer::new(Arc::new(Bundle::default()))
}

#[derive(Clone, Default)]
struct MemSink(Arc<Mutex<Vec<u8>>>);

impl MemSink {
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}

impl Write for MemSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn find_chip(content: &Content, local_key: &str) -> ChipHandle {
    (0..content.defs.chips.len())
        .find(|&i| saito_content_api::keys::local(&content.defs.chips[i].key) == local_key)
        .map(|i| ChipHandle(i as u16))
        .unwrap_or_else(|| panic!("chip {local_key:?} not found in {}", content.game()))
}

fn folder_chip(content: &Content, local_key: &str) -> FolderChip {
    let h = find_chip(content, local_key);
    let code = content.chip(h).codes[0];
    FolderChip::new(h, code)
}

fn fill_folder(content: &Content, keys: &[&str]) -> (BattleFolder, SavedFolder) {
    let fallback = folder_chip(content, "cannon");
    let mut chips = [fallback; 30];
    if !keys.is_empty() {
        for (i, slot) in chips.iter_mut().enumerate() {
            *slot = folder_chip(content, keys[i % keys.len()]);
        }
    }
    let mut bf = BattleFolder::empty();
    for (i, &c) in chips.iter().enumerate() {
        bf.chips[i] = Some(c);
    }
    bf.regular_pending = false;
    let sf = SavedFolder { chips, regular: None, tags: None };
    (bf, sf)
}

fn form_facts(content: &Content, game: &str, names: &[&str]) -> Vec<Fact<'static>> {
    names
        .iter()
        .map(|name| {
            let f = saito_match::ids::form(content, game, name)
                .unwrap_or_else(|| panic!("form {name:?} not found in {game}"));
            Fact::Value(Value::Def(Registry::Form, f.0))
        })
        .collect()
}

fn build_player(
    content: &Arc<Content>,
    game: &str,
    local_side: u8,
    local_chips: &[&str],
    other_chips: &[&str],
    opponent: Opponent,
    customize_match: impl FnOnce(&mut Match),
    customize_setup: impl FnOnce(&mut RoundSetup),
) -> Player {
    let mut m = saito_match::pick::live(content, game, 1, None).expect("live match");
    m.rounds.truncate(1);
    m.seed = Some(1);
    customize_match(&mut m);
    let mut setup = m.round(content, 1);
    setup.local_side = local_side;
    setup.settings.background = BackgroundId(0);
    for stats in &mut setup.navi_stats {
        stats.hp = 2000;
        stats.max_hp = 2000;
    }
    let (local_bf, local_sf) = fill_folder(content, local_chips);
    let (other_bf, other_sf) = fill_folder(content, other_chips);
    let local = local_side as usize;
    let other = 1 - local;
    setup.players[local].folder = local_bf;
    setup.players[other].folder = other_bf;
    customize_setup(&mut setup);

    let mut folders = [other_sf, other_sf];
    folders[local] = local_sf;
    let set = Set::new(content.clone(), setup, folders);
    let live = LivePlayer::against(set, opponent, 1).with_input_delay(0);
    Player::with(dummy_renderer(), None, None, Box::new(live))
}

fn find_custom_slot(b: &Battle, side: u8, chip_key: &str) -> Option<u8> {
    let custom = &b.custom.sides[side as usize & 1];
    let screen = custom.screen.as_ref()?;
    for slot in 0..10u8 {
        if let SlotKind::Chip { index, .. } = screen.slots[slot as usize].kind
            && let Some(fc) = custom.folder.chips[index as usize]
            && saito_content_api::keys::local(&b.content.defs.chip(fc.id).key) == chip_key
        {
            return Some(slot);
        }
    }
    None
}

fn is_choosing(b: &Battle, side: u8) -> bool {
    b.round.mode == mode::CUSTOM
        && b.custom.sides[side as usize & 1]
            .screen
            .as_ref()
            .is_some_and(|s| s.phase == Phase::Choosing)
}

fn enter_fight(player: &mut Player, picks: &[u8]) {
    let mut queue: Vec<ScreenChoice> = picks.iter().map(|&s| ScreenChoice::Pick(s)).collect();
    queue.push(ScreenChoice::Ok);
    enter_fight_with_choices(player, &queue);
}

fn enter_fight_with_choices(player: &mut Player, choices: &[ScreenChoice]) {
    let mut idx = 0usize;
    let mut pending = false;
    let side = player.battle().setup.local_side;
    for _ in 0..1800 {
        if !pending && idx < choices.len() && is_choosing(player.battle(), side) {
            player.choose(choices[idx]);
            pending = true;
        }
        let before = player.ticks();
        assert!(player.tick(0), "player stopped while entering fight");
        if player.ticks() > before && pending {
            pending = false;
            idx += 1;
        }
        let b = player.battle();
        if b.player_in_fight_mode() && !b.is_dimmed() && b.player_can_use_chip(side) {
            return;
        }
    }
    panic!("did not reach controllable fight mode within 1800 ticks (idx={idx}/{})", choices.len());
}

fn wait_until_idle(player: &mut Player, max_ticks: usize) {
    let side = player.battle().setup.local_side;
    for _ in 0..max_ticks {
        let b = player.battle();
        if b.player_in_fight_mode() && !b.is_dimmed() && b.player_can_use_chip(side) {
            return;
        }
        assert!(player.tick(0), "player stopped while waiting for idle");
    }
    panic!("side {side} did not become idle within {max_ticks} ticks");
}

fn active_attack_chip_key<'a>(b: &'a Battle, side: u8) -> Option<&'a str> {
    let a = b.player_actor(side)?;
    let chip = b.actors.get(a).attack.chip?;
    Some(saito_content_api::keys::local(&b.content.defs.chip(chip).key))
}

fn current_objects_of_kind(b: &Battle, kind_key: &str) -> HashSet<ObjectRef> {
    b.objects
        .in_order()
        .filter(|&r| b.local_kind_key(r) == kind_key)
        .collect()
}

fn exe2_expected_varswrd_action(move_key: &str) -> &'static str {
    match move_key {
        "longswrd" => "longswrd/action",
        "ftrsword" => "varswrd/ftrsword-action",
        "wideswrd" => "wideswrd/action",
        "lifeswrd" => "varswrd/lifeswrd-action",
        "sonicbom" => "varswrd/sonicbom-action",
        other => panic!("unexpected exe2 varswrd move_key {other}"),
    }
}

fn exe3_expected_varswrd_action(move_key: &str) -> &'static str {
    match move_key {
        "longswrd" => "longswrd/action",
        "ftrsword" => "varswrd/ftrsword-action",
        "wideswrd" => "wideswrd/action",
        "lifeswrd" => "varswrd/lifeswrd-action",
        "sonicbom" => "varswrd/sonicbom-action",
        "elemsonic" => "varswrd/elemsonic-action",
        other => panic!("unexpected exe3 varswrd move_key {other}"),
    }
}

fn exe456_expected_chip(move_key: &str) -> &str {
    match move_key {
        "lifeswrd" => "lifesrd",
        other => other,
    }
}

fn run_exe456_preset(content: &Arc<Content>, preset: &'static Preset, local_side: u8) -> String {
    let mut player = build_player(
        content,
        preset.game,
        local_side,
        &[preset.chip_key],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    player.set_modern_preset(Some(preset));
    enter_fight(&mut player, &[0]);
    assert_eq!(player.battle().player_next_chip_key(local_side), Some(preset.chip_key));

    player.set_assist_buttons(true, false);
    let mut saw_wait = false;
    let mut resolved_chip: Option<String> = None;
    for t in 0..80 {
        assert!(player.tick(0));
        if t == 0 {
            player.set_assist_buttons(false, false);
        }
        let b = player.battle();
        let act = b.player_active_action_key(local_side);
        if act == Some(preset.action_key) {
            saw_wait = true;
        } else if saw_wait {
            if let Some(chip) = active_attack_chip_key(b, local_side) {
                resolved_chip = Some(chip.to_string());
                break;
            }
        }
    }
    assert!(saw_wait, "{}: never entered {}", preset.id, preset.action_key);
    resolved_chip.unwrap_or_else(|| panic!("{}: never resolved to pick chip", preset.id))
}

#[test]
fn exe2_all_presets_execute_expected_moves() {
    let content = exe2_content();
    let presets = presets_for_game("exe2");
    assert_eq!(presets.len(), 8);

    // Side 0: all 8 presets; Side 1: verify MirrorMode::ByFlip across VarSwrd & fists.
    let mut cases: Vec<(&'static Preset, u8)> = presets.iter().copied().map(|p| (p, 0)).collect();
    for id in ["exe2/varswrd-longswrd", "exe2/varswrd-ftrsword", "exe2/varswrd-sonicbom", "exe2/silvfist", "exe2/goldfist"] {
        cases.push((preset_by_id(id).unwrap(), 1));
    }

    for (preset, side) in cases {
        let mut player = build_player(
            &content,
            "exe2",
            side,
            &[preset.chip_key],
            &["cannon"],
            Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
            |_| {},
            |_| {},
        );
        player.set_modern_preset(Some(preset));
        enter_fight(&mut player, &[0]);

        player.set_assist_buttons(true, false);
        let mut saw_wait = false;
        let mut resolved_action: Option<String> = None;
        let mut rocket_spawns = 0usize;
        let mut prev_rockets: HashSet<ObjectRef> = HashSet::new();

        for t in 0..160 {
            assert!(player.tick(0));
            if t == 0 {
                player.set_assist_buttons(false, false);
            }
            let b = player.battle();
            let act = b.player_active_action_key(side);
            if act == Some(preset.action_key) {
                saw_wait = true;
            } else if saw_wait && resolved_action.is_none() && let Some(k) = act {
                resolved_action = Some(k.to_string());
            }
            let now_rockets = current_objects_of_kind(b, "punch/rocket-fist");
            for r in &now_rockets {
                if !prev_rockets.contains(r) {
                    rocket_spawns += 1;
                }
            }
            prev_rockets = now_rockets;
        }
        assert!(saw_wait, "{} side {side}: never entered {}", preset.id, preset.action_key);
        if preset.chip_key == "varswrd" {
            let want = exe2_expected_varswrd_action(preset.move_key);
            assert_eq!(resolved_action.as_deref(), Some(want), "{} side {side}", preset.id);
        } else {
            let want_rockets = match preset.chip_key {
                "brnzfist" => 1,
                "silvfist" => 3,
                "goldfist" => 9,
                other => panic!("unexpected exe2 fist {other}"),
            };
            assert_eq!(rocket_spawns, want_rockets, "{} side {side}", preset.id);
        }
    }

    // Contrast: plain brnzfist (tap A without Modern) spawns 0 rocket fists.
    let mut plain = build_player(
        &content,
        "exe2",
        0,
        &["brnzfist"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    enter_fight(&mut plain, &[0]);
    let mut saw_rocket = false;
    for t in 0..50 {
        assert!(plain.tick(if t == 0 { keys::A } else { 0 }));
        if !current_objects_of_kind(plain.battle(), "punch/rocket-fist").is_empty() {
            saw_rocket = true;
        }
    }
    assert!(!saw_rocket, "plain brnzfist should not spawn rocket-fist");
}

#[test]
fn exe3_all_presets_execute_on_both_sides() {
    let content = exe3_content();
    let presets = presets_for_game("exe3");
    assert_eq!(presets.len(), 9);

    for side in [0u8, 1u8] {
        for &preset in &presets {
            let mut player = build_player(
                &content,
                "exe3",
                side,
                &[preset.chip_key],
                &["cannon"],
                Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
                |_| {},
                |_| {},
            );
            player.set_modern_preset(Some(preset));
            enter_fight(&mut player, &[0]);

            player.set_assist_buttons(true, false);
            let mut saw_wait = false;
            let mut resolved_action: Option<String> = None;
            let mut guts_fist_spawns = 0usize;
            let mut prev_fists: HashSet<ObjectRef> = HashSet::new();
            let mut action_ticks = 0usize;

            for t in 0..150 {
                assert!(player.tick(0));
                if t == 0 {
                    player.set_assist_buttons(false, false);
                }
                let b = player.battle();
                let act = b.player_active_action_key(side);
                if act == Some(preset.action_key) {
                    saw_wait = true;
                    action_ticks += 1;
                } else if saw_wait && resolved_action.is_none() && let Some(k) = act {
                    resolved_action = Some(k.to_string());
                }
                let now_fists = current_objects_of_kind(b, "punch/guts-fist");
                for r in &now_fists {
                    if !prev_fists.contains(r) {
                        guts_fist_spawns += 1;
                    }
                }
                prev_fists = now_fists;
            }
            assert!(saw_wait, "{} side {side}: never entered {}", preset.id, preset.action_key);
            match preset.chip_key {
                "varswrd" => {
                    let want = exe3_expected_varswrd_action(preset.move_key);
                    assert_eq!(resolved_action.as_deref(), Some(want), "{} side {side}", preset.id);
                }
                "gutpunch" => {
                    assert_eq!(guts_fist_spawns, 1, "{} side {side}", preset.id);
                }
                "gutstrgt" => {
                    assert_eq!(guts_fist_spawns, 3, "{} side {side}", preset.id);
                }
                "gutimpct" => {
                    assert!(
                        action_ticks >= 75,
                        "{} side {side}: expected extended 5-hit combo duration, got {action_ticks} ticks",
                        preset.id
                    );
                }
                other => panic!("unexpected exe3 chip {other}"),
            }
        }
    }

    // Contrast: plain gutimpct (tap A, no Modern) runs only ~30 ticks.
    let mut plain = build_player(
        &content,
        "exe3",
        0,
        &["gutimpct"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    enter_fight(&mut plain, &[0]);
    let mut plain_ticks = 0usize;
    for t in 0..80 {
        assert!(plain.tick(if t == 0 { keys::A } else { 0 }));
        if plain.battle().player_active_action_key(0) == Some("gutimpct/action") {
            plain_ticks += 1;
        }
    }
    assert!(plain_ticks <= 35, "plain gutimpct should end in ~30 ticks, got {plain_ticks}");
}

#[test]
fn exe4_all_presets_on_both_sides_and_protosoul_wait_continue() {
    let content = exe4_content();
    let presets = presets_for_game("exe4");
    assert_eq!(presets.len(), 8);

    // MirrorMode::None: verify every EXE4 preset succeeds on BOTH Side 0 and Side 1.
    for side in [0u8, 1u8] {
        for &preset in &presets {
            let got = run_exe456_preset(&content, preset, side);
            assert_eq!(got, exe456_expected_chip(preset.move_key), "{} side {side}", preset.id);
        }
    }

    // ProtoSoul A-charge wait-continue (`supports_wait_continue`) on VarSwrd.
    let preset = preset_by_id("exe4/varswrd-sonicbom").unwrap();
    let mut player = build_player(
        &content,
        "exe4",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |m| {
            m.sides[0].set_fact(&content, "karma", &[Fact::Value(Value::Int(500))]).unwrap();
            m.sides[0].set_fact(&content, "double_soul", &[Fact::Value(Value::Bool(true))]).unwrap();
            m.sides[0].set_fact(&content, "souls", &form_facts(&content, "exe4", &["protosoul"])).unwrap();
        },
        |_| {},
    );
    player.set_modern_preset(Some(preset));
    // Sacrifice slot 0 (`varswrd`, family="sword") for ProtoSoul, then pick slot 1 (`varswrd`) and Ok.
    enter_fight_with_choices(
        &mut player,
        &[ScreenChoice::Pick(0), ScreenChoice::Press(SPECIAL_SLOT), ScreenChoice::Pick(1), ScreenChoice::Ok],
    );
    // Double Soul puts the soul change chip first in hand: activate ProtoSoul, then wait for idle on VarSwrd.
    assert!(player.tick(keys::A));
    wait_until_idle(&mut player, 240);
    assert_eq!(player.battle().player_next_chip_key(0), Some("varswrd"));
    assert!(player.battle().player_a_chargeable(0), "EXE4 ProtoSoul must make VarSwrd A-chargeable");

    // Hold A until full charge (`charge_level == 2`), release A, then step 1 tick for `start()` (`step == 4`).
    while player.battle().actors.get(player.battle().player_actor(0).unwrap()).charge_level < 2 {
        assert!(player.tick(keys::A));
    }
    assert!(player.tick(0));
    assert!(player.tick(0));
    assert_eq!(player.battle().player_active_action_key(0), Some("varswrd/action"));
    let (step, count) = player.battle().player_attack_step_and_count(0).unwrap();
    assert_eq!(step, 4);
    assert!(count > 0);
    for _ in 0..3 {
        assert!(player.tick(0));
        assert_eq!(player.battle().player_active_action_key(0), Some("varswrd/action"));
    }

    player.set_assist_buttons(true, false);
    let mut resolved: Option<String> = None;
    for t in 0..60 {
        assert!(player.tick(0));
        if t == 0 {
            player.set_assist_buttons(false, false);
        }
        if player.battle().player_active_action_key(0) != Some("varswrd/action")
            && let Some(chip) = active_attack_chip_key(player.battle(), 0)
        {
            resolved = Some(chip.to_string());
            break;
        }
    }
    assert_eq!(resolved.as_deref(), Some("sonicbom"), "EXE4 ProtoSoul wait-continue must resolve SonicBom");
}

#[test]
fn exe5_all_presets_and_protosoul_shadowsoul_wait_continue() {
    let content = exe5_content();
    let presets = presets_for_game("exe5");
    assert_eq!(presets.len(), 8);

    for &preset in &presets {
        let got = run_exe456_preset(&content, preset, 0);
        assert_eq!(got, exe456_expected_chip(preset.move_key), "{}", preset.id);
    }
    for id in ["exe5/varswrd-ftrsword", "exe5/neovari-sprsonic"] {
        let preset = preset_by_id(id).unwrap();
        assert_eq!(
            run_exe456_preset(&content, preset, 1),
            exe456_expected_chip(preset.move_key),
            "{} side 1",
            preset.id
        );
    }

    // 1) ProtoSoul wait-continue on VarSwrd (`lifesrd`).
    let proto_preset = preset_by_id("exe5/varswrd-lifeswrd").unwrap();
    let mut proto = build_player(
        &content,
        "exe5",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |m| {
            m.sides[0].set_fact(&content, "karma", &[Fact::Value(Value::Int(500))]).unwrap();
            m.sides[0].set_fact(&content, "souls", &form_facts(&content, "exe5", &["protosoul"])).unwrap();
        },
        |_| {},
    );
    proto.set_modern_preset(Some(proto_preset));
    enter_fight_with_choices(
        &mut proto,
        &[ScreenChoice::Pick(0), ScreenChoice::Press(SPECIAL_SLOT), ScreenChoice::Pick(1), ScreenChoice::Ok],
    );
    // In case ProtoSoul puts a soul chip first in hand, check and use it if needed so VarSwrd is at top.
    if proto.battle().player_next_chip_key(0) != Some("varswrd") {
        assert!(proto.tick(keys::A));
        wait_until_idle(&mut proto, 240);
    }
    assert_eq!(proto.battle().player_next_chip_key(0), Some("varswrd"));
    assert!(proto.battle().player_a_chargeable(0), "EXE5 ProtoSoul must make VarSwrd A-chargeable");
    while proto.battle().actors.get(proto.battle().player_actor(0).unwrap()).charge_level < 2 {
        assert!(proto.tick(keys::A));
    }
    assert!(proto.tick(0));
    assert!(proto.tick(0));
    assert_eq!(proto.battle().player_active_action_key(0), Some("varswrd/action"));
    assert!(matches!(proto.battle().player_attack_step_and_count(0), Some((4, c)) if c > 0));
    proto.set_assist_buttons(true, false);
    let mut resolved: Option<String> = None;
    for t in 0..60 {
        assert!(proto.tick(0));
        if t == 0 {
            proto.set_assist_buttons(false, false);
        }
        if proto.battle().player_active_action_key(0) != Some("varswrd/action")
            && let Some(chip) = active_attack_chip_key(proto.battle(), 0)
        {
            resolved = Some(chip.to_string());
            break;
        }
    }
    assert_eq!(resolved.as_deref(), Some("lifesrd"), "EXE5 ProtoSoul wait-continue must resolve LifeSrd");

    // 2) ShadowSoul wait-continue on NeoVari (`dbldream`).
    let shadow_preset = preset_by_id("exe5/neovari-dbldream").unwrap();
    let mut shadow = build_player(
        &content,
        "exe5",
        0,
        &["invisibl", "neovari"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |m| {
            m.sides[0].set_fact(&content, "karma", &[Fact::Value(Value::Int(500))]).unwrap();
            m.sides[0].set_fact(&content, "souls", &form_facts(&content, "exe5", &["shadowsoul"])).unwrap();
        },
        |_| {},
    );
    shadow.set_modern_preset(Some(shadow_preset));
    for _ in 0..200 {
        if is_choosing(shadow.battle(), 0) {
            break;
        }
        assert!(shadow.tick(0));
    }
    let invis_slot = find_custom_slot(shadow.battle(), 0, "invisibl").expect("invisibl dealt");
    let neovari_slot = find_custom_slot(shadow.battle(), 0, "neovari").expect("neovari dealt");
    enter_fight_with_choices(
        &mut shadow,
        &[
            ScreenChoice::Pick(invis_slot),
            ScreenChoice::Press(SPECIAL_SLOT),
            ScreenChoice::Pick(neovari_slot),
            ScreenChoice::Ok,
        ],
    );
    if shadow.battle().player_next_chip_key(0) != Some("neovari") {
        assert!(shadow.tick(keys::A));
        wait_until_idle(&mut shadow, 240);
    }
    assert_eq!(shadow.battle().player_next_chip_key(0), Some("neovari"));
    assert!(shadow.battle().player_a_chargeable(0), "EXE5 ShadowSoul must make NeoVari A-chargeable");
    while shadow.battle().actors.get(shadow.battle().player_actor(0).unwrap()).charge_level < 2 {
        assert!(shadow.tick(keys::A));
    }
    assert!(shadow.tick(0));
    assert!(shadow.tick(0));
    assert_eq!(shadow.battle().player_active_action_key(0), Some("neovari/action"));
    assert!(matches!(shadow.battle().player_attack_step_and_count(0), Some((4, c)) if c > 0));
    shadow.set_assist_buttons(true, false);
    let mut shadow_resolved: Option<String> = None;
    for t in 0..60 {
        assert!(shadow.tick(0));
        if t == 0 {
            shadow.set_assist_buttons(false, false);
        }
        if shadow.battle().player_active_action_key(0) != Some("neovari/action")
            && let Some(chip) = active_attack_chip_key(shadow.battle(), 0)
        {
            shadow_resolved = Some(chip.to_string());
            break;
        }
    }
    assert_eq!(
        shadow_resolved.as_deref(),
        Some("dbldream"),
        "EXE5 ShadowSoul wait-continue must resolve DblDream"
    );
}

#[test]
fn exe6_all_presets_and_slashcross_wait_continue() {
    let content = exe6_content();
    let presets = presets_for_game("exe6");
    assert_eq!(presets.len(), 8);

    for &preset in &presets {
        let got = run_exe456_preset(&content, preset, 0);
        assert_eq!(got, exe456_expected_chip(preset.move_key), "{}", preset.id);
    }
    for id in ["exe6/varswrd-lifeswrd", "exe6/neovari-sprsonic"] {
        let preset = preset_by_id(id).unwrap();
        assert_eq!(
            run_exe456_preset(&content, preset, 1),
            exe456_expected_chip(preset.move_key),
            "{} side 1",
            preset.id
        );
    }

    // SlashCross A-charge wait-continue on both VarSwrd (`lifesrd`) and NeoVari (`dbldream`).
    for id in ["exe6/varswrd-lifeswrd", "exe6/neovari-dbldream"] {
        let preset = preset_by_id(id).unwrap();
        let mut player = build_player(
            &content,
            "exe6",
            0,
            &[preset.chip_key],
            &["cannon"],
            Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
            |m| {
                m.sides[0].set_fact(&content, "crosses", &form_facts(&content, "exe6", &["slashcross"])).unwrap();
            },
            |_| {},
        );
        player.set_modern_preset(Some(preset));
        enter_fight_with_choices(&mut player, &[ScreenChoice::ChooseForm(0), ScreenChoice::Pick(0), ScreenChoice::Ok]);
        assert_eq!(player.battle().player_next_chip_key(0), Some(preset.chip_key));
        assert!(player.battle().player_a_chargeable(0), "{id}: SlashCross must make sword A-chargeable");

        while player.battle().actors.get(player.battle().player_actor(0).unwrap()).charge_level < 2 {
            assert!(player.tick(keys::A));
        }
        assert!(player.tick(0));
        assert!(player.tick(0));
        assert_eq!(player.battle().player_active_action_key(0), Some(preset.action_key));
        let actor = player.battle().actors.get(player.battle().player_actor(0).unwrap());
        assert_eq!(actor.attack.step, 4);
        assert!(actor.attack.count > 0);
        assert_ne!(actor.attack.charged, 0, "{id}: expected charged flag set");

        player.set_assist_buttons(true, false);
        let mut saw_slash_charge = false;
        let mut resolved_chip: Option<String> = None;
        for t in 0..70 {
            assert!(player.tick(0));
            if t == 0 {
                player.set_assist_buttons(false, false);
            }
            let b = player.battle();
            if b.player_active_action_key(0) == Some("slashcross/charge/action") {
                saw_slash_charge = true;
                resolved_chip = active_attack_chip_key(b, 0).map(str::to_string);
                break;
            }
        }
        assert!(saw_slash_charge, "{id}: SlashCross charged wait-continue must run slashcross/charge/action");
        assert_eq!(resolved_chip.as_deref(), Some(exe456_expected_chip(preset.move_key)), "{id}");
    }

    // SlashCross direct-from-hand launch (without manual A-charge) on `varswrd-sonicbom`.
    let sonic = preset_by_id("exe6/varswrd-sonicbom").unwrap();
    let mut direct = build_player(
        &content,
        "exe6",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |m| {
            m.sides[0].set_fact(&content, "crosses", &form_facts(&content, "exe6", &["slashcross"])).unwrap();
        },
        |_| {},
    );
    direct.set_modern_preset(Some(sonic));
    enter_fight_with_choices(&mut direct, &[ScreenChoice::ChooseForm(0), ScreenChoice::Pick(0), ScreenChoice::Ok]);
    assert!(direct.battle().player_a_chargeable(0));
    direct.set_assist_buttons(true, false);
    let mut got_sonic: Option<String> = None;
    let mut saw_wait = false;
    for t in 0..70 {
        assert!(direct.tick(0));
        if t == 0 {
            direct.set_assist_buttons(false, false);
        }
        let b = direct.battle();
        if b.player_active_action_key(0) == Some("varswrd/action") {
            saw_wait = true;
        } else if saw_wait && let Some(chip) = active_attack_chip_key(b, 0) {
            got_sonic = Some(chip.to_string());
            break;
        }
    }
    assert_eq!(got_sonic.as_deref(), Some("sonicbom"), "SlashCross direct-from-hand Modern must resolve SonicBom");
}

fn visible_attachments(b: &Battle, side: u8) -> usize {
    b.objects
        .in_order()
        .filter(|&r| b.local_kind_key(r) == "attachment" && b.visible_to(r, side))
        .count()
}

/// Ticks `player` (holding `held` on its first tick only) and checks that at
/// most one sword blade attachment is drawn at a time, one during the swing
/// anim `swing` but none during the recover anim `recover`; returns how many
/// swings showed a blade.
fn assert_blade_gone_in_recover(player: &mut Player, held: u16, (swing, recover): (u8, u8), label: &str) -> usize {
    let side = player.battle().setup.local_side;
    let me = player.battle().player(side).unwrap();
    let (mut swings, mut prev_steps, mut saw_recover) = (0usize, None::<u32>, false);
    for t in 0..200 {
        assert!(player.tick(if t == 0 { held } else { 0 }));
        if t == 0 {
            player.set_assist_buttons(false, false);
        }
        let b = player.battle();
        let anim = b.objects.get(me).anim;
        let blades = visible_attachments(b, side);
        assert!(blades <= 1, "{label}: {blades} blade attachments drawn at once (tick {t})");
        let steps = b.objects.sprite(me).steps;
        if anim == swing && blades > 0 {
            if prev_steps.is_none_or(|p| steps < p) {
                swings += 1;
            }
            prev_steps = Some(steps);
        } else {
            prev_steps = None;
        }
        if anim == recover && swings > 0 {
            saw_recover = true;
            assert_eq!(blades, 0, "{label}: blade attachment still drawn during SWORD_RECOVER (tick {t})");
        }
    }
    assert!(swings > 0, "{label}: never drew a blade during swing anim {swing}");
    assert!(saw_recover, "{label}: never reached recover anim {recover}");
    swings
}

#[test]
fn exe3_sword_blades_detach_before_sword_recover() {
    const EXE3_SWING: (u8, u8) = (0x1D, 0x1F);
    let content = exe3_content();
    let opponent = || Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing };

    // S-281: ElemSonic (4 waves) and SonicBoom (3 waves) drop the blade with the last swing, as `0c-00`'s
    // 22-step one-shot animation frees itself (A6BE AtkObj #0 `0x080D5C8A..0x080D5CAE`) before `0x1F`.
    for (id, waves) in [("exe3/varswrd-elemsonic", 4usize), ("exe3/varswrd-sonicbom", 3)] {
        let preset = preset_by_id(id).unwrap();
        let mut player = build_player(&content, "exe3", 0, &["varswrd"], &["cannon"], opponent(), |_| {}, |_| {});
        player.set_modern_preset(Some(preset));
        enter_fight(&mut player, &[0]);
        player.set_assist_buttons(true, false);
        let swings = assert_blade_gone_in_recover(&mut player, 0, EXE3_SWING, id);
        assert!(swings >= waves, "{id}: expected {waves} bladed swings, saw {swings}");
    }

    for chip in ["sword", "wideswrd", "longswrd", "fireswrd", "stepswrd", "airswrd"] {
        let mut player = build_player(&content, "exe3", 0, &[chip], &["cannon"], opponent(), |_| {}, |_| {});
        enter_fight(&mut player, &[0]);
        assert_blade_gone_in_recover(&mut player, keys::A, EXE3_SWING, chip);
    }

    // EXE2's SonicBoom re-attaches its blade per wave the same way (swing `7`, recover `8`).
    let exe2 = exe2_content();
    let preset = preset_by_id("exe2/varswrd-sonicbom").unwrap();
    let mut player = build_player(&exe2, "exe2", 0, &["varswrd"], &["cannon"], opponent(), |_| {}, |_| {});
    player.set_modern_preset(Some(preset));
    enter_fight(&mut player, &[0]);
    player.set_assist_buttons(true, false);
    let swings = assert_blade_gone_in_recover(&mut player, 0, (7, 8), preset.id);
    assert!(swings >= 3, "{}: expected 3 bladed swings, saw {swings}", preset.id);
}

#[test]
fn conflicting_directions_are_masked() {
    let exe6 = exe6_content();
    let lifeswrd = preset_by_id("exe6/varswrd-lifeswrd").unwrap();
    let mut p6 = build_player(
        &exe6,
        "exe6",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    p6.set_modern_preset(Some(lifeswrd));
    enter_fight(&mut p6, &[0]);

    let noise = keys::UP | keys::RIGHT | keys::B;
    p6.set_assist_buttons(true, false);
    let mut saw_wait = false;
    let mut got6: Option<String> = None;
    for t in 0..70 {
        assert!(p6.tick(noise));
        if t == 0 {
            p6.set_assist_buttons(false, false);
        }
        let b = p6.battle();
        if b.player_active_action_key(0) == Some("varswrd/action") {
            saw_wait = true;
        } else if saw_wait && let Some(c) = active_attack_chip_key(b, 0) {
            got6 = Some(c.to_string());
            break;
        }
    }
    assert_eq!(got6.as_deref(), Some("lifesrd"));

    let exe3 = exe3_content();
    let elemsonic = preset_by_id("exe3/varswrd-elemsonic").unwrap();
    let mut p3 = build_player(
        &exe3,
        "exe3",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    p3.set_modern_preset(Some(elemsonic));
    enter_fight(&mut p3, &[0]);

    p3.set_assist_buttons(true, false);
    let mut saw_wait3 = false;
    let mut got3: Option<String> = None;
    for t in 0..80 {
        assert!(p3.tick(keys::DOWN | keys::LEFT));
        if t == 0 {
            p3.set_assist_buttons(false, false);
        }
        let act = p3.battle().player_active_action_key(0);
        if act == Some("varswrd/action") {
            saw_wait3 = true;
        } else if saw_wait3 && let Some(k) = act {
            got3 = Some(k.to_string());
            break;
        }
    }
    assert_eq!(got3.as_deref(), Some("varswrd/elemsonic-action"));
}

#[test]
fn strict_gating_no_buffer_and_repeat_press_cancel() {
    let content = exe6_content();
    let preset = preset_by_id("exe6/varswrd-lifeswrd").unwrap();

    // 1) Hand mismatch: `cannon` at top of hand -> Modern does NOT start or consume chip.
    let mut mismatch = build_player(
        &content,
        "exe6",
        0,
        &["cannon"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    mismatch.set_modern_preset(Some(preset));
    enter_fight(&mut mismatch, &[0]);
    assert_eq!(mismatch.battle().player_next_chip_key(0), Some("cannon"));
    mismatch.set_assist_buttons(true, false);
    for _ in 0..10 {
        assert!(mismatch.tick(0));
        assert!(!mismatch.modern_sequence_active(), "hand mismatch must never activate Modern");
        assert_eq!(mismatch.battle().player_next_chip_key(0), Some("cannon"));
    }

    // 2) Mid-movement rejection and NO pre-buffering.
    let mut move_gate = build_player(
        &content,
        "exe6",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    move_gate.set_modern_preset(Some(preset));
    enter_fight(&mut move_gate, &[0]);
    assert!(move_gate.tick(keys::UP));
    assert!(!move_gate.battle().player_can_use_chip(0), "player should be mid-move and unable to use chips");
    move_gate.set_assist_buttons(true, false);
    for _ in 0..20 {
        assert!(move_gate.tick(0));
        assert!(!move_gate.modern_sequence_active(), "held Modern from mid-move must not retroactively trigger");
    }
    assert_eq!(move_gate.battle().player_next_chip_key(0), Some("varswrd"));
    assert!(move_gate.battle().player_can_use_chip(0));

    move_gate.set_assist_buttons(false, false);
    assert!(move_gate.tick(0));
    move_gate.set_assist_buttons(true, false);
    assert!(move_gate.tick(0));
    assert!(move_gate.modern_sequence_active());

    // 3) Repeat-press mid-sequence cancels immediately, forces A released, and collapses VarSwrd to plain Sword.
    let mut cancel = build_player(
        &content,
        "exe6",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    cancel.set_modern_preset(Some(preset));
    enter_fight(&mut cancel, &[0]);

    cancel.set_assist_buttons(true, false);
    assert!(cancel.tick(0));
    assert!(cancel.modern_sequence_active());
    cancel.set_assist_buttons(false, false);
    for _ in 0..7 {
        assert!(cancel.tick(0));
    }
    assert!(cancel.modern_sequence_active());
    assert_eq!(cancel.battle().player_active_action_key(0), Some("varswrd/action"));

    cancel.set_assist_buttons(true, false);
    assert!(cancel.tick(keys::A));
    assert!(!cancel.modern_sequence_active(), "repeat press must cancel active Modern sequence");
    assert_eq!(cancel.last_effective_buttons() & keys::A, 0, "cancel tick must force A released");
    cancel.set_assist_buttons(false, false);

    let mut fallback_chip: Option<String> = None;
    for _ in 0..10 {
        if cancel.battle().player_active_action_key(0) != Some("varswrd/action")
            && let Some(c) = active_attack_chip_key(cancel.battle(), 0)
        {
            fallback_chip = Some(c.to_string());
            break;
        }
        assert!(cancel.tick(0));
    }
    assert_eq!(fallback_chip.as_deref(), Some("sword"), "cancelled VarSwrd must fall back to plain Sword");
}

#[test]
fn dimming_cut_in_aborts_sequence_with_no_auto_resume() {
    let content = exe6_content();
    let preset = preset_by_id("exe6/varswrd-lifeswrd").unwrap();
    let mut player = build_player(
        &content,
        "exe6",
        0,
        &["varswrd"],
        &["areagrab"],
        Opponent { in_fight: InFight::SecondPad, on_custom_screen: OnCustomScreen::PicksFirst },
        |_| {},
        |_| {},
    );
    player.set_modern_preset(Some(preset));
    enter_fight(&mut player, &[0]);

    player.set_assist_buttons(true, false);
    assert!(player.tick(0));
    assert!(player.modern_sequence_active());
    for _ in 0..8 {
        assert!(player.tick(0));
    }
    assert!(player.modern_sequence_active());
    assert_eq!(player.battle().player_active_action_key(0), Some("varswrd/action"));

    player.live_mut().unwrap().set_second_pad(Some(keys::A));
    let mut saw_dim = false;
    for _ in 0..30 {
        assert!(player.tick(0));
        player.live_mut().unwrap().set_second_pad(None);
        if player.battle().is_dimmed() {
            saw_dim = true;
            assert!(player.tick(0));
            assert!(
                !player.modern_sequence_active(),
                "Dimming cut-in must abort active Modern sequence immediately"
            );
            break;
        }
    }
    assert!(saw_dim, "opponent AreaGrab must trigger screen dimming");

    let mut resolved: Option<String> = None;
    for _ in 0..220 {
        assert!(player.tick(0));
        assert!(
            !player.modern_sequence_active(),
            "aborted Modern sequence must never auto-resume after dim ends"
        );
        if !player.battle().is_dimmed()
            && player.battle().player_active_action_key(0) != Some("varswrd/action")
            && let Some(c) = active_attack_chip_key(player.battle(), 0)
        {
            resolved = Some(c.to_string());
            break;
        }
    }
    assert_eq!(resolved.as_deref(), Some("sword"), "dim-aborted VarSwrd must resolve as plain Sword");
}

#[test]
fn exact_five_tick_step_pacing() {
    assert_eq!(STEP_TICKS, 5);

    // 1) EXE6 VarSwrd LifeSwrd: 5t launch (`keys::A`) + 4 × 5t steps + final step (1..=2t).
    let exe6 = exe6_content();
    let lifeswrd = preset_by_id("exe6/varswrd-lifeswrd").unwrap();
    let mut p6 = build_player(
        &exe6,
        "exe6",
        0,
        &["varswrd"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    p6.set_modern_preset(Some(lifeswrd));
    enter_fight(&mut p6, &[0]);

    p6.set_assist_buttons(true, false);
    let mut emitted6 = Vec::new();
    for t in 0..50 {
        let was_active = t == 0 || p6.modern_sequence_active();
        assert!(p6.tick(0));
        if t == 0 {
            p6.set_assist_buttons(false, false);
        }
        if was_active {
            emitted6.push(p6.last_effective_buttons());
        }
        if !p6.modern_sequence_active() && t > 0 {
            break;
        }
    }
    let mut expected6 = vec![keys::A; STEP_TICKS as usize];
    for &step_word in &lifeswrd.steps[..lifeswrd.steps.len() - 1] {
        expected6.extend(std::iter::repeat_n(mirror_word(step_word, false), STEP_TICKS as usize));
    }
    let last6 = mirror_word(*lifeswrd.steps.last().unwrap(), false);
    assert!(emitted6.len() >= expected6.len() + 1 && emitted6.len() <= expected6.len() + 2, "emitted6={emitted6:03x?}");
    assert_eq!(&emitted6[..expected6.len()], &expected6[..], "launch & non-final steps must be exact 5t runs");
    assert!(emitted6[expected6.len()..].iter().all(|&w| w == last6), "final step ticks must match {last6:#x}");

    // 2) EXE3 GutStrgt: 5t launch (`keys::A`) + 6 × 5t steps + 2t final step.
    let exe3 = exe3_content();
    let gutstrgt = preset_by_id("exe3/gutstrgt").unwrap();
    let mut p3 = build_player(
        &exe3,
        "exe3",
        0,
        &["gutstrgt"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |_| {},
        |_| {},
    );
    p3.set_modern_preset(Some(gutstrgt));
    enter_fight(&mut p3, &[0]);

    p3.set_assist_buttons(true, false);
    let mut emitted3 = Vec::new();
    for t in 0..60 {
        let was_active = t == 0 || p3.modern_sequence_active();
        assert!(p3.tick(0));
        if t == 0 {
            p3.set_assist_buttons(false, false);
        }
        if was_active {
            emitted3.push(p3.last_effective_buttons());
        }
        if !p3.modern_sequence_active() && t > 0 {
            break;
        }
    }
    let mut expected3 = vec![keys::A; STEP_TICKS as usize];
    for &step_word in &gutstrgt.steps[..gutstrgt.steps.len() - 1] {
        expected3.extend(std::iter::repeat_n(mirror_word(step_word, false), STEP_TICKS as usize));
    }
    let last3 = mirror_word(*gutstrgt.steps.last().unwrap(), false);
    expected3.extend([last3, last3]);
    assert_eq!(emitted3, expected3, "EXE3 GutStrgt must emit exact 5t launch + 6x5t steps + 2t finish");
}

#[test]
fn standalone_back_special_token_bucket_and_round_reset() {
    let content = exe6_content();
    let shield_prog = saito_match::ids::entry(&content, "exe6", "navicust_programs", "shield").expect("exe6 shield program");

    let mut player = build_player(
        &content,
        "exe6",
        0,
        &["cannon"],
        &["areagrab"],
        Opponent { in_fight: InFight::SecondPad, on_custom_screen: OnCustomScreen::PicksFirst },
        |m| {
            set_navicust(
                &content,
                &mut m.sides[0],
                &[PlacedProgram { program: shield_prog, color: 0, x: 3, y: 3, rotation: 0, compressed: false }],
                0,
            );
        },
        |setup| {
            setup.host_keys = saito_battle::setup::HostKeys::NONE;
        },
    );
    player.set_modern_preset(None);
    enter_fight(&mut player, &[0]);
    assert_eq!(player.back_special_charges(), BACK_SPECIAL_MAX_CHARGES);
    assert_eq!(player.back_special_recharge(), 0);

    let back_dir = player.battle().player_back_special_key(0);
    assert_eq!(back_dir, keys::LEFT);

    // 1) Fire 1st B+← while pre-holding `keys::B | keys::LEFT` -> 1t release pulse, then fire on next tick.
    for _ in 0..2 {
        assert!(player.tick(keys::B | keys::LEFT));
    }
    assert_ne!(player.battle().player_held_buttons(0) & (keys::B | keys::LEFT), 0);

    player.set_assist_buttons(false, true);
    assert!(player.tick(keys::B | keys::LEFT));
    assert_eq!(
        player.last_effective_buttons() & (keys::B | keys::LEFT),
        0,
        "pre-held B/LEFT must emit 1-tick release pulse first"
    );
    assert_eq!(player.back_special_charges(), 1);
    assert_eq!(player.back_special_recharge(), BACK_SPECIAL_RECHARGE_TICKS);

    player.set_assist_buttons(false, false);
    assert!(player.tick(keys::B | keys::LEFT));
    assert_eq!(player.last_effective_buttons() & (keys::B | back_dir), keys::B | back_dir);
    assert_eq!(player.battle().player_active_action_key(0), Some("megaman/shield/action"));
    assert_eq!(player.back_special_recharge(), BACK_SPECIAL_RECHARGE_TICKS - 1);

    let mut action_ticks = 1u16;
    while player.battle().player_active_action_key(0).is_some() {
        assert!(player.tick(0));
        action_ticks += 1;
        assert!(action_ticks < 45, "shield action itself should finish well before 60t recharge");
    }
    assert_eq!(player.back_special_charges(), 1);

    // 2) EXE4 `megaman/shield` has 0 cooldown (`LOCKOUT=0`, 20t hold), letting us verify:
    //    2 shortcut presses drop charges 2 -> 1 -> 0 within 45t, 3rd shortcut at 0 is blocked,
    //    AND manual `keys::B | keys::LEFT` STILL fires shield on the very next tick!
    let exe4 = exe4_content();
    let exe4_shield = saito_match::ids::entry(&exe4, "exe4", "navicust_programs", "shield").expect("exe4 shield program");
    let mut exe4_player = build_player(
        &exe4,
        "exe4",
        0,
        &["cannon"],
        &["cannon"],
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        |m| {
            set_navicust(
                &exe4,
                &mut m.sides[0],
                &[PlacedProgram { program: exe4_shield, color: 0, x: 3, y: 3, rotation: 0, compressed: false }],
                0,
            );
        },
        |_| {},
    );
    exe4_player.set_modern_preset(None);
    enter_fight(&mut exe4_player, &[0]);
    for _ in 0..2 {
        exe4_player.set_assist_buttons(false, true);
        assert!(exe4_player.tick(0));
        exe4_player.set_assist_buttons(false, false);
        assert_eq!(exe4_player.battle().player_active_action_key(0), Some("megaman/shield/action"));
        while exe4_player.battle().player_active_action_key(0).is_some() {
            assert!(exe4_player.tick(0));
        }
    }
    assert_eq!(exe4_player.back_special_charges(), 0);
    assert!(exe4_player.back_special_recharge() > 10);

    // 3rd B+← shortcut at 0 charges is blocked, while manual `keys::B | LEFT` STILL fires shield!
    exe4_player.set_assist_buttons(false, true);
    assert!(exe4_player.tick(0));
    exe4_player.set_assist_buttons(false, false);
    assert_eq!(exe4_player.last_effective_buttons() & (keys::B | keys::LEFT), 0);
    assert_ne!(
        exe4_player.battle().player_active_action_key(0),
        Some("megaman/shield/action"),
        "B+← shortcut must not fire at 0 charges"
    );
    assert!(exe4_player.tick(keys::B | keys::LEFT));
    assert_eq!(
        exe4_player.battle().player_active_action_key(0),
        Some("megaman/shield/action"),
        "manual B+← must remain unrestricted even at 0 shortcut charges"
    );

    // On EXE6 `player`, spend a 2nd charge quickly if needed so `charges < 2` and `recharge > 0` for freeze checks.
    while player.battle().player_active_action_key(0).is_some() {
        assert!(player.tick(0));
    }
    if player.back_special_recharge() <= 10 && player.back_special_charges() > 0 {
        player.set_assist_buttons(false, true);
        assert!(player.tick(0));
        player.set_assist_buttons(false, false);
    }
    assert!(player.back_special_charges() < BACK_SPECIAL_MAX_CHARGES && player.back_special_recharge() > 0);

    // 4a) Freeze during both host pause (`Player::advance`) and in-game START pause (`battle.paused`).
    let before_host_pause = (player.back_special_charges(), player.back_special_recharge());
    assert!(player.set_paused(true));
    assert_eq!(player.advance(std::time::Duration::from_millis(250), 0), 0);
    assert_eq!(
        (player.back_special_charges(), player.back_special_recharge()),
        before_host_pause,
        "recharge must freeze across host pause advance()"
    );
    assert!(player.set_paused(false));

    assert!(player.tick(keys::START));
    assert!(player.battle().paused, "START must enter in-game pause");
    let before_pause = (player.back_special_charges(), player.back_special_recharge());
    for _ in 0..15 {
        assert!(player.tick(0));
        assert_eq!(
            (player.back_special_charges(), player.back_special_recharge()),
            before_pause,
            "recharge must freeze while battle is paused"
        );
    }
    assert!(player.tick(keys::START));
    assert!(player.tick(0));
    assert!(!player.battle().paused, "START must exit in-game pause");

    // 4b) Freeze during opponent Dimming (`areagrab`).
    player.live_mut().unwrap().set_second_pad(Some(keys::A));
    let mut dimmed_ticks = 0usize;
    let mut frozen_dim: Option<(u8, u16)> = None;
    for _ in 0..200 {
        let was_dimmed = player.battle().is_dimmed();
        if was_dimmed && frozen_dim.is_none() {
            frozen_dim = Some((player.back_special_charges(), player.back_special_recharge()));
        }
        assert!(player.tick(0));
        player.live_mut().unwrap().set_second_pad(None);
        if was_dimmed {
            dimmed_ticks += 1;
            assert_eq!(
                Some((player.back_special_charges(), player.back_special_recharge())),
                frozen_dim,
                "recharge must freeze while dimmed"
            );
        } else if frozen_dim.is_some() {
            break;
        }
    }
    assert!(dimmed_ticks >= 10, "expected >=10 dimmed ticks from opponent AreaGrab, got {dimmed_ticks}");

    // 4c) Freeze during Custom Screen (`mode::CUSTOM`).
    player.set_training(Training { full_gauge: true, chip_draw: ChipDraw::Shuffled, ..Default::default() });
    for i in 0..80 {
        assert!(player.tick(if i % 8 == 0 { keys::L } else { 0 }));
        if player.battle().round.mode == mode::CUSTOM {
            break;
        }
    }
    assert_eq!(player.battle().round.mode, mode::CUSTOM, "expected custom screen to open");
    if player.back_special_charges() == BACK_SPECIAL_MAX_CHARGES {
        // Exit once if charge hit 2 right on opening, spend 1 charge, then reopen.
        player.set_training(Training::default());
        enter_fight(&mut player, &[]);
        player.set_assist_buttons(false, true);
        assert!(player.tick(0));
        player.set_assist_buttons(false, false);
        player.set_training(Training { full_gauge: true, chip_draw: ChipDraw::Shuffled, ..Default::default() });
        for i in 0..80 {
            assert!(player.tick(if i % 8 == 0 { keys::L } else { 0 }));
            if player.battle().round.mode == mode::CUSTOM {
                break;
            }
        }
        assert_eq!(player.battle().round.mode, mode::CUSTOM, "expected custom screen to reopen");
    }
    assert!(player.back_special_charges() < BACK_SPECIAL_MAX_CHARGES && player.back_special_recharge() > 0);
    let before_custom = (player.back_special_charges(), player.back_special_recharge());
    for _ in 0..25 {
        assert!(player.tick(0));
        assert_eq!(
            (player.back_special_charges(), player.back_special_recharge()),
            before_custom,
            "recharge must freeze during custom screen"
        );
    }
    player.set_training(Training::default());
    enter_fight(&mut player, &[]);

    // 5) Exact 60t / 120t recharge measurement.
    for _ in 0..150 {
        if player.back_special_charges() == BACK_SPECIAL_MAX_CHARGES {
            break;
        }
        assert!(player.tick(0));
    }
    assert_eq!((player.back_special_charges(), player.back_special_recharge()), (2, 0));

    player.set_assist_buttons(false, true);
    assert!(player.tick(0));
    player.set_assist_buttons(false, false);
    assert_eq!((player.back_special_charges(), player.back_special_recharge()), (1, BACK_SPECIAL_RECHARGE_TICKS));
    for tick in 1..=BACK_SPECIAL_RECHARGE_TICKS {
        assert!(player.tick(0));
        if tick < BACK_SPECIAL_RECHARGE_TICKS {
            assert_eq!(player.back_special_charges(), 1, "must stay at 1 charge at tick {tick}");
            assert_eq!(player.back_special_recharge(), BACK_SPECIAL_RECHARGE_TICKS - tick);
        } else {
            assert_eq!(player.back_special_charges(), 2, "must refill +1 at exact 60th live tick");
            assert_eq!(player.back_special_recharge(), 0);
        }
    }

    // Spend both charges quickly -> verify +1 at tick 60 and +2 at tick 120.
    player.set_assist_buttons(false, true);
    assert!(player.tick(0));
    player.set_assist_buttons(false, false);
    assert_eq!((player.back_special_charges(), player.back_special_recharge()), (1, 60));
    assert!(player.tick(0)); // tick 1 -> recharge 59
    player.set_assist_buttons(false, true);
    assert!(player.tick(0)); // tick 2 -> recharge 58, charges drop 1 -> 0
    player.set_assist_buttons(false, false);
    assert_eq!((player.back_special_charges(), player.back_special_recharge()), (0, 58));

    for t in 3..=120u16 {
        assert!(player.tick(0));
        if t < 60 {
            assert_eq!(player.back_special_charges(), 0, "tick {t}");
        } else if t < 120 {
            assert_eq!(player.back_special_charges(), 1, "tick {t}");
        } else {
            assert_eq!(player.back_special_charges(), 2, "tick {t}");
            assert_eq!(player.back_special_recharge(), 0, "tick {t}");
        }
    }

    // 6) Verify `session.new_round` resets charges back to 2 and recharge to 0.
    let mut m = saito_match::pick::live(&content, "exe6", 1, None).expect("live match");
    assert!(m.rounds.len() >= 2, "triple battle has >=2 rounds");
    m.seed = Some(1);
    set_navicust(
        &content,
        &mut m.sides[0],
        &[PlacedProgram { program: shield_prog, color: 0, x: 3, y: 3, rotation: 0, compressed: false }],
        0,
    );
    m.sides[1]
        .set_fact(&content, saito_battle::content::PlayerFact::BaseHp.name(), &[Fact::Value(Value::Int(1))])
        .expect("set 1 HP opponent");
    let set = Set::of(&content, &m, 1);
    let live = LivePlayer::against(
        set,
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        1,
    )
    .with_input_delay(0);
    let mut multi = Player::with(dummy_renderer(), None, None, Box::new(live));
    enter_fight(&mut multi, &[]);
    assert_eq!(multi.battle().objects.get(multi.battle().player(1).unwrap()).hp, 1);

    multi.set_assist_buttons(false, true);
    assert!(multi.tick(0));
    multi.set_assist_buttons(false, false);
    assert_eq!(multi.back_special_charges(), 1);
    while multi.battle().player_active_action_key(0).is_some() {
        assert!(multi.tick(0));
    }
    let mut ko_confirmed = false;
    let mut entered_round_2 = false;
    for t in 0..800 {
        assert!(multi.tick(if t % 8 < 2 { keys::B } else { 0 }));
        if !ko_confirmed && multi.battle().is_battle_over() {
            ko_confirmed = true;
            assert!(
                multi.back_special_charges() < BACK_SPECIAL_MAX_CHARGES,
                "expected <2 charges before Round 2 reset"
            );
        }
        if multi.battle().setup.score.wins == 1 {
            entered_round_2 = true;
            break;
        }
    }
    assert!(entered_round_2, "expected Round 2 after KOing 1-HP opponent");
    assert_eq!(
        (multi.back_special_charges(), multi.back_special_recharge()),
        (BACK_SPECIAL_MAX_CHARGES, 0),
        "new round must reset B+← token bucket to full (2 charges, 0 recharge)"
    );
}

struct StallingDriver {
    inner: Box<dyn Driver>,
    frames: u32,
}

impl Driver for StallingDriver {
    fn start(&mut self) -> Battle {
        self.inner.start()
    }

    fn next(&mut self, b: &Battle, input: PlayerTick) -> Option<Step> {
        self.inner.next(b, input)
    }

    fn layers(&self) -> [Option<&saito_battle::custom::Layer>; 2] {
        self.inner.layers()
    }

    fn layer_mut(&mut self, side: u8) -> Option<&mut saito_battle::custom::Layer> {
        self.inner.layer_mut(side)
    }

    fn follow(&mut self, b: &Battle) {
        self.inner.follow(b);
    }

    fn delays(&self) -> [u8; 2] {
        self.inner.delays()
    }

    fn input_lead(&self, side: u8) -> u32 {
        self.inner.input_lead(side)
    }

    fn run_frame(&mut self, _input: PlayerTick, _shown: &mut Battle) -> Option<Result<Ran, Stop>> {
        let f = self.frames;
        self.frames += 1;
        // Stall every odd frame (Ran::default() has advanced=false -> Session::fresh=false).
        (f % 2 == 1).then(|| Ok(Ran::default()))
    }

    fn round_ended(&mut self, b: &Battle) -> Option<After> {
        self.inner.round_ended(b)
    }

    fn position(&self) -> String {
        self.inner.position()
    }

    fn real_time(&self) -> bool {
        true
    }
}

#[test]
fn netplay_stall_invariance_and_strp_replay_digest_parity() {
    let content = exe6_content();
    let shield_prog = saito_match::ids::entry(&content, "exe6", "navicust_programs", "shield").expect("exe6 shield program");
    let lifeswrd = preset_by_id("exe6/varswrd-lifeswrd").unwrap();

    // --- Part A: Netplay stall (`!session.fresh`) invariance ---
    let mut m_stall = saito_match::pick::live(&content, "exe6", 1, None).expect("live match");
    m_stall.rounds.truncate(1);
    m_stall.seed = Some(1);
    set_navicust(
        &content,
        &mut m_stall.sides[0],
        &[PlacedProgram { program: shield_prog, color: 0, x: 3, y: 3, rotation: 0, compressed: false }],
        0,
    );
    let mut setup_stall = m_stall.round(&content, 1);
    setup_stall.settings.background = BackgroundId(0);
    for stats in &mut setup_stall.navi_stats {
        stats.hp = 2000;
        stats.max_hp = 2000;
    }
    let (local_bf, local_sf) = fill_folder(&content, &["varswrd"]);
    let (other_bf, other_sf) = fill_folder(&content, &["cannon"]);
    setup_stall.players[0].folder = local_bf;
    setup_stall.players[1].folder = other_bf;
    let live_inner = LivePlayer::against(
        Set::new(content.clone(), setup_stall, [local_sf, other_sf]),
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        1,
    )
    .with_input_delay(0);
    let driver = StallingDriver { inner: Box::new(live_inner), frames: 0 };
    let mut stalled = Player::with(dummy_renderer(), None, None, Box::new(driver));
    assert!(stalled.real_time());
    stalled.set_modern_preset(Some(lifeswrd));
    enter_fight(&mut stalled, &[0]);

    stalled.set_assist_buttons(false, true);
    let mut spent = false;
    for _ in 0..4 {
        assert!(stalled.tick(0));
        if stalled.back_special_charges() == 1 {
            spent = true;
            break;
        }
    }
    stalled.set_assist_buttons(false, false);
    assert!(spent, "B+← must consume 1 charge on the first fresh frame");
    wait_until_idle(&mut stalled, 200);
    assert_eq!(stalled.battle().player_next_chip_key(0), Some("varswrd"));

    let mut stalled_frames_seen = 0usize;
    let mut fresh_frames_seen = 0usize;
    stalled.set_assist_buttons(true, false);
    let mut saw_wait = false;
    let mut resolved_chip: Option<String> = None;
    for _ in 0..160 {
        let prev_ticks = stalled.ticks();
        let prev_recharge = stalled.back_special_recharge();
        let prev_charges = stalled.back_special_charges();
        let prev_active = stalled.modern_sequence_active();
        assert!(stalled.tick(0));
        if stalled.ticks() == prev_ticks {
            stalled_frames_seen += 1;
            assert_eq!(stalled.back_special_recharge(), prev_recharge, "stall must not advance B+← recharge");
            assert_eq!(stalled.back_special_charges(), prev_charges, "stall must not change B+← charges");
            assert_eq!(stalled.modern_sequence_active(), prev_active, "stall must not advance Modern state");
        } else {
            fresh_frames_seen += 1;
            if fresh_frames_seen == 1 {
                stalled.set_assist_buttons(false, false);
            }
        }
        let b = stalled.battle();
        if b.player_active_action_key(0) == Some("varswrd/action") {
            saw_wait = true;
        } else if saw_wait && let Some(c) = active_attack_chip_key(b, 0) {
            resolved_chip = Some(c.to_string());
            break;
        }
    }
    assert!(stalled_frames_seen >= 15, "expected stalled frames during Modern sequence, saw {stalled_frames_seen}");
    assert_eq!(resolved_chip.as_deref(), Some("lifesrd"), "Modern LifeSwrd must complete intact across netplay stalls");

    // --- Part B: STRP replay digest parity & metadata ---
    let mut m = saito_match::pick::live(&content, "exe6", 7, None).expect("legal exe6 match");
    m.rounds.truncate(1);
    m.seed = Some(7);
    let mut folder = m.sides[0].folder(&content);
    let varswrd_fc = folder_chip(&content, "varswrd");
    if let Some(pos) = folder.chips.iter().position(|c| c.is_some_and(|fc| fc.id == varswrd_fc.id)) {
        folder.chips.swap(0, pos);
    } else {
        folder.chips[0] = Some(varswrd_fc);
    }
    folder.regular = Some(0);
    m.sides[0].set_folder(&content, &folder).expect("set legal folder");
    set_navicust(
        &content,
        &mut m.sides[0],
        &[PlacedProgram { program: shield_prog, color: 0, x: 3, y: 3, rotation: 0, compressed: false }],
        0,
    );
    m.sides[1]
        .set_fact(&content, saito_battle::content::PlayerFact::BaseHp.name(), &[Fact::Value(Value::Int(1))])
        .expect("set 1 HP opponent for fast replay finish");
    let problems = saito_match::check_match(&content, &m);
    assert!(problems.is_empty(), "replay test match must pass check_match: {problems:?}");

    let sink = MemSink::default();
    let mut info = Info::of(MatchKind::Offline, 0);
    info.modern_players = [true, false];
    let live = LivePlayer::against(
        Set::of(&content, &m, 7),
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        7,
    )
    .with_input_delay(0);
    let mut rec_player = Player::with(dummy_renderer(), None, None, Box::new(live));
    rec_player
        .record(Recorder::new(Box::new(sink.clone()), &content, &m, &info).expect("recorder"))
        .expect("attach recorder");
    rec_player.set_modern_preset(Some(lifeswrd));

    for _ in 0..200 {
        if is_choosing(rec_player.battle(), 0) {
            break;
        }
        assert!(rec_player.tick(0));
    }
    let varswrd_slot = find_custom_slot(rec_player.battle(), 0, "varswrd").expect("regular varswrd in opening hand");
    enter_fight(&mut rec_player, &[varswrd_slot]);

    // 1) Fire standalone B+← shield.
    rec_player.set_assist_buttons(false, true);
    assert!(rec_player.tick(0));
    rec_player.set_assist_buttons(false, false);
    assert_eq!(rec_player.battle().player_active_action_key(0), Some("megaman/shield/action"));
    while rec_player.battle().player_active_action_key(0).is_some() {
        assert!(rec_player.tick(0));
    }
    wait_until_idle(&mut rec_player, 60);

    // 2) Fire Modern Mode VarSwrd -> LifeSrd.
    rec_player.set_assist_buttons(true, false);
    let mut saw_varswrd = false;
    let mut got_lifesrd = false;
    for t in 0..80 {
        assert!(rec_player.tick(0));
        if t == 0 {
            rec_player.set_assist_buttons(false, false);
        }
        let b = rec_player.battle();
        if b.player_active_action_key(0) == Some("varswrd/action") {
            saw_varswrd = true;
        } else if saw_varswrd && active_attack_chip_key(b, 0) == Some("lifesrd") {
            got_lifesrd = true;
            break;
        }
    }
    assert!(got_lifesrd, "recorded match must execute Modern LifeSrd");

    let mut finished = false;
    for t in 0..2500 {
        let b = rec_player.battle();
        let btn = if b.round.mode == mode::CUSTOM {
            if is_choosing(b, 0) {
                rec_player.choose(ScreenChoice::Ok);
            }
            0
        } else if t % 8 < 2 {
            keys::B
        } else {
            0
        };
        if !rec_player.tick(btn) {
            finished = true;
            break;
        }
    }
    assert!(finished, "recorded match should finish cleanly");
    assert_eq!(rec_player.recording_failed(), None);

    let replay = Replay::read(&sink.bytes()).expect("read STRP replay");
    assert_eq!(replay.info.modern_players, [true, false]);

    let outcome = play_out(&content, &replay).expect("play_out replay");
    assert_eq!(outcome.diverged, None, "STRP replay must reproduce with exact digest parity");
    assert_eq!(outcome.stopped, None);

    let mut replay_player = Player::with(
        dummy_renderer(),
        None,
        None,
        Box::new(ReplayPlayer::new(&content, &replay, Some(0)).expect("ReplayPlayer")),
    );
    replay_player.set_modern_preset(None);
    let mut replay_ticks = 0u64;
    while replay_player.tick(0) {
        replay_ticks += 1;
        assert!(replay_ticks <= outcome.ticks + 10);
    }
    assert_eq!(replay_ticks, outcome.ticks);
}

#[test]
fn preset_table_covers_all_41_presets() {
    assert_eq!(PRESETS.len(), 41);
    assert_eq!(presets_for_game("exe2").len(), 8);
    assert_eq!(presets_for_game("exe3").len(), 9);
    assert_eq!(presets_for_game("exe4").len(), 8);
    assert_eq!(presets_for_game("exe5").len(), 8);
    assert_eq!(presets_for_game("exe6").len(), 8);
}

fn build_exe3_deltaray_player(
    content: &Arc<Content>,
    side: u8,
    chips: &[&str],
    input_delay: u32,
    modern_preset: Option<&'static Preset>,
) -> Player {
    let mut m = saito_match::pick::live(content, "exe3", 1, None).expect("live exe3 match");
    m.rounds.truncate(1);
    m.seed = Some(1);
    let mut setup = m.round(content, 1);
    setup.local_side = side;
    setup.settings.background = BackgroundId(0);
    for stats in &mut setup.navi_stats {
        stats.hp = 2000;
        stats.max_hp = 2000;
    }
    let (local_bf, local_sf) = fill_folder(content, chips);
    let (other_bf, other_sf) = fill_folder(content, &["cannon"]);
    let local = side as usize;
    let other = 1 - local;
    setup.players[local].folder = local_bf;
    setup.players[other].folder = other_bf;
    let mut folders = [other_sf, other_sf];
    folders[local] = local_sf;
    let set = Set::new(content.clone(), setup, folders);
    let live = LivePlayer::against(
        set,
        Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
        1,
    )
    .with_input_delay(input_delay);
    let mut player = Player::with(dummy_renderer(), None, None, Box::new(live));
    player.set_modern_preset(modern_preset);
    player
}

fn fire_deltaray_and_measure(
    player: &mut Player,
    side: u8,
    mut buttons_while_dimmed: impl FnMut(usize, &Battle) -> u16,
) -> (u16, u8) {
    let other = 1 - side;
    let hp_before = player.battle().objects.get(player.battle().player(other).unwrap()).hp;
    // Launch DeltaRay with a single A press, then release A until dimming starts.
    assert!(player.tick(keys::A));
    let mut saw_dim = false;
    let mut dim_tick = 0usize;
    let mut max_slashes = 0u8;
    for _ in 0..450 {
        let b = player.battle();
        if let Some(dr) = b.exe3_deltaray_state(side) {
            max_slashes = max_slashes.max(dr.slashes);
        }
        if b.is_dimmed() {
            saw_dim = true;
            let btn = buttons_while_dimmed(dim_tick, b);
            dim_tick += 1;
            assert!(player.tick(btn));
        } else if saw_dim {
            break;
        } else {
            assert!(player.tick(0));
        }
    }
    assert!(saw_dim, "DeltaRay must enter dimming");
    let hp_after = player.battle().objects.get(player.battle().player(other).unwrap()).hp;
    (hp_before - hp_after, max_slashes)
}

#[test]
fn exe3_modern_deltaray_mash_a_assist() {
    let content = exe3_content();
    let exe3_modern = preset_by_id("exe3/varswrd-longswrd").unwrap();
    let exe3_gut = preset_by_id("exe3/gutimpct").unwrap();

    // 1) Classic mode contrast: mashing A during DeltaRay disqualifies early -> only 1 slash (220 dmg).
    {
        let mut classic = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, None);
        enter_fight(&mut classic, &[0]);
        let (dmg, slashes) = fire_deltaray_and_measure(&mut classic, 0, |t, _| if t % 2 == 0 { keys::A } else { 0 });
        assert_eq!((dmg, slashes), (220, 1), "Classic mode mashing A must still suffer original early-A disqualification");
    }

    // 2) Modern mode (delay 0, Side 0 & Side 1, any EXE3 preset): mashing A lands all 3 slashes (660 dmg).
    for (side, preset) in [(0u8, exe3_modern), (1u8, exe3_gut)] {
        let mut p = build_exe3_deltaray_player(&content, side, &["deltaray"], 0, Some(preset));
        enter_fight(&mut p, &[0]);
        let (dmg, slashes) = fire_deltaray_and_measure(&mut p, side, |t, _| if t % 3 == 0 { keys::A } else { 0 });
        assert_eq!((dmg, slashes), (660, 3), "EXE3 Modern mash-A side {side} ({}) must land all 3 slashes", preset.id);
    }

    // 3) Modern mode: no A press during DeltaRay -> 1 slash only (220 dmg), never auto-chains.
    {
        let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, Some(exe3_modern));
        enter_fight(&mut p, &[0]);
        let (dmg, slashes) = fire_deltaray_and_measure(&mut p, 0, |_, _| 0);
        assert_eq!((dmg, slashes), (220, 1), "Modern DeltaRay must not auto-chain without pressing A");
    }

    // 4) Modern mode: holding A continuously from pre-warp without tapping -> 1 slash only (mash, not hold).
    {
        let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, Some(exe3_modern));
        enter_fight(&mut p, &[0]);
        let (dmg, slashes) = fire_deltaray_and_measure(&mut p, 0, |_, _| keys::A);
        assert_eq!((dmg, slashes), (220, 1), "Holding A without tapping must not auto-chain (EXE4-6 mash semantics)");
    }

    // 5) Modern mode: single early tap during slash 1 pre-window only -> exactly 2 slashes (440 dmg).
    {
        let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, Some(exe3_modern));
        enter_fight(&mut p, &[0]);
        let mut tapped_once = false;
        let (dmg, slashes) = fire_deltaray_and_measure(&mut p, 0, |_, b| {
            if !tapped_once && b.exe3_deltaray_state(0).is_some_and(|s| s.stage == 1) {
                tapped_once = true;
                keys::A
            } else {
                0
            }
        });
        assert!(tapped_once);
        assert_eq!((dmg, slashes), (440, 2), "A single early tap in slash 1 must chain exactly into slash 2 (440 dmg)");
    }

    // 6) Modern mode: two back-to-back DeltaRays in the same round both execute all 3 slashes.
    {
        let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, Some(exe3_modern));
        enter_fight(&mut p, &[0, 1]);
        let (d1, s1) = fire_deltaray_and_measure(&mut p, 0, |t, _| if t % 2 == 0 { keys::A } else { 0 });
        assert_eq!((d1, s1), (660, 3), "first DeltaRay must land 3 slashes");
        wait_until_idle(&mut p, 120);
        // Wait out the opponent's 120-tick post-hit mercy invincibility before launching the second DeltaRay.
        for _ in 0..130 {
            assert!(p.tick(0));
        }
        let (d2, s2) = fire_deltaray_and_measure(&mut p, 0, |t, _| if t % 2 == 0 { keys::A } else { 0 });
        assert_eq!(s2, 3, "second DeltaRay in same round must execute all 3 slashes (dealt {d2} dmg to remaining HP)");
        assert!(d2 >= 340, "second DeltaRay must finish the remaining opponent HP, got {d2}");
    }

    // 7) High input delay (4 ticks default netplay, 10 ticks max): mashing A still lands all 3 slashes!
    for delay in [4u32, 10u32] {
        let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], delay, Some(exe3_modern));
        enter_fight(&mut p, &[0]);
        let (dmg, slashes) = fire_deltaray_and_measure(&mut p, 0, |t, _| if t % 2 == 0 { keys::A } else { 0 });
        assert_eq!((dmg, slashes), (660, 3), "EXE3 Modern DeltaRay mash-A must land 3 slashes at input_delay={delay}");
    }

    // 8) Netplay stall invariance (`!session.fresh`): mashing A across stalls still lands 3 slashes.
    {
        let mut m = saito_match::pick::live(&content, "exe3", 1, None).expect("live exe3 match");
        m.rounds.truncate(1);
        m.seed = Some(1);
        let mut setup = m.round(&content, 1);
        setup.settings.background = BackgroundId(0);
        for stats in &mut setup.navi_stats {
            stats.hp = 2000;
            stats.max_hp = 2000;
        }
        let (local_bf, local_sf) = fill_folder(&content, &["deltaray"]);
        let (other_bf, other_sf) = fill_folder(&content, &["cannon"]);
        setup.players[0].folder = local_bf;
        setup.players[1].folder = other_bf;
        let live = LivePlayer::against(
            Set::new(content.clone(), setup, [local_sf, other_sf]),
            Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
            1,
        )
        .with_input_delay(4);
        let mut stalled = Player::with(dummy_renderer(), None, None, Box::new(StallingDriver { inner: Box::new(live), frames: 0 }));
        stalled.set_modern_preset(Some(exe3_modern));
        enter_fight(&mut stalled, &[0]);
        let hp_before = stalled.battle().objects.get(stalled.battle().player(1).unwrap()).hp;
        // Hold A until one fresh frame consumes the chip launch.
        let t0 = stalled.ticks();
        while stalled.ticks() == t0 {
            assert!(stalled.tick(keys::A));
        }
        let mut saw_dim = false;
        let mut max_slashes = 0u8;
        for f in 0..900 {
            let b = stalled.battle();
            if let Some(dr) = b.exe3_deltaray_state(0) {
                max_slashes = max_slashes.max(dr.slashes);
            }
            if b.is_dimmed() {
                saw_dim = true;
                assert!(stalled.tick(if f % 3 == 0 { keys::A } else { 0 }));
            } else if saw_dim {
                break;
            } else {
                assert!(stalled.tick(0));
            }
        }
        let hp_after = stalled.battle().objects.get(stalled.battle().player(1).unwrap()).hp;
        assert_eq!((hp_before - hp_after, max_slashes), (660, 3), "DeltaRay mash-A must land 3 slashes across netplay stalls");
    }

    // 9) STRP replay parity: legal EXE3 Blue match recording Modern DeltaRay replays with zero divergence.
    {
        let mut m = saito_match::pick::live(&content, "exe3", 9, None).expect("legal exe3 match");
        m.rounds.truncate(1);
        m.seed = Some(9);
        // Build a legal 30-chip Blue folder: 1 DeltaRay Z + 29 *-coded Standard chips (at most 4 copies each)
        // so we can pick 5 chips per custom turn and quickly reach DeltaRay past EXE3's `giga_holdback` (slot >= 10).
        let star_standards: Vec<FolderChip> = (0..content.defs.chips.len())
            .filter_map(|i| {
                let h = ChipHandle(i as u16);
                let c = content.chip(h);
                if c.class == saito_battle::content::ChipClass::Standard
                    && let Some(&star) = c.codes.iter().find(|code| code.letter() == '*')
                {
                    Some(FolderChip::new(h, star))
                } else {
                    None
                }
            })
            .take(8)
            .collect();
        assert!(star_standards.len() >= 8);
        let mut folder = m.sides[0].folder(&content);
        let dr_fc = folder_chip(&content, "deltaray");
        folder.chips[0] = Some(dr_fc);
        for i in 1..30 {
            folder.chips[i] = Some(star_standards[(i - 1) / 4]);
        }
        folder.regular = None;
        m.sides[0].set_folder(&content, &folder).expect("set legal exe3 folder with deltaray");
        m.sides[1]
            .set_fact(&content, saito_battle::content::PlayerFact::BaseHp.name(), &[Fact::Value(Value::Int(660))])
            .expect("set 660 HP opponent");
        // Clear opponent NaviCust (avoid random Beat Support cancelling our Giga chip) and use a flat stage.
        set_navicust(&content, &mut m.sides[1], &[], 0);
        m.rounds[0].stage = saito_match::ids::stage(&content, "exe3", "light-1");
        assert!(m.rounds[0].stage.is_some());
        let problems = saito_match::check_match(&content, &m);
        assert!(problems.is_empty(), "replay match must pass check_match: {problems:?}");

        let sink = MemSink::default();
        let mut info = Info::of(MatchKind::Offline, 0);
        info.modern_players = [true, false];
        let live = LivePlayer::against(
            Set::of(&content, &m, 9),
            Opponent { in_fight: InFight::StandsStill, on_custom_screen: OnCustomScreen::PicksNothing },
            9,
        )
        .with_input_delay(4);
        let mut rec = Player::with(dummy_renderer(), None, None, Box::new(live));
        rec.record(Recorder::new(Box::new(sink.clone()), &content, &m, &info).expect("recorder"))
            .expect("attach recorder");
        rec.set_modern_preset(Some(exe3_modern));

        let mut fired_deltaray = false;
        for _turn in 0..8 {
            for _ in 0..600 {
                if is_choosing(rec.battle(), 0) {
                    break;
                }
                assert!(rec.tick(0));
            }
            assert!(is_choosing(rec.battle(), 0), "expected custom screen choosing phase");
            if let Some(slot) = find_custom_slot(rec.battle(), 0, "deltaray") {
                enter_fight(&mut rec, &[slot]);
                let (dmg, slashes) = fire_deltaray_and_measure(&mut rec, 0, |t, _| if t % 2 == 0 { keys::A } else { 0 });
                assert_eq!((dmg, slashes), (660, 3), "recorded EXE3 Modern DeltaRay must land 3 slashes");
                fired_deltaray = true;
                break;
            }
            // All non-DeltaRay chips are `*` code: pick 5 to cycle through the deck fast.
            enter_fight(&mut rec, &[0, 1, 2, 3, 4]);
            for t in 0..900 {
                if rec.battle().round.mode == mode::CUSTOM {
                    break;
                }
                assert!(rec.tick(if t % 16 == 0 { keys::L } else { 0 }));
            }
        }
        assert!(fired_deltaray, "replay test must draw and fire DeltaRay");

        let mut finished = false;
        for _ in 0..600 {
            if !rec.tick(0) {
                finished = true;
                break;
            }
        }
        assert!(finished, "660-HP opponent should be KO'd by 3-slash DeltaRay");
        assert_eq!(rec.recording_failed(), None);
        let replay = Replay::read(&sink.bytes()).expect("read STRP replay");
        let outcome = play_out(&content, &replay).expect("play_out EXE3 replay");
        assert_eq!(outcome.diverged, None, "EXE3 Modern DeltaRay STRP replay must reproduce with zero divergence");
    }

    // 10) Real NetPlayer two-peer match (default input_delay = 4 & input_delay = 8):
    //     Verify `assist_input_delay` aligns accurately with NetPlayer's `present_delay`.
    {
        use saito_frontend::netplay::{Channel, NetOptions, NetPlayer};
        use std::cell::RefCell;
        use std::collections::VecDeque;
        use std::rc::Rc;

        struct MemChannel {
            tx: Rc<RefCell<VecDeque<Vec<u8>>>>,
            rx: Rc<RefCell<VecDeque<Vec<u8>>>>,
            buf: Vec<u8>,
        }
        impl Channel for MemChannel {
            fn send(&mut self, frame: &[u8]) -> Result<(), String> {
                self.tx.borrow_mut().push_back(frame.to_vec());
                Ok(())
            }
            fn recv(&mut self) -> Result<Option<&[u8]>, String> {
                match self.rx.borrow_mut().pop_front() {
                    Some(v) => {
                        self.buf = v;
                        Ok(Some(&self.buf))
                    }
                    None => Ok(None),
                }
            }
        }

        for delay in [0u32, 4u32, 8u32] {
            let mut m = saito_match::pick::live(&content, "exe3", 1, None).expect("live exe3 match");
            m.rounds.truncate(1);
            m.seed = Some(1);
            let mut setup = m.round(&content, 1);
            setup.settings.background = BackgroundId(0);
            for stats in &mut setup.navi_stats {
                stats.hp = 2000;
                stats.max_hp = 2000;
            }
            let (dr_bf, dr_sf) = fill_folder(&content, &["deltaray"]);
            let (cn_bf, cn_sf) = fill_folder(&content, &["cannon"]);
            setup.players[0].folder = dr_bf;
            setup.players[1].folder = cn_bf;
            let set0 = Set::new(content.clone(), setup.clone(), [dr_sf.clone(), cn_sf.clone()]);
            let set1 = Set::new(content.clone(), setup, [dr_sf, cn_sf]);

            let q01 = Rc::new(RefCell::new(VecDeque::new()));
            let q10 = Rc::new(RefCell::new(VecDeque::new()));
            let ch0 = MemChannel { tx: q01.clone(), rx: q10.clone(), buf: Vec::new() };
            let ch1 = MemChannel { tx: q10, rx: q01, buf: Vec::new() };
            let opts = NetOptions { input_delay: delay, ..NetOptions::default() };

            let mut p0 = Player::with(dummy_renderer(), None, None, Box::new(NetPlayer::new(ch0, 0, set0, opts)));
            let mut p1 = Player::with(dummy_renderer(), None, None, Box::new(NetPlayer::new(ch1, 1, set1, opts)));
            p0.set_modern_preset(Some(exe3_modern));
            p1.set_modern_preset(None);

            // Both peers navigate custom screen (P0 picks slot 0 = DeltaRay + Ok; P1 presses Ok).
            let mut p0_stage = 0u8;
            let mut p1_ok = false;
            for _ in 0..800 {
                if is_choosing(p0.battle(), 0) {
                    if p0_stage == 0 {
                        p0.choose(ScreenChoice::Pick(0));
                        p0_stage = 1;
                    } else if p0_stage == 1 {
                        p0.choose(ScreenChoice::Ok);
                        p0_stage = 2;
                    }
                }
                if !p1_ok && is_choosing(p1.battle(), 1) {
                    p1.choose(ScreenChoice::Ok);
                    p1_ok = true;
                }
                assert!(p0.tick(0));
                assert!(p1.tick(0));
                if p0.battle().player_in_fight_mode()
                    && !p0.battle().is_dimmed()
                    && p0.battle().player_can_use_chip(0)
                    && p1.battle().player_in_fight_mode()
                {
                    break;
                }
            }
            assert_eq!(p0.battle().player_next_chip_key(0), Some("deltaray"));

            let hp_before = p0.battle().objects.get(p0.battle().player(1).unwrap()).hp;
            let mut launched = false;
            let mut saw_dim = false;
            let mut dim_ticks = 0usize;
            let mut max_slashes = 0u8;
            for _ in 0..600 {
                let b0 = p0.battle();
                if let Some(dr) = b0.exe3_deltaray_state(0) {
                    max_slashes = max_slashes.max(dr.slashes);
                }
                let btn0 = if !launched {
                    launched = true;
                    keys::A
                } else if b0.is_dimmed() {
                    saw_dim = true;
                    dim_ticks += 1;
                    if dim_ticks % 2 == 0 { keys::A } else { 0 }
                } else if saw_dim {
                    break;
                } else {
                    0
                };
                assert!(p0.tick(btn0));
                assert!(p1.tick(0));
            }
            assert!(saw_dim, "NetPlayer(delay={delay}) DeltaRay must enter dimming");
            // Let a few frames settle so P1 sees the post-dimming HP too.
            for _ in 0..(delay as usize + 8) {
                assert!(p0.tick(0));
                assert!(p1.tick(0));
            }
            let hp_after_p0 = p0.battle().objects.get(p0.battle().player(1).unwrap()).hp;
            let hp_after_p1 = p1.battle().objects.get(p1.battle().player(1).unwrap()).hp;
            assert_eq!(
                (hp_before - hp_after_p0, hp_before - hp_after_p1, max_slashes),
                (660, 660, 3),
                "NetPlayer(input_delay={delay}) EXE3 Modern DeltaRay mash-A must land all 3 slashes in sync"
            );
        }

        // 11) Review regressions:
        //  a) START+A during early pre-window must still mask early A (no disqualification).
        {
            let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, Some(exe3_modern));
            enter_fight(&mut p, &[0]);
            let (dmg, slashes) = fire_deltaray_and_measure(&mut p, 0, |t, _| {
                if t % 2 == 0 { keys::A | keys::START } else { 0 }
            });
            assert_eq!((dmg, slashes), (660, 3), "START+A during DeltaRay pre-window must not bypass early-A masking");
        }
        //  b) Switching EXE3 Modern preset at start of slash 2 must still recognize slash 2 from controller state.
        {
            let mut p = build_exe3_deltaray_player(&content, 0, &["deltaray"], 0, Some(exe3_modern));
            enter_fight(&mut p, &[0]);
            let mut switched = false;
            let other = 1u8;
            let hp_before = p.battle().objects.get(p.battle().player(other).unwrap()).hp;
            assert!(p.tick(keys::A));
            let mut saw_dim = false;
            let mut dim_tick = 0usize;
            let mut max_slashes = 0u8;
            for _ in 0..450 {
                let b = p.battle();
                if let Some(dr) = b.exe3_deltaray_state(0) {
                    max_slashes = max_slashes.max(dr.slashes);
                    if !switched && dr.slashes == 1 && dr.stage == 1 {
                        switched = true;
                        p.set_modern_preset(Some(exe3_gut));
                    }
                }
                if p.battle().is_dimmed() {
                    saw_dim = true;
                    let btn = if dim_tick % 2 == 0 { keys::A } else { 0 };
                    dim_tick += 1;
                    assert!(p.tick(btn));
                } else if saw_dim {
                    break;
                } else {
                    assert!(p.tick(0));
                }
            }
            assert!(switched);
            let hp_after = p.battle().objects.get(p.battle().player(other).unwrap()).hp;
            assert_eq!((hp_before - hp_after, max_slashes), (660, 3), "switching EXE3 Modern preset at slash 2 must still land 3 slashes");
        }
        //  c) Live NetPlayer input_delay bump (4 -> 5) mid-slash 1 must use actual `local_frontier - shown_tick`.
        {
            let mut m = saito_match::pick::live(&content, "exe3", 1, None).expect("live exe3 match");
            m.rounds.truncate(1);
            m.seed = Some(1);
            let mut setup = m.round(&content, 1);
            setup.settings.background = BackgroundId(0);
            for stats in &mut setup.navi_stats {
                stats.hp = 2000;
                stats.max_hp = 2000;
            }
            let (dr_bf, dr_sf) = fill_folder(&content, &["deltaray"]);
            let (cn_bf, cn_sf) = fill_folder(&content, &["cannon"]);
            setup.players[0].folder = dr_bf;
            setup.players[1].folder = cn_bf;
            let set0 = Set::new(content.clone(), setup.clone(), [dr_sf.clone(), cn_sf.clone()]);
            let set1 = Set::new(content.clone(), setup, [dr_sf, cn_sf]);
            let q01 = Rc::new(RefCell::new(VecDeque::new()));
            let q10 = Rc::new(RefCell::new(VecDeque::new()));
            let ch0 = MemChannel { tx: q01.clone(), rx: q10.clone(), buf: Vec::new() };
            let ch1 = MemChannel { tx: q10, rx: q01, buf: Vec::new() };
            let opts = NetOptions { input_delay: 4, ..NetOptions::default() };
            let mut p0 = Player::with(dummy_renderer(), None, None, Box::new(NetPlayer::new(ch0, 0, set0, opts)));
            let mut p1 = Player::with(dummy_renderer(), None, None, Box::new(NetPlayer::new(ch1, 1, set1, opts)));
            p0.set_modern_preset(Some(exe3_modern));
            p1.set_modern_preset(None);

            let mut p0_stage = 0u8;
            let mut p1_ok = false;
            for _ in 0..800 {
                if is_choosing(p0.battle(), 0) {
                    if p0_stage == 0 {
                        p0.choose(ScreenChoice::Pick(0));
                        p0_stage = 1;
                    } else if p0_stage == 1 {
                        p0.choose(ScreenChoice::Ok);
                        p0_stage = 2;
                    }
                }
                if !p1_ok && is_choosing(p1.battle(), 1) {
                    p1.choose(ScreenChoice::Ok);
                    p1_ok = true;
                }
                assert!(p0.tick(0));
                assert!(p1.tick(0));
                if p0.battle().player_in_fight_mode()
                    && !p0.battle().is_dimmed()
                    && p0.battle().player_can_use_chip(0)
                    && p1.battle().player_in_fight_mode()
                {
                    break;
                }
            }
            let hp_before = p0.battle().objects.get(p0.battle().player(1).unwrap()).hp;
            let mut launched = false;
            let mut saw_dim = false;
            let mut dim_ticks = 0usize;
            let mut bumped = false;
            let mut max_slashes = 0u8;
            for _ in 0..600 {
                if let Some(dr) = p0.battle().exe3_deltaray_state(0) {
                    max_slashes = max_slashes.max(dr.slashes);
                    if !bumped && dr.slashes == 0 && dr.stage == 3 && dr.sub_tick == 5 {
                        bumped = true;
                        assert!(p0.set_input_delay(5));
                    }
                }
                let btn0 = if !launched {
                    launched = true;
                    keys::A
                } else if p0.battle().is_dimmed() {
                    saw_dim = true;
                    dim_ticks += 1;
                    if dim_ticks % 2 == 0 { keys::A } else { 0 }
                } else if saw_dim {
                    break;
                } else {
                    0
                };
                assert!(p0.tick(btn0));
                assert!(p1.tick(0));
            }
            assert!(bumped);
            for _ in 0..16 {
                assert!(p0.tick(0));
                assert!(p1.tick(0));
            }
            let hp_after_p0 = p0.battle().objects.get(p0.battle().player(1).unwrap()).hp;
            let hp_after_p1 = p1.battle().objects.get(p1.battle().player(1).unwrap()).hp;
            assert_eq!(
                (hp_before - hp_after_p0, hp_before - hp_after_p1, max_slashes),
                (660, 660, 3),
                "mid-slash NetPlayer delay bump (4 -> 5) must still land all 3 slashes in sync"
            );
        }
    }
}
