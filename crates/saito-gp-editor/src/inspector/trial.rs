//! An independent, undoable three-pair trial. Only confirmations advance it.
use super::{InspectOp, Session, TrialData, TrialRow, problem};
use exegp_compat::{
    Catalog, Deck,
    battle::{
        Error, Side, sample,
        turn::{Attempt, Impact, Outcome, Prediction, Status, Turn, TurnError},
    },
};
use slint::{ModelRc, VecModel};

pub(crate) const STAGES: [&str; 7] = ["普通", "岩浆", "冰面", "草地", "铝地", "空洞", "毒地"];

pub(super) struct Trial {
    turn: Turn,
    history: Vec<(Turn, Entry)>,
}

enum Entry {
    Word(usize, u16),
    Field([u16; 2], [u16; 2]),
    Action(Attempt, &'static str, [u16; 2]),
}

fn label(s: &Session, a: Attempt) -> String {
    let actor = if a.side == Side::Left {
        "我方"
    } else {
        "对手"
    };
    format!("{actor} {:02}  {}", a.slot, s.cards[&a.chip].name)
}

fn prediction_hint(p: &Prediction) -> String {
    let (actor, foe) = if p.action.side == Side::Left {
        ("我方", "对手")
    } else {
        ("对手", "我方")
    };
    let hp = p.next.hp();
    let detail = match p.impact {
        Impact::Field(dest) => format!("场地变为{}", STAGES[usize::from(dest)]),
        Impact::Blocked => "空洞阻挡，双方 HP 不变".into(),
        Impact::Barrier => format!("{actor}展开防护罩"),
        Impact::Absorbed => format!("{foe}的防护罩挡下了攻击"),
        Impact::Multi(hits) => format!(
            "{hits} 连击  ·  {foe}剩 {} HP",
            hp[1 - p.action.side as usize]
        ),
        Impact::Miss => "未命中，双方 HP 不变".into(),
        Impact::NaviOnly => format!("{foe}剩 {} HP", hp[1 - p.action.side as usize]),
        Impact::All {
            affected,
            destroyed,
        } => format!(
            "{foe}剩 {} HP  ·  波及 {affected} 枚，击破 {destroyed} 枚",
            hp[1 - p.action.side as usize]
        ),
        Impact::Recover => format!("{actor}回复至 {} HP", hp[p.action.side as usize]),
        Impact::Hit {
            slot,
            before,
            after,
        } => {
            let target = if before == 0 {
                format!("{slot:02} 槽无损伤")
            } else {
                format!("{slot:02} 槽 {before} → {after}")
            };
            format!("{foe}剩 {} HP  ·  {target}", hp[1 - p.action.side as usize])
        }
        _ => format!("{actor}完成行动"),
    };
    format!("{detail}  ·  {} 次取值", p.draws)
}

fn error(err: TurnError) -> String {
    match err {
        TurnError::Battle(e) => problem(e),
        TurnError::Unexpected(_) => "当前步骤不能执行此操作".into(),
    }
}

fn parse_hp(text: &str, maximum: [u16; 2]) -> Result<[u16; 2], String> {
    let invalid = || {
        format!(
            "我方 HP 范围 0 至 {}，对手 HP 范围 0 至 {}",
            maximum[0], maximum[1]
        )
    };
    let (a, b) = text.split_once(',').ok_or_else(invalid)?;
    let parse = |value: &str, max| {
        value
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|n| *n <= max)
            .ok_or_else(invalid)
    };
    Ok([parse(a, maximum[0])?, parse(b, maximum[1])?])
}

impl Trial {
    pub(super) fn new(
        catalog: &Catalog,
        decks: [Deck; 2],
        word: u16,
        stage: Option<u8>,
    ) -> Result<Self, Error> {
        Ok(Self {
            turn: match stage {
                Some(value) => Turn::for_stage(catalog, decks, word, value)?,
                None => Turn::new(catalog, decks, sample::START, word)?,
            },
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
                let word =
                    super::parse_seed(text).map_err(|_| "请填写行动前的 1 至 4 位十六进制状态")?;
                let before = self.turn.clone();
                self.turn.supply_word(word).map_err(error)?;
                self.history.push((before, Entry::Word(pair, word)));
            }
            FieldPhase => {
                let hp = parse_hp(text, self.initial().hp())?;
                if hp.contains(&0) {
                    return Err("领航员 HP 已归零，无法结算场地".into());
                }
                let next = self.turn.field_phase(hp).map_err(error)?;
                let previous = std::mem::replace(&mut self.turn, next);
                self.history
                    .push((previous, Entry::Field(hp, self.turn.hp())));
            }
            Predict => {
                let p = self.turn.predict().ok_or("当前行动无法预测，请手动结算")?;
                let mode = match p.impact {
                    Impact::Field(dest) => STAGES[usize::from(dest)],
                    Impact::Blocked => "受阻",
                    Impact::Barrier => "护罩",
                    Impact::Absorbed => "抵挡",
                    Impact::Multi(_) => "连击",
                    Impact::Miss => "未中",
                    Impact::Recover => "回复",
                    Impact::NaviOnly => "命中",
                    Impact::All { .. } => "全体",
                    Impact::Hit { before: 0, .. } => "空位",
                    Impact::Hit { after: 0, .. } => "破坏",
                    Impact::Hit { .. } => "命中",
                    _ => "特殊",
                };
                let previous = std::mem::replace(&mut self.turn, p.next);
                self.history
                    .push((previous, Entry::Action(p.action, mode, self.turn.hp())));
            }
            Hit | Unchanged | ObserveHp => {
                let outcome = match op {
                    Hit => Outcome::Hit,
                    Unchanged => Outcome::Observed(self.turn.hp()),
                    _ => Outcome::Observed(parse_hp(text, self.initial().hp())?),
                };
                let mode = match outcome {
                    Outcome::Hit => "手动",
                    Outcome::Observed(hp) if hp == self.turn.hp() => "不变",
                    Outcome::Observed(_) => "录入",
                };
                let before = self.turn.clone();
                let attempt = self.turn.settle(outcome).map_err(error)?;
                self.history
                    .push((before, Entry::Action(attempt, mode, self.turn.hp())));
            }
            _ => (),
        }
        Ok(())
    }

    pub(super) fn chip_hp(&self, side: Side, slot: usize) -> u16 {
        self.turn.chip_hp(side, slot).unwrap_or_default()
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
                Entry::Field(hp, result) => TrialRow {
                    label: format!("场地前 {} / {}", hp[0], hp[1]).into(),
                    word: "→".into(),
                    mode: STAGES[usize::from(before.stage().unwrap())].into(),
                    value: format!("{} / {}", result[0], result[1]).into(),
                },
                Entry::Word(pair, word) => TrialRow {
                    label: format!("第 {pair} 对  ·  同速").into(),
                    word: format!("{word:04X}").into(),
                    mode: "手动".into(),
                    value: "—".into(),
                },
                Entry::Action(a, mode, hp) => TrialRow {
                    label: label(s, a).into(),
                    word: before
                        .word()
                        .map_or_else(|| "—".into(), |w| format!("{w:04X}").into()),
                    mode: mode.into(),
                    value: format!("{} / {}", hp[0], hp[1]).into(),
                },
            })
            .collect();
        let mut data = TrialData {
            stage: self.turn.stage().map_or(-1, i32::from),
            left_hp: left.into(),
            right_hp: right.into(),
            history: ModelRc::new(VecModel::from(rows)),
            ..Default::default()
        };
        let (title, hint) = match self.turn.status() {
            Status::Ready(a) => {
                data.ready = true;
                data.verified = self.turn.can_confirm_hit(a.chip);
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
            Status::Complete if self.turn.has_unresolved_barrier() => (
                "三对结束  ·  护罩状态待验证".into(),
                "尚未确认护罩如何影响回合末结算",
            ),
            Status::Complete if matches!(data.stage, 1 | 3 | 6) => {
                data.field_phase = true;
                (
                    "三对结束  ·  场地结算".into(),
                    "填写领航员行动后 HP（我方 / 对手），沿用当前芯片 HP",
                )
            }
            Status::FieldSettled => {
                let hint = match data.stage {
                    1 => "火属性免疫，其余领航员受到岩浆伤害",
                    3 => "木属性领航员回复 50 HP，最多至初始上限",
                    6 => "双方领航员受毒地影响，选中芯片各扣 20 HP",
                    _ => "场地未改变 HP",
                };
                ("场地已结算".into(), hint)
            }
            Status::Complete => ("三对芯片已检查完毕".into(), "空槽和不可用芯片已跳过"),
        };
        data.title = title.into();
        if let Some(p) = self.turn.predict() {
            data.predictable = true;
            data.hint = prediction_hint(&p).into();
        } else {
            data.hint = hint.into();
        }
        data
    }
}
