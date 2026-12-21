//! In-memory battle inspection. No writes to the draft, its history or SRAM.
use super::{
    Draft, Editor, FileTask, InspectOp, InspectorData, LogRow, PanelData, Session, SlotRow, files,
};
use exegp_compat::{
    Catalog, Deck,
    battle::{
        Battle, Error, Input,
        Side::{self, Left, Right},
        Source, Step,
        sample::{self, Variant},
    },
};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};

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

struct Inspector {
    deck: Deck,
    manual: Run,
    samples: [Run; 2],
    variant: Variant,
    sample: bool,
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
            sample: false,
            rival: None,
        })
    }

    fn command(
        &mut self,
        catalog: &Catalog,
        op: InspectOp,
        index: i32,
        path: String,
    ) -> Result<(), String> {
        use InspectOp::*;
        if self.sample && matches!(op, Baseline | Swap) {
            let target = self.samples[self.variant as usize].pos.log.len();
            self.variant = if op == Swap {
                Variant::Swap
            } else {
                Variant::Baseline
            };
            return self.samples[self.variant as usize].seek(self.variant, target);
        }
        let run = if self.sample {
            &mut self.samples[self.variant as usize]
        } else {
            &mut self.manual
        };
        match op {
            Open | Manual => self.sample = false,
            Reference => self.sample = true,
            Back => run.back(),
            Reset => run.reset(),
            Mark => run.saved = Some(run.pos.clone()),
            Restore => {
                if let Some(snapshot) = &run.saved {
                    run.pos = snapshot.clone();
                }
            }
            Seek if self.sample => run.seek(self.variant, index as usize)?,
            Advance if self.sample => run.advance(self.variant)?,
            Advance => run.manual(Input::NextTurn).map_err(problem)?,
            UseLeft | UseRight if !self.sample => {
                let side = if op == UseLeft { Left } else { Right };
                run.manual(Input::Action(side, Source::Slot(index as usize)))
                    .map_err(problem)?;
            }
            Opponent | Mirror if !self.sample && run.pos.log.is_empty() => {
                let (deck, name) = if op == Mirror {
                    (self.deck, None)
                } else {
                    if path.is_empty() {
                        return Ok(());
                    }
                    let other = Draft::open(path.into(), catalog)?;
                    let deck = other.saved.ok_or("找不到对手构筑")?;
                    let name = other
                        .path
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
                    (deck, name)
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
        let run = if self.sample {
            &self.samples[self.variant as usize]
        } else {
            &self.manual
        };
        let Position { battle, log } = &run.pos;
        let selection = if self.sample {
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
            }
        };
        let events: Vec<_> = log
            .iter()
            .rev()
            .map(|step| log_row(s, battle, step))
            .collect();
        let (difference, comparison) =
            sample::first_difference().map_or((-1, String::new()), |(step, base, swap)| {
                let label = if self.sample && log.len() == step {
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
                if self.sample {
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
                if self.sample {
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
            sample: self.sample,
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
    ui.on_inspect(move |op, index| {
        let ui = window.unwrap();
        let path = if op == InspectOp::Opponent {
            let dir = session.borrow().draft.directory();
            files::browse(&dir, FileTask::Open).to_string()
        } else {
            String::new()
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
        let result = inspector.command(&s.catalog, op, index, path);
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
