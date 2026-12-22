//! Project a bounded battle into display frames. Playback and seeking
//! only select a frame, so they cannot consume RNG or advance the draft.
use super::{
    Editor, Fighter, PreviewData, PreviewFrame, PreviewOp, Session,
    inspector::{load_opponent, slot_row, trial::STAGES},
};
use saito_gp_battle::{
    Action, Battle, Deck, Error, Event, Impact, PredictionError, Side, Stop, poison_decks,
};
use slint::{ComponentHandle, Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::{cell::RefCell, rc::Rc};

fn grid(bytes: Vec<u8>) -> Option<Image> {
    let bg = saito_extract::extra_bg::gp_battle_grid(bytes)?;
    let colors = bg.palette?.map(|c| {
        let [r, g, b] = saito_assets::rgb(c);
        Rgb8Pixel::new(r, g, b)
    });
    let cols = usize::from(bg.map_width);
    let width = cols * 8;
    let mut image = SharedPixelBuffer::<Rgb8Pixel>::new(width as u32, u32::from(bg.map_height) * 8);
    let pixels = image.make_mut_slice();
    for (i, entry) in bg.map.iter().enumerate() {
        let tile = bg
            .tiles
            .get(usize::from(entry.tile.checked_sub(bg.first_tile)?))?;
        let origin = i / cols * 8 * width + i % cols * 8;
        for y in 0..8 {
            for x in 0..8 {
                let u = if entry.hflip { 7 - x } else { x };
                let v = if entry.vflip { 7 - y } else { y };
                pixels[origin + y * width + x] = colors[usize::from(tile[v * 8 + u])];
            }
        }
    }
    Some(Image::from_rgb8(image))
}

#[derive(Clone)]
struct Setup {
    demo: bool,
    rival: Option<(Deck, String)>,
    seed: u16,
    stage: u8,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            demo: false,
            rival: None,
            seed: 0xe2ea,
            stage: 0,
        }
    }
}

fn team(side: Side) -> &'static str {
    if side == Side::Left {
        "我方"
    } else {
        "对手"
    }
}

fn stop_label(s: &Session, stop: Stop, empty: bool) -> String {
    match stop {
        Stop::SelectionLimit => "已完成选槽，后续行动待验证".into(),
        Stop::Transition(_) => "回合衔接条件不符，预览已暂停".into(),
        Stop::NaviActions if empty => "选中路径没有可行动的芯片，可换选槽值或试用毒地示例".into(),
        Stop::NaviActions => "三组芯片已结算，预览停在领航员行动前".into(),
        Stop::Unverified { action, reason } => {
            let why = match reason {
                PredictionError::LethalHit(_) => "致死判定待验证",
                PredictionError::Battle(Error::UnsupportedChip(_)) => {
                    "芯片效果待验证，无法自动推进"
                }
                _ => "行动规则待验证",
            };
            format!(
                "停在{} {:02}  {}  ·  {why}",
                team(action.side),
                action.slot,
                s.cards[&action.chip].name
            )
        }
        Stop::MissingWord { .. } => "缺少行动前随机状态".into(),
        Stop::FieldSettled => "场地结算完成".into(),
        Stop::KnockedOut(_) => "领航员 HP 已归零".into(),
    }
}

fn frame(s: &Session, battle: &Battle, last: Option<Event>) -> PreviewFrame {
    let state = battle.state();
    let action = last.map(|e| e.action);
    let actor = match action {
        Some(Action::Program(a, _)) => Some(a.side),
        Some(Action::Navi { side, .. }) => Some(side),
        _ => None,
    };
    // Fall back as a pair so the two sides always use the same visual scale.
    let idle = match battle.decks().map(|deck| s.idle.get(&deck.slots()[0])) {
        [Some(left), Some(right)] => [&left[0], &right[1]].map(Some),
        _ => [None; 2],
    };
    let fighter = |side| {
        let i = side as usize;
        let ids = battle.decks()[i].slots();
        let navi = &s.cards[&ids[0]];
        let path = battle.paths()[i];
        let rows = std::array::from_fn::<_, 3, _>(|j| {
            let slot = path[j];
            let mut row = slot_row(s, ids[slot], format!("{slot:02}"));
            row.hp = state.health.programs[i][j].into();
            row.destroyed = ids[slot] != 0 && row.hp == 0;
            row.current =
                matches!(action, Some(Action::Program(a, _)) if a.side == side && a.slot == slot);
            row.recent = state.spent[i][slot];
            if let Some(e) = last.filter(|e| e.before.turn == state.turn) {
                row.loss = i32::from(e.before.health.programs[i][j]) - row.hp;
                row.selected = row.loss > 0;
            }
            row
        });
        let hp = i32::from(state.health.navis[i]);
        Fighter {
            name: navi.name.clone(),
            art: navi.art.clone(),
            idle: idle[i].cloned().unwrap_or_default(),
            hp,
            maximum: navi.hp,
            delta: last.map_or(0, |e| hp - i32::from(e.before.health.navis[i])),
            acting: actor == Some(side),
            barrier: state.barriers[i],
            slots: ModelRc::new(VecModel::from(rows.to_vec())),
        }
    };
    let mut view = PreviewFrame {
        turn: state.turn as i32,
        left: fighter(Side::Left),
        right: fighter(Side::Right),
        field: STAGES[state.stage as usize].into(),
        word: format!("{:04X}", state.word.unwrap()).into(),
        ..Default::default()
    };
    match action {
        Some(Action::Program(a, impact)) => {
            let card = &s.cards[&a.chip];
            view.art = card.art.clone();
            view.title = card.name.clone();
            view.actor = format!("{}  /  {:02}", team(a.side), a.slot).into();
            view.detail = match impact {
                Impact::Field(dest) => format!("场地切换为{}", STAGES[dest as usize]),
                Impact::Blocked => "空洞阻挡了攻击".into(),
                Impact::Barrier => "展开防护罩".into(),
                Impact::Absorbed => "防护罩挡下了攻击".into(),
                Impact::Multi(hits) => format!(
                    "{hits} 连击  ·  HP −{}",
                    -(view.left.delta + view.right.delta)
                ),
                Impact::Miss => "攻击未命中".into(),
                Impact::NaviOnly => format!(
                    "命中领航员  ·  HP −{}",
                    -(view.left.delta + view.right.delta)
                ),
                Impact::All { affected: 0, .. } => "命中领航员  ·  无存活芯片".into(),
                Impact::All {
                    affected,
                    destroyed,
                } => format!("波及 {affected} 枚芯片  ·  击破 {destroyed} 枚"),
                Impact::Recover => format!("回复 {} HP", view.left.delta + view.right.delta),
                Impact::Hit {
                    slot, before: 0, ..
                } => format!("命中  ·  {slot:02} 槽无有效目标"),
                Impact::Hit { slot, after: 0, .. } => format!("击破对方 {slot:02} 槽芯片"),
                Impact::Hit {
                    slot,
                    before,
                    after,
                } => format!("对方 {slot:02} 槽  HP −{}", before - after),
            }
            .into();
        }
        Some(Action::Navi { side, hit }) => {
            let card = &s.cards[&battle.decks()[side as usize].slots()[0]];
            view.actor = format!("{}  /  {}", team(side), card.name).into();
            view.title = if side == Side::Left {
                "蓄力射击"
            } else {
                "普通攻击"
            }
            .into();
            view.art = card.art.clone();
            view.detail = if !hit {
                "攻击未命中".into()
            } else {
                format!(
                    "命中  ·  对方 HP −{}",
                    -(view.left.delta + view.right.delta)
                )
                .into()
            };
        }
        Some(Action::Field) => {
            view.actor = "回合结束".into();
            view.title = format!("{}结算", view.field).into();
            view.detail = format!("双方 HP −{}", -view.left.delta).into();
        }
        Some(Action::Restore) => {
            view.actor = "回合结束".into();
            view.title = "恢复 SP".into();
            view.detail = "保留芯片剩余 HP".into();
        }
        Some(Action::Selection) => {
            view.actor = "回合开始".into();
            view.title = "选槽完成".into();
            view.detail = "双方已选定新路径".into();
        }
        None => {}
    }
    view
}

impl Setup {
    fn view(&self, s: &Session) -> Result<PreviewData, String> {
        let (decks, name, seed, stage) = if self.demo {
            let decks = poison_decks(&s.catalog).map_err(super::reason)?;
            (decks, "毒地示例", 0xe2ea, 0)
        } else {
            let (other, name) = self
                .rival
                .as_ref()
                .map_or((s.deck, "镜像构筑"), |(d, n)| (*d, n.as_str()));
            ([s.deck, other], name, self.seed, self.stage)
        };
        let mut battle = Battle::new(&s.catalog, decks, seed, stage)
            .map_err(|e| format!("构筑无法预览  {e:?}"))?;
        let mut frames = vec![frame(s, &battle, None)];
        let stop = loop {
            match battle.advance() {
                Ok(e) => frames.push(frame(s, &battle, Some(e))),
                Err(reason) => break reason,
            }
        };
        let empty = frames.len() == 1;
        Ok(PreviewData {
            frames: ModelRc::new(VecModel::from(frames)),
            seed: format!("{seed:04X}").into(),
            field: STAGES[stage as usize].into(),
            opponent: name.into(),
            mirror: self.rival.is_none(),
            demo: self.demo,
            stop: stop_label(s, stop, empty).into(),
        })
    }

    fn configure(&mut self, s: &Session, op: PreviewOp, text: &str) -> Result<PreviewData, String> {
        let mut next = self.clone();
        match op {
            PreviewOp::Open => next = Self::default(),
            PreviewOp::Demo => next.demo = true,
            PreviewOp::Custom => next.demo = false,
            PreviewOp::Mirror => next.rival = None,
            PreviewOp::Opponent => next.rival = Some(load_opponent(&s.catalog, text.into())?),
            PreviewOp::Stage => next.stage = (self.stage + 1) % STAGES.len() as u8,
            PreviewOp::Seed => next.seed = super::inspector::parse_seed(text)?,
        }
        let data = next.view(s)?;
        *self = next;
        Ok(data)
    }
}

pub(super) fn bind(ui: &Editor, session: Rc<RefCell<Session>>, rom: Vec<u8>) {
    ui.set_battle_grid(grid(rom).unwrap_or_default());
    let weak = ui.as_weak();
    let setup = RefCell::new(Setup::default());
    ui.on_configure_preview(move |op, text| {
        let ui = weak.unwrap();
        match setup.borrow_mut().configure(&session.borrow(), op, &text) {
            Ok(data) => {
                ui.set_battle_preview(data);
                ui.set_previewing(true);
                "".into()
            }
            Err(err) => {
                if op == PreviewOp::Open {
                    ui.set_status(err.clone().into());
                }
                err.into()
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalog, Draft};
    use slint::Model;
    use std::{env, fs};

    #[test]
    fn missing_grid_is_optional() {
        assert!(grid(Vec::new()).is_none());
        assert!(grid(vec![0; 0x800000]).is_none());
    }

    #[test]
    #[ignore = "local A89J"]
    fn preview_uses_real_decks_and_keeps_the_draft_separate() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut session = Session::new(catalog, Draft::untitled(), Deck::default(), &rom);
        let grid = grid(rom).unwrap();
        assert_eq!((grid.size().width, grid.size().height), (256, 128));
        let mut setup = Setup::default();
        let empty = setup.view(&session).unwrap();
        assert_eq!(empty.frames.row_count(), 1);
        assert!(empty.stop.contains("没有可行动"));
        let mirror = empty.frames.row_data(0).unwrap();
        assert_eq!(mirror.left.idle.size().width, 40);
        assert_eq!(mirror.right.idle.size().width, 40);
        session.place(33);
        let draft = session.deck;
        let undo = session.history.past.clone();
        let custom = setup.configure(&session, PreviewOp::Open, "").unwrap();
        assert_eq!(custom.frames.row_count(), 1);
        assert!(custom.stop.contains("待验证"));
        let sample = setup.configure(&session, PreviewOp::Demo, "").unwrap();
        assert_eq!(sample.frames.row_count(), 18);
        let frame = |i| sample.frames.row_data(i).unwrap();
        assert_eq!(frame(0).left.hp, 500);
        assert_eq!(frame(1).left.delta, -30);
        assert!(frame(1).right.acting);
        assert!(frame(1).left.slots.row_data(2).unwrap().selected);
        assert_eq!(frame(2).field, "毒地");
        assert!(frame(3).right.slots.row_data(0).unwrap().destroyed);
        assert_eq!(frame(4).right.delta, 50);
        assert_eq!((frame(5).left.hp, frame(5).right.hp), (470, 400));
        assert_eq!(frame(5).right.slots.row_data(1).unwrap().hp, 20);
        assert_eq!(frame(0).left.idle.size().width, 40);
        assert_eq!(frame(0).right.idle.size().width, 40);
        assert_eq!(frame(6).left.delta, -30);
        assert_eq!(frame(7).title, "蓄力射击");
        assert!(frame(7).right.slots.row_data(1).unwrap().destroyed);
        assert_eq!(frame(8).left.hp, 420);
        assert!(frame(8).left.slots.row_data(1).unwrap().recent);
        assert!(!frame(9).left.slots.row_data(1).unwrap().recent);
        assert_eq!(frame(10).turn, 2);
        assert_eq!(frame(10).left.slots.row_data(2).unwrap().hp, 40);
        assert!(!frame(10).left.slots.row_data(2).unwrap().selected);
        assert_eq!(frame(13).detail, "攻击未命中");
        assert_eq!(
            (frame(17).turn, frame(17).left.hp, frame(17).right.hp),
            (3, 350, 170)
        );
        assert_eq!(frame(17).word, "1DA5");
        assert!(sample.stop.contains("选槽"));
        assert_eq!(session.deck, draft);
        assert_eq!(session.history.past, undo);
        assert!(
            setup
                .configure(&session, PreviewOp::Custom, "")
                .unwrap()
                .stop
                .contains("待验证")
        );
    }

    #[test]
    #[ignore = "local A89J"]
    fn mirror_has_five_actions_and_shows_actual_chip_losses() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = [(1, 1), (3, 7), (6, 19), (7, 23)]
            .into_iter()
            .fold(Deck::default(), |deck, (slot, id)| {
                deck.replacing(&cat, slot, id).unwrap()
            });
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        let data = Setup::default().view(&session).unwrap();
        assert_eq!(data.frames.row_count(), 6);
        let frame = |n| data.frames.row_data(n).unwrap();
        assert_eq!(frame(1).right.delta, -60);
        assert_eq!(frame(1).right.slots.row_data(0).unwrap().loss, 0);
        assert_eq!(frame(4).right.slots.row_data(2).unwrap().loss, 40);
        let end = frame(5);
        assert_eq!(end.word, "FAA6");
        assert_eq!((end.left.hp, end.right.hp), (370, 330));
        assert_eq!(
            end.right.slots.iter().map(|s| s.loss).collect::<Vec<_>>(),
            [40, 40, 0]
        );
        assert!(data.stop.contains("领航员行动前"));
    }

    #[test]
    #[ignore = "local A89J"]
    fn custom_setup_survives_demo_and_failed_load() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let left =
            toml::from_str(include_str!("../../saito-gp-battle/examples/r12/left.toml")).unwrap();
        let session = Session::new(catalog, Draft::untitled(), left, &[]);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("rival.gp.toml");
        let original = include_str!("../../saito-gp-battle/examples/r12/right.toml");
        fs::write(&path, original).unwrap();
        let mut setup = Setup::default();
        let view = setup
            .configure(&session, PreviewOp::Opponent, path.to_str().unwrap())
            .unwrap();
        assert_eq!(view.frames.row_count(), 6);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        setup.configure(&session, PreviewOp::Stage, "").unwrap();
        setup
            .configure(&session, PreviewOp::Seed, "0x42D6")
            .unwrap();
        let sample = setup.configure(&session, PreviewOp::Demo, "").unwrap();
        assert_eq!(sample.seed, "E2EA");
        setup.configure(&session, PreviewOp::Custom, "").unwrap();
        assert!(setup.configure(&session, PreviewOp::Seed, "zz").is_err());
        assert!(
            setup
                .configure(&session, PreviewOp::Opponent, "invalid")
                .is_err()
        );
        let custom = setup.view(&session).unwrap();
        assert_eq!(custom.opponent, "rival.gp.toml");
        assert_eq!(custom.seed, "42D6");
        assert_eq!(custom.field, "岩浆");
        assert!(
            setup
                .configure(&session, PreviewOp::Mirror, "")
                .unwrap()
                .mirror
        );
    }
}
