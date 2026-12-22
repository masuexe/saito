//! Project a bounded program phase into display frames. Playback and seeking
//! only select a frame, so they cannot consume RNG or advance the draft.
use super::{
    Editor, Fighter, PreviewData, PreviewFrame, PreviewOp, Session,
    inspector::{load_opponent, slot_row, trial::STAGES},
};
use saito_gp_battle::{Battle, Deck, Error, Impact, PredictionError, ProgramEvent, Side, Stop};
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
        Stop::NaviActions if empty => "选中路径没有可行动的芯片，可换选槽值或试用毒地示例".into(),
        Stop::NaviActions => "三组芯片已结算，预览停在领航员行动前".into(),
        Stop::Unverified { action, reason } => {
            let why = match reason {
                PredictionError::LethalHit(_) => "致死判定待验证",
                PredictionError::NoLivingTarget(_) => "无存活目标时的效果待验证",
                PredictionError::Battle(Error::UnsupportedChip(_)) => "芯片效果待验证",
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

fn frame(s: &Session, battle: &Battle, history: &[ProgramEvent]) -> PreviewFrame {
    let state = battle.state();
    let last = history.last();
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
            let acted = |e: &ProgramEvent| e.action.side == side && e.action.slot == slot;
            row.current = last.is_some_and(acted);
            row.recent = history.iter().any(acted);
            row.selected =
                last.is_some_and(|e| e.before.health.programs[i][j] > state.health.programs[i][j]);
            row
        });
        let hp = i32::from(state.health.navis[i]);
        Fighter {
            name: navi.name.clone(),
            art: navi.art.clone(),
            hp,
            maximum: navi.hp,
            delta: last.map_or(0, |e| hp - i32::from(e.before.health.navis[i])),
            acting: last.is_some_and(|e| e.action.side == side),
            slots: ModelRc::new(VecModel::from(rows.to_vec())),
        }
    };
    let mut view = PreviewFrame {
        left: fighter(Side::Left),
        right: fighter(Side::Right),
        field: STAGES[state.stage as usize].into(),
        word: format!("{:04X}", state.word.unwrap()).into(),
        ..Default::default()
    };
    if let Some(e) = last {
        let card = &s.cards[&e.action.chip];
        view.art = card.art.clone();
        view.title = card.name.clone();
        view.actor = format!("{}  /  {:02}", team(e.action.side), e.action.slot).into();
        view.detail = match e.impact {
            Impact::Field(dest) => format!("场地切换为{}", STAGES[dest as usize]),
            Impact::Blocked => "空洞阻挡了攻击".into(),
            Impact::Miss => "攻击未命中".into(),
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
    view
}

impl Setup {
    fn view(&self, s: &Session) -> Result<PreviewData, String> {
        let (decks, name, seed, stage) = if self.demo {
            let decks = [
                include_str!("../../saito-gp-battle/examples/r12/left.toml"),
                include_str!("../../saito-gp-battle/examples/r12/right.toml"),
            ]
            .map(|text| toml::from_str(text).expect("valid R12 deck"));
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
        let mut events = Vec::new();
        let mut frames = vec![frame(s, &battle, &events)];
        let stop = loop {
            match battle.step() {
                Ok(e) => {
                    events.push(e);
                    frames.push(frame(s, &battle, &events));
                }
                Err(reason) => break reason,
            }
        };
        Ok(PreviewData {
            frames: ModelRc::new(VecModel::from(frames)),
            seed: format!("{seed:04X}").into(),
            field: STAGES[stage as usize].into(),
            opponent: name.into(),
            mirror: self.rival.is_none(),
            demo: self.demo,
            stop: stop_label(s, stop, events.is_empty()).into(),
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
        session.place(52);
        let draft = session.deck;
        let undo = session.history.past.clone();
        let custom = setup.configure(&session, PreviewOp::Open, "").unwrap();
        assert_eq!(custom.frames.row_count(), 1);
        assert!(custom.stop.contains("待验证"));
        let sample = setup.configure(&session, PreviewOp::Demo, "").unwrap();
        assert_eq!(sample.frames.row_count(), 6);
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
        assert!(sample.stop.contains("领航员行动前"));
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
