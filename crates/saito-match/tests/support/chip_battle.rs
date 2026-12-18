use saito_battle::battle::{Battle, TickEvents};
use saito_battle::content::{ChipCode, ChipUsage, Content, Place};
use saito_battle::custom::FolderChip;
use saito_battle::hand::{ChipHand, chip_damage};
use saito_battle::input::{PlayerTick, ScreenChoice};
use saito_content_api::{ChipHandle, FormHandle, StageHandle};
use saito_match::build::Builds;
use saito_match::{Match, ids};
use std::path::Path;
use std::sync::Arc;

pub const CONTENT_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content");

pub fn load_content(game: &str) -> Arc<Content> {
    let dir = Path::new(CONTENT_DIR);
    let mut report = saito_content::report::Report::default();
    let read = saito_content::index::read(dir, &[game.to_string()], &mut report)
        .unwrap_or_else(|| panic!("content/{game}: {report}"));
    let mut c = Content::default();
    c.scripts = read.scripts();
    c.presentation = saito_content::presentation::read(&read.dir.join(game), game)
        .unwrap_or_else(|e| panic!("presentation/{game}: {e}"));
    c.strings = read.strings;
    c.background_pool = saito_content::locale::background_pool(&read.dir);
    c.define()
        .unwrap_or_else(|e| panic!("define/{game}: {}", e.message));
    Arc::new(c)
}

fn pick_flat_stage(content: &Content, game: &str) -> StageHandle {
    let normal = content.rules().panels.roles.normal;
    let mut fallback = None;
    for (i, stage) in content.defs.stages.iter().enumerate() {
        if !ids::in_game(content, game, &stage.key) {
            continue;
        }
        let handle = StageHandle(i as u16);
        let all_normal = stage
            .record
            .layout
            .rows
            .iter()
            .all(|row| row.iter().all(|&p| p == normal));
        // `0x38` (`0b0011_1000`): standard 3x3 split (columns 1..=3 side 0, 4..=6 side 1).
        if stage.record.panel_pattern == 0x38 && all_normal {
            // A pure netbattle stage places at most the two player navis (no blocking stage obstacles).
            if stage.record.actors.len() <= 2 {
                return handle;
            }
            if fallback.is_none() {
                fallback = Some(handle);
            }
        }
    }
    fallback.unwrap_or_else(|| panic!("{game}: no flat 6x3 normal stage found"))
}

/// Keep the fixed range used by chip tests even when *every* retail arena
/// has obstacles. Leave the actual stage pool intact for match tests.
pub fn shooting_range(content: &Arc<Content>, stage: StageHandle) -> Arc<Content> {
    let mut out = content.clone();
    if content.stage(stage).actors.iter().any(|a| a.place != Place::Navi) {
        let actors = &mut Arc::make_mut(&mut out).defs.stages[stage.0 as usize].record.actors;
        actors.retain(|a| a.place == Place::Navi);
        for actor in actors {
            actor.x = 2 + 3 * actor.side;
            actor.y = 2;
        }
    }
    out
}

pub fn ready_battle(content: &Arc<Content>, game: &str) -> Battle {
    ready_battle_for_group(content, game, None)
}

pub fn ready_battle_for_group(content: &Arc<Content>, game: &str, group: Option<&str>) -> Battle {
    ready_battle_at(content, game, group, None)
}

pub fn ready_battle_at(
    content: &Arc<Content>,
    game: &str,
    group: Option<&str>,
    starts: Option<[(u8, u8); 2]>,
) -> Battle {
    let builds = Builds::of(content, game).unwrap_or_else(|e| panic!("Builds::of({game}): {e}"));
    let group = group
        .or_else(|| builds.groups.first().map(|g| g.id.as_str()))
        .unwrap_or("");
    let side = builds
        .new_build(content, group)
        .unwrap_or_else(|e| panic!("new_build({game}, {group:?}): {e}"));
    let m = Match {
        sides: [side.clone(), side],
        ..Match::empty(content, game).unwrap()
    };
    ready_match(content, m, starts)
}

pub fn ready_match(content: &Arc<Content>, mut m: Match, starts: Option<[(u8, u8); 2]>) -> Battle {
    let game = &m.game;
    let stage = pick_flat_stage(content, game);
    m.rounds[0].stage = Some(stage);
    let mut arena = shooting_range(content, stage);
    if let Some(starts) = starts {
        for actor in &mut Arc::make_mut(&mut arena).defs.stages[stage.0 as usize].record.actors {
            (actor.x, actor.y) = starts[actor.side as usize];
        }
    }
    // Capture a scripted starting formation before autonomous movement changes it.
    let warmup = if starts.is_some() { 0 } else { 15 };
    let mut b = Battle::new(m.round(&arena, 1), arena);
    let ok = PlayerTick {
        choice: Some(ScreenChoice::Ok),
        ..Default::default()
    };
    let idle = PlayerTick::default();
    for _ in 0..500 {
        if b.tactics.is_some() {
            let inputs = [0, 1].map(|side| PlayerTick::buttons(b.tactics_auto_dismiss_keys(side).unwrap_or(0)));
            b.tick(&inputs, TickEvents::default());
            continue;
        }
        let t0 = if b.custom.sides[0]
            .screen
            .as_ref()
            .is_some_and(|s| s.phase.chooses())
        {
            ok.clone()
        } else {
            idle.clone()
        };
        let t1 = if b.custom.sides[1]
            .screen
            .as_ref()
            .is_some_and(|s| s.phase.chooses())
        {
            ok.clone()
        } else {
            idle.clone()
        };
        b.tick(&[t0, t1], TickEvents::default());
        if !b.paused && b.round.battle_time > warmup {
            b.tick(&[idle.clone(), idle.clone()], TickEvents::default());
            break;
        }
    }
    assert!(
        !b.paused && b.round.battle_time > warmup,
        "{game}: failed to reach fight state"
    );
    assert!(
        !b.is_stopped(),
        "{game}: battle stopped before fight: {:?}",
        b.round_end()
    );
    for side_idx in 0..2 {
        let p = b
            .player(side_idx)
            .unwrap_or_else(|| panic!("{game}: missing player {side_idx}"));
        let o = b.objects.get_mut(p);
        o.hp = 2000;
        o.max_hp = 2000;
    }
    b
}

pub fn inject_chip(b: &mut Battle, content: &Content, shooter: usize, handle: ChipHandle) {
    let dmg = chip_damage(b, Some(handle), shooter as u8);
    let code = content
        .defs
        .chip(handle)
        .record
        .codes
        .first()
        .copied()
        .unwrap_or(ChipCode::ASTERISK);
    let mut hand = ChipHand::empty(content);
    hand.ids[0] = Some(handle);
    hand.damage[0] = dmg;
    hand.selection[0] = Some(FolderChip::new(handle, code));
    b.hands[shooter] = hand;
    b.turn_transforms[shooter].form = None;
    if let ChipUsage::Action(action) = content.defs.chip(handle).usage
        && let Some((fi, _)) = content
            .defs
            .forms
            .iter()
            .enumerate()
            .find(|(_, f)| !f.record.base && f.record.change == Some(action))
    {
        b.turn_transforms[shooter].form = Some(FormHandle(fi as u16));
    }
    if let Some(r) = b.player(shooter as u8) {
        let o = b.objects.get_mut(r);
        o.chips_held = 1;
        o.chip = Some(handle);
    }
}
