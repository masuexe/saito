//! In-memory battle inspection. No writes to the draft, its history or SRAM.
mod trial;
use super::{
    Draft, Editor, FileTask, InspectOp, InspectorData, LogRow, PairRow, PanelData, Session,
    SlotRow, TrialData, TrialRow, files,
};
use exegp_compat::{
    Catalog, Deck,
    battle::{
        Battle, Error, Input,
        Side::{self, Left, Right},
        Source, Step,
        initiative::{Order, Reason},
        sample::{self, Variant},
        selection::slot_paths,
        turn::Forecast,
    },
};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};
use trial::Trial;

#[derive(Clone)]
struct Position {
    battle: Battle,
    log: Vec<Step>,
}

struct Run {
    start: Battle,
    pos: Position,
    saved: Option<Position>,
}

impl Run {
    fn new(start: Battle) -> Self {
        Self {
            pos: Position {
                battle: start.clone(),
                log: vec![],
            },
            start,
            saved: None,
        }
    }

    fn reset(&mut self) {
        self.pos.battle = self.start.clone();
        self.pos.log.clear();
    }

    fn back(&mut self) {
        if self.pos.log.pop().is_some() {
            let mut state = self.start.clone();
            for step in &self.pos.log {
                let replayed = state.apply(step.frame, step.input).expect("accepted input");
                debug_assert_eq!(replayed, *step);
            }
            self.pos.battle = state;
        }
    }

    fn manual(&mut self, input: Input) -> Result<(), Error> {
        let frame = self.pos.battle.frame() + 1;
        self.pos.log.push(self.pos.battle.apply(frame, input)?);
        Ok(())
    }

    fn seek(&mut self, variant: Variant, target: usize) -> Result<(), String> {
        if target > sample::STEPS {
            return Err("超出样本范围".into());
        }
        if target < self.pos.log.len() {
            self.reset();
        }
        for _ in self.pos.log.len()..target {
            self.advance(variant)?;
        }
        Ok(())
    }

    fn advance(&mut self, variant: Variant) -> Result<(), String> {
        match variant.advance(&mut self.pos.battle) {
            Ok(Some(step)) => self.pos.log.push(step),
            Ok(None) => (),
            Err(sample::Mismatch::Hp {
                frame,
                expected,
                actual,
            }) => {
                return Err(format!(
                    "第 {frame} 帧出现偏差，实测 {expected:?}，计算 {actual:?}"
                ));
            }
            Err(sample::Mismatch::Invalid(error)) => return Err(problem(error)),
        }
        Ok(())
    }
}

fn problem(error: Error) -> String {
    match error {
        Error::UnsupportedChip(id) | Error::UnverifiedAp { chip_id: id, .. } => {
            format!("芯片 #{id} 的结算规则尚未验证，状态未改变")
        }
        Error::KnockedOut(_) => "一方 HP 已归零，请回退或重置".into(),
        _ => format!("无法执行  {error:?}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Manual,
    Reference,
    Experiment,
}

fn load_opponent(catalog: &Catalog, path: String) -> Result<(Deck, String), String> {
    let draft = Draft::open(path.into(), catalog)?;
    let deck = draft.saved.ok_or("找不到对手构筑")?;
    let name = draft
        .path
        .as_deref()
        .and_then(|p| p.file_name())
        .ok_or("找不到对手构筑文件名")?
        .to_string_lossy()
        .into_owned();
    Ok((deck, name))
}

fn pair_row(
    Forecast {
        order,
        word,
        blocked,
        ..
    }: Forecast,
) -> PairRow {
    let (side, description) = match order {
        Order::Skip => (None, "双方均不可用"),
        Order::NeedsState if blocked => (None, "前序行动待确认"),
        Order::NeedsState => (None, "同速，需行动前状态"),
        Order::Only(side) => (Some(side), "仅一方可用"),
        Order::First(side, Reason::Element) => (Some(side), "属性优先"),
        Order::First(side, Reason::Speed) => (Some(side), "SP 较高"),
        Order::First(side, Reason::Tie) => (Some(side), "同速"),
    };
    PairRow {
        left_first: side == Some(Left),
        right_first: side == Some(Right),
        skip: order == Order::Skip,
        reason: match (order, word) {
            (Order::First(_, Reason::Tie), Some(value)) => {
                format!("同速 · 预计 0x{value:04X}").into()
            }
            _ => description.into(),
        },
    }
}

struct SelectionExperiment {
    word: u16,
    rival: Option<(Deck, String)>,
    trial: Trial,
    page: i32,
}

impl SelectionExperiment {
    fn parse(text: &str) -> Result<u16, String> {
        let text = text.trim();
        let digits = text
            .strip_prefix("0x")
            .or_else(|| text.strip_prefix("0X"))
            .unwrap_or(text);
        if !(1..=4).contains(&digits.len()) || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("请输入 1 至 4 位十六进制数，例如 0xE2EA。当前路径保持不变。".into());
        }
        u16::from_str_radix(digits, 16).map_err(|_| "无效的选槽状态".into())
    }

    fn command(
        &mut self,
        catalog: &Catalog,
        deck: Deck,
        op: InspectOp,
        index: i32,
        text: String,
    ) -> Result<(), String> {
        let mut word = self.word;
        let mut stage = self.trial.initial().stage();
        let mut rival = self.rival.clone();
        match op {
            InspectOp::Stage => {
                stage = match index {
                    -1 => None,
                    0..=6 => Some(index as u8),
                    _ => return Err("未知场地".into()),
                };
            }
            InspectOp::ExperimentPage if (0..=2).contains(&index) => self.page = index,
            InspectOp::ApplyState => {
                let value = Self::parse(&text)?;
                word = match index {
                    -1 => value.wrapping_sub(1),
                    0 => value,
                    1 => value.wrapping_add(1),
                    _ => return Err("无效的状态步长".into()),
                };
            }
            InspectOp::Preset => {
                word = *sample::SELECTION_STATES
                    .get(index as usize)
                    .ok_or("无效的样本编号")?;
            }
            InspectOp::Opponent if !text.is_empty() => rival = Some(load_opponent(catalog, text)?),
            InspectOp::Mirror => rival = None,
            _ => return self.trial.command(op, &text),
        }
        if word != self.word || rival != self.rival || stage != self.trial.initial().stage() {
            let other = rival.as_ref().map_or(deck, |(other, _)| *other);
            self.trial = Trial::new(catalog, [deck, other], word, stage).map_err(problem)?;
            self.word = word;
            self.rival = rival;
        }
        Ok(())
    }

    fn view(&self, s: &Session) -> InspectorData {
        let [left, right] = slot_paths(self.word);
        let trial = self.trial.view(s);
        let forecast = self.trial.initial().forecast();
        let panel = |side, deck: Deck, caption: &str, path: [usize; 3]| {
            let rows: Vec<_> = deck
                .slots()
                .iter()
                .enumerate()
                .map(|(i, &id)| {
                    let mut row = slot_row(s, id, slot_label(i));
                    row.selected = path.contains(&i);
                    if self.page == 2 && i == 0 {
                        row.hp = if side == Left {
                            trial.left_hp
                        } else {
                            trial.right_hp
                        };
                    }
                    if self.page == 2 && row.selected {
                        let hp = self.trial.chip_hp(side, i);
                        row.destroyed = hp == 0 && row.hp > 0;
                        row.hp = hp.into();
                        row.current = self.trial.pending(side, i);
                        row.recent = self.trial.acted(side, i);
                    }
                    row
                })
                .collect();
            let selected = std::array::from_fn::<_, 3, _>(|i| {
                let mut row = rows[path[i]].clone();
                if self.page == 0 {
                    row.destroyed = row.hp > 0 && forecast[i].chip_hp[side as usize] == 0;
                }
                row
            });
            PanelData {
                caption: caption.into(),
                path: ModelRc::new(VecModel::from(Vec::from(selected))),
                rows: ModelRc::new(VecModel::from(rows)),
                ..Default::default()
            }
        };
        let (other, name) = self
            .rival
            .as_ref()
            .map_or((s.deck, "镜像构筑"), |(deck, name)| {
                (*deck, name.as_str())
            });
        let pairs = forecast.map(pair_row);
        InspectorData {
            stages: ModelRc::new(VecModel::from(trial::STAGES.map(Into::into).to_vec())),
            opening_stage: self.trial.initial().stage().map_or(-1, i32::from),
            experiment_page: self.page,
            pairs: ModelRc::new(VecModel::from(pairs.to_vec())),
            experiment: true,
            state_word: format!("0x{:04X}", self.word).into(),
            presets: ModelRc::new(VecModel::from(
                sample::SELECTION_STATES
                    .iter()
                    .map(|word| format!("0x{word:04X}").into())
                    .collect::<Vec<_>>(),
            )),
            left: panel(Left, s.deck, "当前构筑", left),
            right: panel(Right, other, name, right),
            trial,
            mirroring: self.rival.is_none(),
            ..Default::default()
        }
    }
}

struct Inspector {
    deck: Deck,
    manual: Run,
    samples: [Run; 2],
    variant: Variant,
    mode: Mode,
    experiment: SelectionExperiment,
    rival: Option<String>,
}

impl Inspector {
    fn new(catalog: &Catalog, deck: Deck) -> Result<Self, Error> {
        Ok(Self {
            deck,
            manual: Run::new(Battle::new(catalog, [Some(deck); 2], sample::START)?),
            samples: [
                Run::new(Variant::Baseline.start(catalog)?),
                Run::new(Variant::Swap.start(catalog)?),
            ],
            variant: Variant::Baseline,
            mode: Mode::Manual,
            experiment: SelectionExperiment {
                word: sample::SELECTION_STATES[0],
                page: 0,
                trial: Trial::new(catalog, [deck; 2], sample::SELECTION_STATES[0], None)?,
                rival: None,
            },
            rival: None,
        })
    }

    fn command(
        &mut self,
        catalog: &Catalog,
        op: InspectOp,
        index: i32,
        text: String,
    ) -> Result<(), String> {
        use InspectOp::*;
        match op {
            Open | Manual => self.mode = Mode::Manual,
            Reference => self.mode = Mode::Reference,
            Experiment => self.mode = Mode::Experiment,
            _ => (),
        }
        if self.mode == Mode::Experiment {
            return self.experiment.command(catalog, self.deck, op, index, text);
        }
        let replay = self.mode == Mode::Reference;
        if replay && matches!(op, Baseline | Swap) {
            let target = self.samples[self.variant as usize].pos.log.len();
            self.variant = if op == Swap {
                Variant::Swap
            } else {
                Variant::Baseline
            };
            return self.samples[self.variant as usize].seek(self.variant, target);
        }
        let run = if replay {
            &mut self.samples[self.variant as usize]
        } else {
            &mut self.manual
        };
        match op {
            Back => run.back(),
            Reset => run.reset(),
            Mark => run.saved = Some(run.pos.clone()),
            Restore => {
                if let Some(snapshot) = &run.saved {
                    run.pos = snapshot.clone();
                }
            }
            Seek if replay => run.seek(self.variant, index as usize)?,
            Advance if replay => run.advance(self.variant)?,
            Advance => run.manual(Input::NextTurn).map_err(problem)?,
            UseLeft | UseRight if !replay => {
                let side = if op == UseLeft { Left } else { Right };
                run.manual(Input::Action(side, Source::Slot(index as usize)))
                    .map_err(problem)?;
            }
            Opponent | Mirror if !replay && run.pos.log.is_empty() => {
                let (deck, name) = if op == Mirror {
                    (self.deck, None)
                } else {
                    if text.is_empty() {
                        return Ok(());
                    }
                    let (deck, name) = load_opponent(catalog, text)?;
                    (deck, Some(name))
                };
                let battle = Battle::new(catalog, [Some(self.deck), Some(deck)], sample::START)
                    .map_err(problem)?;
                self.manual = Run::new(battle);
                self.rival = name;
            }
            _ => (),
        }
        Ok(())
    }

    fn view(&self, s: &Session) -> InspectorData {
        if self.mode == Mode::Experiment {
            return self.experiment.view(s);
        }
        let replay = self.mode == Mode::Reference;
        let run = if replay {
            &self.samples[self.variant as usize]
        } else {
            &self.manual
        };
        let Position { battle, log } = &run.pos;
        let selection = if replay {
            sample::selection(battle.turn())
        } else {
            None
        };
        let panel = |side: Side, caption: &str| {
            let mut rows = Vec::new();
            let current = match log.last().map(|step| step.input) {
                Some(Input::Action(actor, source)) if actor == side => Some(source),
                _ => None,
            };
            if let Some(slots) = battle.slots(side) {
                for (i, slot) in slots.iter().enumerate() {
                    let mut row = slot_row(s, slot.id, slot_label(i));
                    row.hp = i32::from(slot.hp);
                    row.selected = selection.is_some_and(|sel| sel.player_slots.contains(&i));
                    row.current = current == Some(Source::Slot(i));
                    row.uses = slot.uses as i32;
                    row.recent = slot.last_turn == Some(battle.turn());
                    rows.push(row);
                }
            } else {
                // Verified opponent records, not inferred physical deck positions.
                for (i, id) in sample::OPPONENT_IDS.into_iter().enumerate() {
                    let record = sample::OPPONENT_FIRST + i as u8;
                    let mut row = slot_row(s, id, format!("#{record}"));
                    row.current =
                        matches!(current, Some(Source::Record {index, ..}) if index == record);
                    row.selected =
                        selection.is_some_and(|sel| sel.opponent_records.contains(&record));
                    row.recent = log.iter().rev().take_while(|step| step.turn == battle.turn()).any(|step| {
                        matches!(step.input, Input::Action(Right, Source::Record {index,..}) if index == record)
                    });
                    rows.push(row);
                }
            }
            PanelData {
                caption: caption.into(),
                hp: battle.hp()[side as usize].into(),
                previous_hp: log.last().map_or(battle.hp(), |step| step.before)[side as usize]
                    .into(),
                rows: ModelRc::new(VecModel::from(rows)),
                ..Default::default()
            }
        };
        let events: Vec<_> = log
            .iter()
            .rev()
            .map(|step| log_row(s, battle, step))
            .collect();
        let (difference, comparison) =
            sample::first_difference().map_or((-1, String::new()), |(step, base, swap)| {
                let label = if replay && log.len() == step {
                    format!("对手 HP   原始 {}   /   换槽 {}", base[1], swap[1])
                } else {
                    String::new()
                };
                (step as i32, label)
            });
        InspectorData {
            swapped: self.variant == Variant::Swap,
            turn_starts: ModelRc::new(VecModel::from(
                sample::turn_starts().map(|n| n as i32).to_vec(),
            )),
            difference,
            comparison: comparison.into(),
            left: panel(
                Left,
                if replay {
                    if self.variant == Variant::Swap {
                        "R4-B01"
                    } else {
                        "R6-S01"
                    }
                } else {
                    "当前构筑"
                },
            ),
            right: panel(
                Right,
                if replay {
                    "记录 #11–21"
                } else {
                    self.rival.as_deref().unwrap_or("镜像构筑")
                },
            ),
            selection: selection.map_or_else(Default::default, |sel| {
                let [a, b, c] = sel.player_slots;
                let [w, x, y, z] = sel.opponent_records;
                format!("我方槽位  {a}·{b}·{c}    对手记录  {w}·{x}·{y}·{z}").into()
            }),
            sample: replay,
            turn: battle.turn() as i32,
            frame: battle.frame() as i32,
            finished: battle.hp().contains(&0),
            mark: run.saved.as_ref().map_or(-1, |p| p.log.len() as i32),
            events: ModelRc::new(VecModel::from(events)),
            mirroring: self.rival.is_none(),
            steps: sample::STEPS as i32,
            ..Default::default()
        }
    }
}

fn slot_label(slot: usize) -> String {
    match slot {
        0 => "N".into(),
        10 => "R".into(),
        11 => "L".into(),
        _ => format!("{slot:02}"),
    }
}

fn slot_row(s: &Session, id: u8, label: String) -> SlotRow {
    let mut row = SlotRow {
        label: label.into(),
        ..Default::default()
    };
    if let Some(card) = s.cards.get(&id) {
        row.element = card.element.clone();
        row.icon = card.icon.clone();
        row.name = card.name.clone();
        row.verified = s.catalog.get(id).is_some_and(|c| c.has_verified_effect());
        row.hp = card.hp;
        row.ap = card.ap;
        row.sp = card.sp;
    }
    row
}

fn log_row(s: &Session, battle: &Battle, step: &Step) -> LogRow {
    let side = |side| if side == Left { "我方" } else { "对手" };
    let mut row = LogRow {
        turn: step.turn as i32,
        frame: step.frame as i32,
        hp: format!("{} / {}", step.after[0], step.after[1]).into(),
        ..Default::default()
    };
    let label = match step.input {
        Input::NextTurn => {
            row.boundary = true;
            format!("第 {} 回合开始", step.turn)
        }
        Input::Observe(_) => {
            row.observed = true;
            if step.frame == 3136 {
                "我方  蓄力射击".into()
            } else {
                "来源待确认".into()
            }
        }
        Input::ObserveChip(..) => {
            row.observed = true;
            "芯片 HP".into()
        }
        Input::Action(actor, source) => {
            let (slot, id) = match source {
                Source::Slot(i) => (slot_label(i), battle.slots(actor).unwrap()[i].id),
                Source::Chip(id) => (format!("ID {id}"), id),
                Source::Record { index: 21, chip_id } => ("R 插入 #21".into(), chip_id),
                Source::Record { index, chip_id } => (format!("#{index}"), chip_id),
            };
            format!("{} {}  {}", side(actor), slot, s.cards[&id].name)
        }
    };
    row.label = label.into();
    for target in [Left, Right] {
        let i = target as usize;
        let delta = i32::from(step.after[i]) - i32::from(step.before[i]);
        if delta != 0 {
            row.delta = format!("{} {delta:+}", side(target)).into();
            row.gain = delta > 0;
        }
    }
    row
}

pub(super) fn bind(ui: &Editor, session: Rc<RefCell<Session>>) {
    let window = ui.as_weak();
    let state: RefCell<Option<Inspector>> = RefCell::new(None);
    ui.on_inspect(move |op, index, input| {
        let ui = window.unwrap();
        let text = if op == InspectOp::Opponent {
            let dir = session.borrow().draft.directory();
            files::browse(&dir, FileTask::Open).to_string()
        } else {
            input.to_string()
        };
        let s = session.borrow();
        let mut state = state.borrow_mut();
        if state
            .as_ref()
            .is_none_or(|inspector| inspector.deck != s.deck)
        {
            match Inspector::new(&s.catalog, s.deck) {
                Ok(inspector) => *state = Some(inspector),
                Err(e) => {
                    ui.set_status(problem(e).into());
                    return;
                }
            }
        }
        let inspector = state.as_mut().unwrap();
        let result = inspector.command(&s.catalog, op, index, text);
        let mut data = inspector.view(&s);
        if let Err(e) = result {
            data.error = e.into();
        }
        ui.set_inspector(data);
        ui.set_debugging(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use InspectOp::*;
    use std::{env, fs};

    #[test]
    fn selection_word_accepts_only_one_to_four_hex_digits() {
        for (text, word) in [
            ("0", 0),
            (" fFff ", 65535),
            ("0XaB", 171),
            ("0xe2EA", 0xe2ea),
        ] {
            assert_eq!(SelectionExperiment::parse(text), Ok(word));
        }
        for invalid in [
            "", "0x", "10000", "0x00000", "G123", "-1", "+1", "１２", "1 2",
        ] {
            assert!(SelectionExperiment::parse(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    #[ignore = "local A89J"]
    fn switch_stage_uses_navi_limits_and_undo_restores_water_clear() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default()
            .replacing(&cat, 0, 210)
            .unwrap()
            .replacing(&cat, 1, 30)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op, index, text: &str| {
            ui.command(&session.catalog, op, index, text.into())?;
            Ok::<_, String>(ui.view(&session))
        };
        act(Experiment, 0, "").unwrap();
        let initial = act(ExperimentPage, 2, "").unwrap();
        assert_eq!(initial.opening_stage, -1);
        assert_eq!(initial.trial.left_hp, 500);
        let start = act(Stage, 1, "").unwrap();
        assert_eq!((start.trial.left_hp, start.trial.right_hp), (450, 450));
        assert!(act(ObserveHp, 0, "451,450").is_err());
        assert!(act(Stage, 7, "").is_err());
        let next = act(Predict, 0, "").unwrap();
        assert_eq!((next.opening_stage, next.trial.stage), (1, 0));
        assert_eq!(act(Back, 0, "").unwrap().trial.stage, 1);
        act(ObserveHp, 0, "430,400").unwrap();
        assert_eq!(act(Stage, 1, "").unwrap().trial.history.row_count(), 1);
        let changed = act(Stage, 2, "").unwrap();
        assert_eq!(changed.trial.history.row_count(), 0);
        assert_eq!(changed.trial.left_hp, 450);
        assert_eq!(act(Stage, -1, "").unwrap().trial.left_hp, 500);
    }

    #[test]
    #[ignore = "local A89J"]
    fn field_preview_and_undo_keep_the_opening_stage_separate() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default()
            .replacing(&cat, 0, 200)
            .unwrap()
            .replacing(&cat, 1, 189)
            .unwrap()
            .replacing(&cat, 3, 31)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op, index| {
            ui.command(&session.catalog, op, index, "".into()).unwrap();
            ui.view(&session)
        };
        act(Experiment, 0);
        act(ExperimentPage, 2);
        let start = act(Stage, 6);
        assert_eq!(start.trial.stage, 6);
        assert!(start.trial.hint.contains("场地变为空洞"));
        let first = act(Predict, 0);
        assert_eq!((first.opening_stage, first.trial.stage), (6, 5));
        let blocked = act(Predict, 0).trial;
        assert!(blocked.predictable && !blocked.verified);
        assert!(blocked.hint.contains("空洞阻挡"));
        let result = act(Predict, 0).trial;
        assert_eq!(result.history.row_data(2).unwrap().mode, "受阻");
        assert_eq!((result.left_hp, result.right_hp), (500, 500));
        assert_eq!(act(Back, 0).trial.word, blocked.word);
        act(Back, 0);
        assert_eq!(act(Back, 0).trial.stage, 6);
        assert_eq!(act(Unchanged, 0).trial.stage, 5);
        let reset = act(Stage, 5).trial;
        assert_eq!(reset.history.row_count(), 0);
        assert_eq!(reset.stage, 5);
    }

    #[test]
    #[ignore = "local A89J"]
    fn field_phase_rejects_invalid_input_and_undo_restores_selected_chips() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default().replacing(&cat, 1, 188).unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op, index, text: &str| {
            ui.command(&session.catalog, op, index, text.into())?;
            Ok::<_, String>(ui.view(&session))
        };
        act(Experiment, 0, "").unwrap();
        act(ExperimentPage, 2, "").unwrap();
        act(Stage, 0, "").unwrap();
        assert!(act(FieldPhase, 0, "450,420").is_err());
        act(Predict, 0, "").unwrap();
        assert!(act(Predict, 0, "").unwrap().trial.field_phase);
        for invalid in ["", "500,0", "501,200"] {
            assert!(act(FieldPhase, 0, invalid).is_err());
        }
        let end = act(FieldPhase, 0, "440,350").unwrap();
        assert_eq!((end.trial.left_hp, end.trial.right_hp), (420, 330));
        assert_eq!(end.trial.history.row_count(), 3);
        assert!(end.left.rows.row_data(1).unwrap().destroyed);
        assert!(end.right.rows.row_data(1).unwrap().destroyed);
        assert!(!end.trial.field_phase);
        assert!(act(FieldPhase, 0, "420,330").is_err());
        let back = act(Back, 0, "").unwrap();
        assert!(back.trial.field_phase);
        assert_eq!(back.left.rows.row_data(1).unwrap().hp, 10);
        assert_eq!(back.trial.left_hp, 500);
        assert_eq!(act(Reset, 0, "").unwrap().trial.stage, 0);
    }

    #[test]
    #[ignore = "local A89J"]
    fn trial_prediction_skips_destroyed_chip_and_undo_restores_it() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default()
            .replacing(&cat, 1, 31)
            .unwrap()
            .replacing(&cat, 3, 4)
            .unwrap()
            .replacing(&cat, 6, 68)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op| {
            ui.command(&session.catalog, op, 2, String::new()).unwrap();
            ui.view(&session)
        };
        let preview = act(Experiment);
        assert!(preview.right.path.row_data(1).unwrap().destroyed);
        assert!(!preview.left.path.row_data(1).unwrap().destroyed);
        let start = act(ExperimentPage);
        assert!(start.trial.predictable && start.trial.hint.contains("40 → 0"));
        assert_eq!(start.pairs.row_data(1).unwrap().reason, "仅一方可用");
        let hit = act(Predict);
        let slot = hit.right.rows.row_data(3).unwrap();
        assert!(slot.destroyed && slot.hp == 0);
        assert_eq!(hit.trial.right_hp, 410);
        assert!(hit.trial.hint.contains("未命中"));
        let miss = act(Predict);
        assert_eq!(miss.trial.right_hp, 410);
        assert!(miss.left.rows.row_data(3).unwrap().current);
        let next = act(Predict);
        assert!(next.left.rows.row_data(6).unwrap().current);
        assert_eq!(next.right.rows.row_data(1).unwrap().hp, 100);
        act(Back);
        act(Back);
        let undo = act(Back);
        let slot = undo.right.rows.row_data(3).unwrap();
        assert!(!slot.destroyed && slot.hp == 40);
        assert_eq!(undo.trial.word, start.trial.word);
        let manual = act(Hit);
        assert!(!manual.trial.predictable);
        assert_eq!(manual.right.rows.row_data(3).unwrap().hp, 40);
        assert_eq!(session.deck, deck);
    }

    #[test]
    #[ignore = "local A89J"]
    fn trial_advances_known_words_and_keeps_the_opening_preview() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default()
            .replacing(&cat, 1, 4)
            .unwrap()
            .replacing(&cat, 3, 52)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op, i| {
            ui.command(&session.catalog, op, i, String::new()).unwrap();
            ui.view(&session)
        };
        let preview = act(Experiment, 0).pairs.row_data(1).unwrap();
        assert!(preview.right_first && preview.reason.contains("7CCD"));
        act(ExperimentPage, 2);
        act(Hit, 0);
        let next = act(Unchanged, 0);
        assert_eq!(next.trial.word, "同速 0x7CCD");
        assert!(next.right.rows.row_data(3).unwrap().current);
        let log = act(Hit, 0).trial.history;
        assert_eq!(log.row_data(2).unwrap().word, "7CCD");
        assert_eq!(act(Back, 0).trial.word, "同速 0x7CCD");
        assert_eq!(
            act(ExperimentPage, 0).pairs.row_data(1).unwrap().reason,
            preview.reason
        );
    }

    #[test]
    #[ignore = "local A89J"]
    fn trial_rewinds_words_and_attempts_without_changing_manual_or_sample_runs() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default()
            .replacing(&cat, 1, 31)
            .unwrap()
            .replacing(&cat, 3, 52)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op, i, text: &str| {
            ui.command(&session.catalog, op, i, text.into())?;
            Ok::<_, String>(ui.view(&session))
        };
        act(Experiment, 0, "").unwrap();
        let start = act(ExperimentPage, 2, "").unwrap();
        assert!(start.left.rows.row_data(1).unwrap().current);
        let first = act(Hit, 0, "").unwrap();
        assert!(first.left.rows.row_data(1).unwrap().recent);
        assert!(first.right.rows.row_data(1).unwrap().current);
        assert_eq!(first.trial.right_hp, 410);
        assert_eq!(
            first.right.rows.row_data(0).unwrap().hp,
            first.trial.right_hp
        );
        assert_eq!(first.left.rows.row_data(0).unwrap().hp, first.trial.left_hp);
        assert!(act(ObserveHp, 0, "400,501").is_err());
        let wait = act(Unchanged, 0, "").unwrap().trial;
        assert!(wait.needs_word);
        assert_eq!((wait.left_hp, wait.right_hp), (500, 410));
        assert!(act(Hit, 0, "").is_err());
        assert!(act(LiveWord, 0, "GG").is_err());
        let right = act(LiveWord, 0, "7ccd").unwrap();
        assert!(right.right.rows.row_data(3).unwrap().current);
        assert_eq!(right.trial.history.row_count(), 3);
        assert!(act(Back, 0, "").unwrap().trial.needs_word);
        let left = act(LiveWord, 0, "0x0A7C").unwrap();
        assert!(left.left.rows.row_data(3).unwrap().current);
        let ko = act(ObserveHp, 0, "500,0").unwrap().trial;
        assert!(!ko.ready && ko.title.contains("归零"));
        assert_eq!(act(Back, 0, "").unwrap().trial.right_hp, 410);
        assert_eq!(act(Manual, 0, "").unwrap().right.hp, 500);
        assert_eq!(act(Reference, 0, "").unwrap().frame, 0);
        assert_eq!(act(Experiment, 0, "").unwrap().trial.history.row_count(), 3);
        assert!(act(ApplyState, 0, "10000").is_err());
        assert_eq!(act(Preset, 0, "").unwrap().trial.history.row_count(), 3);
        assert_eq!(act(Preset, 1, "").unwrap().trial.history.row_count(), 0);
        act(Hit, 0, "").unwrap();
        let reset = act(Reset, 0, "").unwrap().trial;
        assert_eq!(
            (reset.left_hp, reset.right_hp, reset.history.row_count()),
            (500, 500, 0)
        );
        assert_eq!(session.deck, deck);
    }

    #[test]
    #[ignore = "local A89J"]
    fn selection_experiment_is_read_only_and_independent_of_both_runs() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default().replacing(&cat, 1, 4).unwrap();
        let rival = Deck::default().replacing(&cat, 1, 52).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rival.gp.toml");
        let original = toml::to_string(&rival).unwrap();
        fs::write(&path, &original).unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let mut ui = Inspector::new(&session.catalog, deck).unwrap();
        let mut act = |op, i, text: &str| {
            ui.command(&session.catalog, op, i, text.into())?;
            Ok::<_, String>(ui.view(&session))
        };
        act(UseLeft, 1, "").unwrap();
        act(Mark, 0, "").unwrap();
        act(Reference, 0, "").unwrap();
        act(Seek, 18, "").unwrap();
        let first = act(Experiment, 0, "").unwrap();
        assert!(first.experiment && first.mirroring && !first.sample);
        assert_eq!(first.state_word, "0xE2EA");
        assert_eq!(first.pairs.row_count(), 3);
        assert!(first.pairs.row_data(0).unwrap().left_first);
        assert!(first.pairs.row_data(1).unwrap().skip);
        let flipped = act(ApplyState, 0, "0093").unwrap();
        assert!(flipped.pairs.row_data(0).unwrap().right_first);
        let selected = |panel: &PanelData| {
            panel
                .rows
                .iter()
                .enumerate()
                .filter_map(|(i, row)| row.selected.then_some(i))
                .collect::<Vec<_>>()
        };
        for (i, (left, right)) in [
            ([1, 3, 6], [1, 3, 7]),
            ([1, 3, 6], [2, 4, 8]),
            ([2, 4, 8], [2, 4, 7]),
        ]
        .into_iter()
        .enumerate()
        {
            let data = act(Preset, i as i32, "").unwrap();
            assert_eq!(selected(&data.left), left);
            assert_eq!(selected(&data.right), right);
            assert_eq!(data.left.path.row_count(), 3);
            assert_eq!(data.left.path.row_data(1).unwrap().name, "");
            assert_eq!(data.state_word, data.presets.row_data(i).unwrap());
        }
        assert_eq!(act(ApplyState, -1, "0").unwrap().state_word, "0xFFFF");
        assert_eq!(act(ApplyState, 1, "FFFF").unwrap().state_word, "0x0000");
        assert!(act(ApplyState, 0, "10000").is_err());
        assert_eq!(act(Experiment, 0, "").unwrap().state_word, "0x0000");
        act(ApplyState, 0, "e2ea").unwrap();
        assert_eq!(act(Hit, 0, "").unwrap().trial.history.row_count(), 1);
        let loaded = act(Opponent, 0, path.to_str().unwrap()).unwrap();
        assert_eq!(loaded.trial.history.row_count(), 0);
        assert!(!loaded.mirroring);
        assert_eq!(
            loaded.left.path.row_data(0).unwrap().name,
            session.cards[&4].name
        );
        assert_eq!(
            loaded.right.path.row_data(0).unwrap().name,
            session.cards[&52].name
        );
        assert!(
            act(
                Opponent,
                0,
                dir.path().join("missing.gp.toml").to_str().unwrap()
            )
            .is_err()
        );
        assert_eq!(act(Opponent, 0, "").unwrap().right.caption, "rival.gp.toml");
        for op in [UseLeft, UseRight, Advance, Seek, Reset, Mark, Restore] {
            assert_eq!(act(op, 1, "").unwrap().events.row_count(), 0);
        }
        let manual = act(Manual, 0, "").unwrap();
        assert_eq!(
            (manual.mark, manual.right.hp, manual.mirroring),
            (1, 470, true)
        );
        assert_eq!(act(Reference, 0, "").unwrap().frame, 9068);
        assert!(!act(Experiment, 0, "").unwrap().mirroring);
        assert!(act(Mirror, 0, "").unwrap().mirroring);
        assert_eq!(session.deck, deck);
        assert!(session.history.past.is_empty());
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    #[ignore = "local A89J"]
    fn comparing_samples_keeps_the_step_and_separates_checkpoints() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let session = Session::new(cat, Draft::untitled(), Deck::default(), &[]);
        let mut inspector = Inspector::new(&session.catalog, session.deck).unwrap();
        let mut act = |op, index| {
            inspector
                .command(&session.catalog, op, index, String::new())
                .unwrap();
            inspector.view(&session)
        };
        let data = act(Reference, 0);
        assert_eq!(data.difference, 18);
        let base = act(Seek, data.difference);
        assert_eq!((base.frame, base.right.hp), (9068, 60));
        assert!(base.comparison.contains("60") && base.comparison.contains("90"));
        act(Mark, 0);
        let swap = act(Swap, 0);
        assert_eq!((swap.frame, swap.right.hp, swap.mark), (9068, 90, -1));
        assert_eq!(
            swap.left.rows.row_data(2).unwrap().name,
            base.left.rows.row_data(4).unwrap().name
        );
        assert!(swap.left.rows.row_data(2).unwrap().current);
        assert!(act(Advance, 0).finished);
        let turn = act(Seek, data.turn_starts.row_data(1).unwrap());
        assert_eq!((turn.turn, turn.frame, turn.finished), (2, 3825, false));
        assert_eq!(turn.left.rows.row_data(2).unwrap().uses, 0);
        assert_eq!(turn.comparison, "");
        act(Mark, 0);
        assert_eq!(act(Baseline, 0).frame, 3825);
        assert_eq!(act(Restore, 0).right.hp, 60);
        assert_eq!(act(Swap, 0).mark, 8);
        assert_eq!(act(Restore, 0).frame, 3825);
        assert_eq!(act(Seek, 0).events.row_count(), 0);
        assert_eq!(act(Manual, 0).events.row_count(), 0);
        assert_eq!(act(Seek, 18).events.row_count(), 0);
        act(Reference, 0);
        for invalid in [-1, 20] {
            assert!(
                inspector
                    .command(&session.catalog, Seek, invalid, String::new())
                    .is_err()
            );
            assert_eq!(inspector.view(&session).frame, 0);
        }
    }

    #[test]
    #[ignore = "local A89J"]
    fn playback_highlights_sources_and_hp_across_boundaries() {
        use slint::Model;
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let session = Session::new(cat, Draft::untitled(), Deck::default(), &[]);
        let mut inspector = Inspector::new(&session.catalog, session.deck).unwrap();
        let mut act = |op| {
            inspector
                .command(&session.catalog, op, 0, String::new())
                .unwrap();
            inspector.view(&session)
        };
        let initial = act(Reference);
        assert!(initial.right.rows.row_data(7).unwrap().selected); // empty #18
        assert_eq!(initial.right.rows.row_data(7).unwrap().name, "");
        let first = act(Advance);
        assert_eq!((first.right.previous_hp, first.right.hp), (500, 470));
        assert!(first.left.rows.row_data(1).unwrap().current);
        assert!(!first.left.rows.row_data(10).unwrap().current); // same chip in R
        let second = act(Advance);
        assert!(second.right.rows.row_data(1).unwrap().current);
        assert!(!second.right.rows.row_data(2).unwrap().current); // duplicate #13
        act(Advance);
        let heal = act(Advance);
        assert_eq!((heal.right.previous_hp, heal.right.hp), (410, 460));
        act(Advance);
        act(Advance);
        let shot = act(Advance);
        assert!(shot.events.row_data(0).unwrap().observed);
        assert!(
            shot.left
                .rows
                .iter()
                .chain(shot.right.rows.iter())
                .all(|row| !row.current)
        );
        let next = act(Advance);
        assert_eq!(next.turn, 2);
        assert!(next.right.rows.row_data(2).unwrap().selected);
        assert!(
            next.left
                .rows
                .iter()
                .chain(next.right.rows.iter())
                .all(|row| !row.recent && !row.current)
        );
        for _ in 0..8 {
            act(Advance);
        }
        let before = act(Mark);
        assert_eq!(before.frame, 8002);
        let inserted = before.right.rows.row_data(10).unwrap();
        assert!(inserted.current && inserted.recent && !inserted.selected);
        assert!(
            before
                .events
                .row_data(0)
                .unwrap()
                .label
                .contains("R 插入 #21")
        );
        assert_eq!(act(Advance).turn, 3);
        assert!(act(Back).right.rows.row_data(10).unwrap().current);
        assert_eq!(act(Reset).events.row_count(), 0);
        let restored = act(Restore);
        assert_eq!((restored.left.previous_hp, restored.left.hp), (330, 320));
        assert!(restored.right.rows.row_data(10).unwrap().current);
    }

    #[test]
    #[ignore = "local A89J"]
    fn switching_sources_and_restoring_a_snapshot_leave_the_editor_untouched() {
        let cat =
            Catalog::read(&fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap()).unwrap();
        let deck = Deck::default()
            .replacing(&cat, 1, 4)
            .unwrap()
            .replacing(&cat, 2, 36)
            .unwrap();
        let other = Deck::default().replacing(&cat, 1, 52).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("other.gp.toml");
        let text = toml::to_string(&other).unwrap();
        fs::write(&path, &text).unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &[]);
        let cat = &session.catalog;
        let mut ui = Inspector::new(cat, session.deck).unwrap();
        let act = |ui: &mut Inspector, op| ui.command(cat, op, 1, String::new()).unwrap();
        assert!(
            ui.command(cat, Opponent, 0, "missing.gp.toml".into())
                .is_err()
        );
        assert_eq!(ui.manual.pos.battle.slots(Right).unwrap()[1].id, 4);
        ui.command(cat, Opponent, 0, path.to_str().unwrap().into())
            .unwrap();
        assert_eq!(ui.manual.pos.battle.slots(Right).unwrap()[1].id, 52);
        act(&mut ui, UseLeft);
        act(&mut ui, Mark);
        act(&mut ui, Advance);
        act(&mut ui, UseRight);
        assert_eq!(ui.manual.pos.battle.hp(), [440, 470]);
        let last = ui.manual.pos.log.clone();
        act(&mut ui, Back);
        assert_eq!(ui.manual.pos.battle.hp(), [500, 470]);
        act(&mut ui, UseRight);
        assert_eq!(ui.manual.pos.log, last);
        act(&mut ui, Reference);
        for _ in 0..sample::STEPS {
            act(&mut ui, Advance);
        }
        assert_eq!(
            ui.samples[Variant::Baseline as usize].pos.battle.hp(),
            [320, 0]
        );
        act(&mut ui, Manual);
        act(&mut ui, Reset);
        act(&mut ui, Restore);
        assert_eq!(ui.manual.pos.battle.turn(), 1);
        assert_eq!(ui.manual.pos.battle.hp(), [500, 470]);
        assert!(ui.command(cat, UseLeft, 2, String::new()).is_err());
        assert_eq!(ui.manual.pos.log.len(), 1);
        assert_eq!(session.deck, deck);
        assert!(session.history.past.is_empty());
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }
}
