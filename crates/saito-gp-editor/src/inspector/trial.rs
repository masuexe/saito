//! An independent, undoable three-pair trial. Only confirmations advance it.
use super::{InspectOp, Session, TrialData, TrialRow, problem};
use exegp_compat::{
    Catalog, Deck,
    battle::{
        Error, Side, sample,
        turn::{Attempt, Outcome, Status, Turn, TurnError},
    },
};
use slint::{ModelRc, VecModel};

pub(super) struct Trial {
    turn: Turn,
    history: Vec<(Turn, Entry)>,
}

enum Entry {
    Word(usize, u16),
    Action(Attempt, Outcome, [u16; 2]),
}

fn label(s: &Session, a: Attempt) -> String {
    let actor = if a.side == Side::Left {
        "我方"
    } else {
        "对手"
    };
    format!("{actor} {:02}  {}", a.slot, s.cards[&a.chip].name)
}

fn error(err: TurnError) -> String {
    match err {
        TurnError::Battle(e) => problem(e),
        TurnError::Unexpected(_) => "当前步骤不能执行此操作".into(),
    }
}

fn parse_hp(text: &str) -> Result<[u16; 2], String> {
    let invalid = "请填写我方和对手的剩余 HP，范围 0 至 500";
    let (a, b) = text.split_once(',').ok_or(invalid)?;
    let parse = |value: &str| {
        value
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|n| *n <= 500)
            .ok_or(invalid)
    };
    Ok([parse(a)?, parse(b)?])
}

impl Trial {
    pub(super) fn new(catalog: &Catalog, decks: [Deck; 2], word: u16) -> Result<Self, Error> {
        Ok(Self {
            turn: Turn::new(catalog, decks, sample::START, word)?,
            history: vec![],
        })
    }

    pub(super) fn initial(&self) -> &Turn {
        self.history.first().map_or(&self.turn, |(start, _)| start)
    }

    pub(super) fn command(&mut self, op: InspectOp, text: &str) -> Result<(), String> {
        use InspectOp::*;
        match op {
            Back => {
                if let Some((previous, _)) = self.history.pop() {
                    self.turn = previous;
                }
            }
            Reset => {
                if let Some((start, _)) = self.history.first() {
                    self.turn = start.clone();
                    self.history.clear();
                }
            }
            LiveWord => {
                let Status::NeedsWord { pair } = self.turn.status() else {
                    return Err("当前步骤无需输入同速状态".into());
                };
                let word = super::SelectionExperiment::parse(text)
                    .map_err(|_| "请填写行动前的 1 至 4 位十六进制状态")?;
                let before = self.turn.clone();
                self.turn.supply_word(word).map_err(error)?;
                self.history.push((before, Entry::Word(pair, word)));
            }
            Hit | Unchanged | ObserveHp => {
                let outcome = match op {
                    Hit => Outcome::Hit,
                    Unchanged => Outcome::Observed(self.turn.hp()),
                    _ => Outcome::Observed(parse_hp(text)?),
                };
                let before = self.turn.clone();
                let attempt = self.turn.settle(outcome).map_err(error)?;
                self.history
                    .push((before, Entry::Action(attempt, outcome, self.turn.hp())));
            }
            _ => (),
        }
        Ok(())
    }

    pub(super) fn pending(&self, side: Side, slot: usize) -> bool {
        matches!(self.turn.status(), Status::Ready(a) if (a.side, a.slot) == (side,slot))
    }

    pub(super) fn acted(&self, side: Side, slot: usize) -> bool {
        self.history
            .iter()
            .any(|(_, e)| matches!(e, Entry::Action(a, ..) if (a.side, a.slot) == (side,slot)))
    }

    pub(super) fn view(&self, s: &Session) -> TrialData {
        let [left, right] = self.turn.hp();
        let rows: Vec<_> = self
            .history
            .iter()
            .map(|(before, entry)| match *entry {
                Entry::Word(pair, word) => TrialRow {
                    label: format!("第 {pair} 对  ·  同速").into(),
                    word: format!("{word:04X}").into(),
                    mode: "手动".into(),
                    value: "—".into(),
                },
                Entry::Action(a, outcome, hp) => TrialRow {
                    label: label(s, a).into(),
                    word: before
                        .word()
                        .map_or_else(|| "—".into(), |w| format!("{w:04X}").into()),
                    mode: match outcome {
                        Outcome::Hit => "命中",
                        Outcome::Observed(_) if hp == before.hp() => "不变",
                        Outcome::Observed(_) => "录入",
                    }
                    .into(),
                    value: format!("{} / {}", hp[0], hp[1]).into(),
                },
            })
            .collect();
        let mut data = TrialData {
            left_hp: left.into(),
            right_hp: right.into(),
            history: ModelRc::new(VecModel::from(rows)),
            ..Default::default()
        };
        let (title, hint) = match self.turn.status() {
            Status::Ready(a) => {
                data.ready = true;
                data.verified = s.catalog.get(a.chip).unwrap().has_verified_effect();
                let hint = if data.verified {
                    "请确认本次行动对双方 HP 的影响"
                } else {
                    "效果待验证，请录入行动后的 HP"
                };
                if let Some(word) = self.turn.word() {
                    data.word =
                        format!("{} 0x{word:04X}", if a.tied { "同速" } else { "状态" }).into();
                } else {
                    data.word = "状态未知".into();
                }
                (format!("第 {} 对  ·  {}", a.pair, label(s, a)), hint)
            }
            Status::NeedsWord { pair } => {
                data.needs_word = true;
                (
                    format!("第 {pair} 对  ·  同速待判定"),
                    "前序消耗未知，请输入行动前状态",
                )
            }
            Status::KnockedOut(side) => {
                let actor = if side == Side::Left {
                    "我方"
                } else {
                    "对手"
                };
                (format!("{actor} HP 归零"), "已停止后续行动")
            }
            Status::Complete => ("三对芯片已检查完毕".into(), "空槽和不可用芯片已跳过"),
        };
        data.title = title.into();
        data.hint = hint.into();
        data
    }
}
