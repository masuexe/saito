//! Project a bounded battle into display frames. Playback and seeking
//! only select a frame, so they cannot consume RNG or advance the draft.
mod audio;
mod motion;
use super::{
    Editor, Fighter, PreviewData, PreviewFrame, PreviewOp, Session,
    inspector::{load_opponent, slot_row, trial::STAGES},
};
use saito_gp_battle::{
    Action, Battle, DecisionReason, Deck, Error, Event, Impact, NaviOutcome, PredictionError, Side,
    SlotOutcome, Socket, Stop, poison_decks,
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

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    Custom,
    Poison,
    Ko(u16),
}

#[derive(Clone)]
struct Setup {
    scenario: Scenario,
    presses: Vec<(usize, Side, Socket)>,
    rival: Option<(Deck, String)>,
    seed: u16,
    stage: u8,
    pvp: bool,
    audio_available: bool,
    audio_on: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            scenario: Scenario::Custom,
            presses: Vec::new(),
            rival: None,
            seed: 0xe2ea,
            stage: 0,
            pvp: false,
            audio_available: false,
            audio_on: false,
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
        Stop::Decided(decision) => format!("第 10 回合结束，判定{}获胜", team(decision.winner)),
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
        Stop::SlotIn { chip } => {
            format!("已停在对手 Slot-In 前，{}效果待验证", s.cards[&chip].name)
        }
        Stop::RequiresAdvance => "请按完整事件推进".into(),
        Stop::KnockedOut(side) => format!("KO  ·  {} HP 归零", team(side)),
    }
}

fn frame(s: &Session, battle: &Battle, last: Option<Event>, pvp: bool) -> PreviewFrame {
    let state = battle.state();
    let action = last.map(|e| e.action);
    let actor = match action {
        Some(Action::Program(a, _)) => Some(a.side),
        Some(Action::Navi { side, .. }) => Some(side),
        Some(Action::SlotAttack { side, .. }) => Some(side),
        Some(Action::Defense { side, .. }) => Some(side),
        _ => None,
    };
    // Fall back as a pair so the two sides always use the same visual scale.
    let ids = battle.decks().map(|deck| deck.slots()[0]);
    let navi_rcs = match ids.map(|id| s.navi(id)) {
        [Some(left), Some(right)] => Some([left, right]),
        _ => None,
    };
    let navis = navi_rcs
        .as_ref()
        .map(|[left, right]| [left.as_ref(), right.as_ref()]);
    let motion = navis
        .map(|n| motion::Motion::new(action, n, ids))
        .unwrap_or_default();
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
        let track = &motion.tracks[i];
        let poses = navis
            .map(|n| {
                let images: Vec<_> = track
                    .tokens
                    .iter()
                    .map(|&token| n[i].pose(token, i))
                    .collect();
                ModelRc::new(VecModel::from(images))
            })
            .unwrap_or_default();
        let (effect, start, end) = track
            .flash
            .map(|(effect, start, end)| (s.effects.image(effect, i), start as i32, end as i32))
            .unwrap_or_default();
        let defense = state.active_defense[i]
            .and_then(|chip| s.cards.get(&chip))
            .map(|card| card.name.clone())
            .unwrap_or_default();
        Fighter {
            name: navi.name.clone(),
            art: navi.art.clone(),
            poses,
            effect,
            effect_start: start,
            effect_end: end,
            hp,
            maximum: navi.hp,
            delta: last.map_or(0, |e| hp - i32::from(e.before.health.navis[i])),
            acting: actor == Some(side),
            barrier: state.barriers[i],
            defense,
            paralyzed: state.paralyzed[i],
            slots: ModelRc::new(VecModel::from(rows.to_vec())),
        }
    };
    let ko = state.health.navis.contains(&0);
    let sfx = action
        .and_then(|act| audio::action_sfx(act, ko))
        .map(i32::from)
        .unwrap_or(0);
    let mut view = PreviewFrame {
        turn: state.turn as i32,
        can_r: battle.can_press_side(Side::Left, Socket::R),
        can_l: battle.can_press_side(Side::Left, Socket::L),
        can_right_r: pvp && battle.can_press_side(Side::Right, Socket::R),
        can_right_l: pvp && battle.can_press_side(Side::Right, Socket::L),
        sfx,
        contact: motion.contact as i32,
        left: fighter(Side::Left),
        right: fighter(Side::Right),
        field: STAGES[state.stage as usize].into(),
        floor: s.floors[state.stage as usize].clone(),
        gauge: state
            .gauges
            .map(|[left, right]| format!("Slot-In    我方 {left}    /    对手 {right}").into())
            .unwrap_or_default(),
        word: format!("{:04X}", state.word.unwrap()).into(),
        ..Default::default()
    };
    let mut show_chip = |chip: u8, impact, actor: String| {
        let card = &s.cards[&chip];
        view.art = card.art.clone();
        view.title = card.name.clone();
        view.actor = actor.into();
        view.detail = match impact {
            Impact::Field(dest) => format!("场地切换为{}", STAGES[dest as usize]),
            Impact::FieldFailed => "当前场地无法发动".into(),
            Impact::Blocked => "空洞阻挡了攻击".into(),
            Impact::Barrier => "展开防护罩".into(),
            Impact::DefenseSet => "部署防御/陷阱".into(),
            Impact::DefenseHit { destroyed: true } => "击破对方防御芯片".into(),
            Impact::DefenseHit { destroyed: false } => "命中对方防御芯片".into(),
            Impact::Absorbed => "防护罩挡下了攻击".into(),
            Impact::Countered => "触发对方反击/陷阱".into(),
            Impact::Multi(hits) => format!(
                "{hits} 连击  ·  HP −{}",
                -(view.left.delta + view.right.delta)
            ),
            Impact::Miss => "攻击未命中".into(),
            Impact::BadMed => format!(
                "劣质药品反噬  ·  HP −{}",
                -(view.left.delta + view.right.delta)
            ),
            Impact::Buff { slot: 0, delta } => format!("领航员攻击力 +{delta}"),
            Impact::Buff { slot, delta } => format!("{slot:02} 槽攻击力 +{delta}"),
            Impact::BuffFailed => "无有效强化目标".into(),
            Impact::Gauge { side, delta } if delta >= 0 => {
                format!("{}量表 +{delta}%", team(side))
            }
            Impact::Gauge { side, delta } => format!("{}量表 {delta}%", team(side)),
            Impact::Evasion { side, delta } => format!("{}闪避调整 {:+}", team(side), delta),
            Impact::Wind { blown: true } => "吹散对方防御并调整命中/闪避".into(),
            Impact::Wind { blown: false } => "调整命中与闪避".into(),
            Impact::Deleted { slot: Some(slot) } => format!("直接删除对方 {slot:02} 槽芯片"),
            Impact::Deleted { slot: None } => "删除未命中有效目标".into(),
            Impact::Jealousy { destroyed: 0 } => "对方无可删除的插入芯片".into(),
            Impact::Jealousy { destroyed } => format!("删除对方 {destroyed} 枚插入芯片"),
            Impact::MindControl => "锁定对方下回合选槽路径".into(),
            Impact::Paralyzed => "麻痹无法行动".into(),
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
    };
    match action {
        Some(Action::Program(a, impact)) => show_chip(
            a.chip,
            impact,
            format!("{}  /  {:02}", team(a.side), a.slot),
        ),
        Some(Action::SlotAttack {
            side,
            slot,
            chip,
            impact,
        }) => show_chip(chip, impact, format!("{}  /  {slot:?} 槽", team(side))),
        Some(Action::Defense {
            side,
            slot,
            chip,
            impact,
        }) => show_chip(chip, impact, format!("{}  /  {:02} 触发", team(side), slot)),
        Some(Action::Navi { side, outcome }) => {
            let card = &s.cards[&ids[side as usize]];
            view.actor = format!("{}  /  {}", team(side), card.name).into();
            view.title = if card.id == 200 {
                "蓄力射击".into()
            } else if card.action.is_empty() {
                "普通攻击".into()
            } else {
                card.action.clone()
            };
            view.art = card.art.clone();
            let i = side as usize;
            let delta = [view.left.delta, view.right.delta];
            let damage = -delta[1 - i];
            view.detail = match outcome {
                NaviOutcome::Paralyzed => "麻痹无法行动".into(),
                NaviOutcome::Countered => "触发对方反击/陷阱".into(),
                NaviOutcome::Miss if delta[i] > 0 => {
                    format!("未命中  ·  回复 {} HP", delta[i]).into()
                }
                NaviOutcome::Miss => "攻击未命中".into(),
                NaviOutcome::Absorbed if delta[i] > 0 => {
                    format!("防护罩挡下了攻击  ·  回复 {} HP", delta[i]).into()
                }
                NaviOutcome::Absorbed => "防护罩挡下了攻击".into(),
                NaviOutcome::Hit if delta[i] > 0 => {
                    format!("对方 HP −{damage}  ·  回复 {}", delta[i]).into()
                }
                NaviOutcome::Hit => {
                    let element = ids.map(|id| s.catalog.get(id).unwrap().element);
                    let label = if exegp_compat::battle::hits_weakness(element[i], element[1 - i]) {
                        "属性克制"
                    } else {
                        "命中"
                    };
                    format!("{label}  ·  对方 HP −{damage}").into()
                }
            };
        }
        Some(Action::SlotIn {
            side,
            slot,
            outcome,
        }) => {
            view.actor = format!("{}  /  {slot:?} 槽", team(side)).into();
            view.title = "Slot-In".into();
            view.detail = match outcome {
                SlotOutcome::Insert => format!("插入 {slot:?} 槽芯片"),
                SlotOutcome::Short => "本次未插入攻击".into(),
                SlotOutcome::Unavailable => "槽位已用或失效，未发动攻击".into(),
            }
            .into();
        }
        Some(Action::Field) => {
            view.actor = "回合结束".into();
            view.title = format!("{}结算", view.field).into();
            let barrier = last.is_some_and(|e| e.before.barriers.contains(&true));
            let deltas = [view.left.delta, view.right.delta];
            let hp_text = match deltas {
                [0, 0] => None,
                [l, r] if l == r && l < 0 => Some(format!("双方 HP −{}", -l)),
                [l, r] if l == r && l > 0 => Some(format!("双方回复 {l} HP")),
                [l, r] => {
                    let fmt = |side, d: i32| {
                        if d < 0 {
                            Some(format!("{side} HP −{}", -d))
                        } else if d > 0 {
                            Some(format!("{side}回复 {d} HP"))
                        } else {
                            None
                        }
                    };
                    let parts: Vec<_> = [fmt("我方", l), fmt("对手", r)]
                        .into_iter()
                        .flatten()
                        .collect();
                    Some(parts.join("  ·  "))
                }
            };
            view.detail = match (hp_text, barrier) {
                (Some(text), true) => format!("{text}  ·  防护罩失效"),
                (Some(text), false) => text,
                (None, true) => "防护罩失效".into(),
                (None, false) => "无 HP 变化".into(),
            }
            .into();
        }
        Some(Action::Decision(decision)) => {
            view.actor = "回合结束".into();
            view.title = format!("{}获胜", team(decision.winner)).into();
            view.detail = match decision.reason {
                DecisionReason::Destroyed([left, right]) => {
                    format!("芯片被击破  我方 {left} / 对手 {right}")
                }
                DecisionReason::HpLost([left, right]) => {
                    format!("损失 HP  我方 {left} / 对手 {right}")
                }
                DecisionReason::Lottery => "双方损失相同，抽签决胜".into(),
            }
            .into();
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
        let pvp = self.scenario == Scenario::Custom && self.pvp;
        let (battle, name, seed, stage, right_deck) = match self.scenario {
            Scenario::Ko(seed) => (
                Battle::mirror(&s.catalog, seed),
                "KO 示例",
                seed,
                0,
                Deck::default(),
            ),
            Scenario::Poison => {
                let decks = poison_decks(&s.catalog).map_err(super::reason)?;
                (
                    Battle::new(&s.catalog, decks, 0xe2ea, 0),
                    "毒地示例",
                    0xe2ea,
                    0,
                    decks[1],
                )
            }
            Scenario::Custom => {
                let (other, name) = self
                    .rival
                    .as_ref()
                    .map_or((s.deck, "镜像构筑"), |(d, n)| (*d, n.as_str()));
                let b = if pvp {
                    Battle::preview_pvp(&s.catalog, [s.deck, other], self.seed, self.stage)
                } else {
                    Battle::preview(&s.catalog, [s.deck, other], self.seed, self.stage)
                };
                (b, name, self.seed, self.stage, other)
            }
        };
        let mut battle = battle.map_err(|e| format!("构筑无法预览  {e:?}"))?;
        let mut frames = vec![frame(s, &battle, None, pvp)];
        let mut presses = self.presses.iter().copied().peekable();
        let stop = loop {
            if let Some((_, side, slot)) = presses.next_if(|(at, _, _)| *at == frames.len() - 1) {
                let event = battle.press_side(side, slot).map_err(|err| match err {
                    saito_gp_battle::TurnError::Battle(Error::UnsupportedChip(chip)) => {
                        format!("{}的插入效果待验证", s.cards[&chip].name)
                    }
                    _ => format!("当前无法插入{} {slot:?} 槽", team(side)),
                })?;
                frames.push(frame(s, &battle, Some(event), pvp));
                continue;
            }
            match battle.advance() {
                Ok(e) => frames.push(frame(s, &battle, Some(e), pvp)),
                Err(reason) => break reason,
            }
        };
        if presses.next().is_some() {
            return Err("已超出可插入的步骤".into());
        }
        let empty = frames.len() == 1;
        let opp_navi = battle.decks()[1].slots()[0];
        let bgm = audio::battle_bgm(opp_navi, self.rival.is_some());
        Ok(PreviewData {
            frames: ModelRc::new(VecModel::from(frames)),
            ticks: motion::TICKS as i32,
            has_sockets: self.scenario == Scenario::Custom
                && battle.state().gauges.is_some()
                && s.deck.slots()[exegp_compat::R..].iter().any(|&id| id != 0),
            has_right_sockets: pvp
                && battle.state().gauges.is_some()
                && right_deck.slots()[exegp_compat::R..]
                    .iter()
                    .any(|&id| id != 0),
            pvp,
            manual: !self.presses.is_empty(),
            seed: format!("{seed:04X}").into(),
            field: STAGES[stage as usize].into(),
            opponent: name.into(),
            mirror: self.rival.is_none(),
            demo: self.scenario != Scenario::Custom,
            ko: matches!(self.scenario, Scenario::Ko(_)),
            bgm: i32::from(bgm),
            audio_available: self.audio_available,
            audio_on: self.audio_on,
            stop: stop_label(s, stop, empty).into(),
        })
    }

    fn configure(&mut self, s: &Session, op: PreviewOp, text: &str) -> Result<PreviewData, String> {
        let mut next = self.clone();
        if !matches!(
            op,
            PreviewOp::PressR
                | PreviewOp::PressL
                | PreviewOp::PressRightR
                | PreviewOp::PressRightL
                | PreviewOp::ToggleAudio
        ) {
            next.presses.clear();
        }
        match op {
            PreviewOp::ClearPresses | PreviewOp::ToggleAudio => {}
            PreviewOp::TogglePvp => next.pvp = !self.pvp,
            PreviewOp::PressR
            | PreviewOp::PressL
            | PreviewOp::PressRightR
            | PreviewOp::PressRightL => {
                if self.scenario != Scenario::Custom {
                    return Err("请切换到当前构筑".into());
                }
                let side = if matches!(op, PreviewOp::PressRightR | PreviewOp::PressRightL) {
                    if !self.pvp {
                        return Err("请先开启双人手动模式".into());
                    }
                    Side::Right
                } else {
                    Side::Left
                };
                let slot = if matches!(op, PreviewOp::PressR | PreviewOp::PressRightR) {
                    Socket::R
                } else {
                    Socket::L
                };
                let at = text.parse::<usize>().map_err(|_| "步骤无效")?;
                next.presses.retain(|&(step, _, _)| step < at);
                // If the opposing side just pressed in this exact same window, canonicalize
                // to Left-before-Right (matching A89J 0x08028E1C) so UI click order cannot
                // alter which player receives the earlier RNG roll.
                if let Some(&(prev_at, prev_side, prev_slot)) = next.presses.last()
                    && prev_at + 1 == at
                    && prev_side != side
                    && side == Side::Left
                {
                    next.presses.pop();
                    next.presses.push((prev_at, Side::Left, slot));
                    next.presses.push((at, Side::Right, prev_slot));
                } else {
                    next.presses.push((at, side, slot));
                }
            }
            PreviewOp::Open => {
                next = Self {
                    audio_available: self.audio_available,
                    audio_on: self.audio_on,
                    ..Self::default()
                };
            }
            PreviewOp::Demo => next.scenario = Scenario::Poison,
            PreviewOp::Custom => next.scenario = Scenario::Custom,
            PreviewOp::Ko => next.scenario = Scenario::Ko(0xe2ea),
            PreviewOp::NextSeed => {
                next.scenario = Scenario::Ko(match self.scenario {
                    Scenario::Ko(0xe2ea) => 0x1b7d,
                    Scenario::Ko(0x1b7d) => 0x6a51,
                    _ => 0xe2ea,
                })
            }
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
    let preview_audio = Rc::new(RefCell::new(audio::PreviewAudio::new(&rom)));
    let audio_available = preview_audio.borrow().available();
    ui.set_battle_grid(grid(rom).unwrap_or_default());
    let weak = ui.as_weak();
    let setup = RefCell::new(Setup {
        audio_available,
        ..Setup::default()
    });
    let audio_for_cfg = Rc::clone(&preview_audio);
    ui.on_configure_preview(move |op, text| {
        let ui = weak.unwrap();
        let mut cfg = setup.borrow_mut();
        if op == PreviewOp::ToggleAudio {
            let mut a = audio_for_cfg.borrow_mut();
            let want = !a.enabled();
            cfg.audio_on = a.set_enabled(want);
        } else {
            audio_for_cfg.borrow_mut().stop();
        }
        match cfg.configure(&session.borrow(), op, &text) {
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
    ui.on_preview_audio_tick(move |playing, bgm, sfx| {
        let mut a = preview_audio.borrow_mut();
        if !playing {
            a.stop();
            return;
        }
        if bgm > 0 {
            a.play_bgm(bgm as u16);
        }
        if sfx > 0 {
            a.play_sfx(sfx as u16);
        }
        a.tick();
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
        assert_eq!(empty.frames.row_count(), 38);
        assert_eq!(empty.stop, "KO  ·  对手 HP 归零");
        let end = empty.frames.row_data(37).unwrap();
        assert_eq!((end.turn, end.left.hp, end.right.hp), (10, 50, 0));
        assert_eq!(end.word, "CF83");
        let other_field = Setup {
            stage: 1,
            ..Setup::default()
        }
        .view(&session)
        .unwrap();
        assert_eq!(other_field.frames.row_count(), 27);
        assert_eq!(other_field.stop, "KO  ·  对手 HP 归零");
        assert_eq!(
            other_field.frames.row_data(3).unwrap().detail,
            "双方 HP −50"
        );
        let mirror = empty.frames.row_data(0).unwrap();
        assert_eq!(mirror.left.poses.row_data(0).unwrap().size().width, 96);
        assert_eq!(mirror.right.poses.row_data(0).unwrap().size().width, 96);
        session.place(33);
        let draft = session.deck;
        let undo = session.history.past.clone();
        let custom = setup.configure(&session, PreviewOp::Open, "").unwrap();
        assert!(custom.frames.row_count() > 1);
        assert!(custom.stop.contains("KO") || custom.stop.contains("判定"));
        let sample = setup.configure(&session, PreviewOp::Demo, "").unwrap();
        assert_eq!(sample.frames.row_count(), 18);
        let frame = |i| sample.frames.row_data(i).unwrap();
        assert_eq!(frame(0).left.hp, 500);
        assert_eq!(sample.ticks, 90);
        assert_eq!(frame(1).contact, 8);
        assert_eq!(frame(1).right.poses.row_count(), 90);
        assert_eq!(frame(1).right.effect.size().width, 96);
        assert_eq!(frame(1).left.delta, -30);
        assert!(frame(1).right.acting);
        assert!(frame(1).left.slots.row_data(2).unwrap().selected);
        assert_eq!(frame(2).field, "毒地");
        assert!(frame(3).right.slots.row_data(0).unwrap().destroyed);
        assert_eq!(frame(4).right.delta, 50);
        assert_eq!((frame(5).left.hp, frame(5).right.hp), (470, 400));
        assert_eq!(frame(5).right.slots.row_data(1).unwrap().hp, 20);
        assert_eq!(frame(0).left.poses.row_data(0).unwrap().size().width, 96);
        assert_eq!(frame(0).right.poses.row_data(0).unwrap().size().width, 96);
        assert_eq!(frame(6).left.delta, -30);
        assert_eq!(frame(7).title, "蓄力射击");
        assert_eq!(frame(7).contact, 44);
        assert_eq!(frame(7).left.effect.size().width, 96);
        assert_eq!(frame(7).left.effect_start, 21);
        assert_eq!(frame(7).left.effect_end, 43);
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
        let ko = setup.configure(&session, PreviewOp::Ko, "").unwrap();
        assert_eq!(ko.frames.row_count(), 25);
        let step = |i| ko.frames.row_data(i).unwrap();
        assert!(step(6).right.acting);
        assert_eq!(step(6).title, "蓄力射击");
        assert_eq!(step(6).contact, 44);
        assert_eq!(step(16).title, "Slot-In");
        assert_eq!(step(16).gauge, "Slot-In    我方 65    /    对手 0");
        assert!(step(17).right.acting);
        assert_eq!(step(17).left.delta, -60);
        assert_eq!(step(17).contact, 6);
        assert!(ko.stop.contains("KO"));
        for (seed, count, hp, word) in [
            ("1B7D", 22, 200, "C792"),
            ("6A51", 21, 180, "4FAE"),
            ("E2EA", 25, 10, "E32D"),
        ] {
            let next = setup.configure(&session, PreviewOp::NextSeed, "").unwrap();
            assert_eq!(next.seed, seed);
            assert_eq!(next.frames.row_count(), count);
            let last = next.frames.row_data(count - 1).unwrap();
            assert_eq!((last.left.hp, last.right.hp), (hp, 0));
            assert_eq!(last.word, word);
        }
        assert_eq!(session.deck, draft);
        assert_eq!(session.history.past, undo);
        let custom_back = setup.configure(&session, PreviewOp::Custom, "").unwrap();
        assert!(custom_back.frames.row_count() > 1);
        assert!(custom_back.stop.contains("KO") || custom_back.stop.contains("判定"));
    }

    #[test]
    #[ignore = "local A89J"]
    fn elemental_preview_distinguishes_weakness_from_speed() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = [(0, 208), (1, 1), (3, 7), (6, 19), (7, 23)]
            .into_iter()
            .fold(Deck::default(), |deck, (slot, id)| {
                deck.replacing(&cat, slot, id).unwrap()
            });
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        for (id, detail) in [
            (209, "属性克制  ·  对方 HP −100"),
            (211, "命中  ·  对方 HP −60"),
        ] {
            let setup = Setup {
                rival: Some((
                    deck.replacing(&session.catalog, 0, id).unwrap(),
                    "Navi".into(),
                )),
                ..Setup::default()
            };
            let data = setup.view(&session).unwrap();
            let hit = data.frames.row_data(6).unwrap();
            assert_eq!(hit.title, "冰霜塔 水属性");
            assert_eq!(hit.detail, detail);
            assert!(data.stop.contains("KO"));
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn elecmans_sword_and_navi_attack_scale_differently_against_iceman() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let sword = Deck::default()
            .replacing(&cat, 0, 210)
            .unwrap()
            .replacing(&cat, 1, 36)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), sword, &rom);
        for (id, detail, hp, losses, word) in [
            (208, "属性克制  ·  对方 HP −40", 430, [40, 10, 40], "FAA6"),
            (209, "命中  ·  对方 HP −20", 450, [20, 10, 20], "609E"),
        ] {
            let mut rival = Deck::default().replacing(&session.catalog, 0, id).unwrap();
            for slot in [1, 3, 6, 7] {
                rival = rival.replacing(&session.catalog, slot, 4).unwrap();
            }
            let data = Setup {
                seed: 0xe2ea,
                rival: Some((rival, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let cut = data.frames.row_data(2).unwrap();
            assert_eq!(cut.right.hp, 470);
            assert_eq!(cut.right.slots.row_data(1).unwrap().hp, 10);
            let hit = data.frames.row_data(5).unwrap();
            assert!(hit.left.acting);
            assert_eq!(hit.detail, detail);
            assert_eq!(hit.right.hp, hp);
            assert_eq!(hit.word, word);
            assert!(hit.right.slots.iter().all(|slot| slot.recent));
            assert_eq!(
                hit.right
                    .slots
                    .iter()
                    .map(|slot| slot.loss)
                    .collect::<Vec<_>>(),
                losses
            );
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn inserted_cannon_can_be_blocked_in_the_editor() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = Deck::default().replacing(&cat, exegp_compat::L, 1).unwrap();
        let rival = Deck::default().replacing(&cat, 1, 145).unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        let mut setup = Setup {
            rival: Some((rival, "Navi".into())),
            seed: 0x3f52,
            ..Setup::default()
        };
        let data = setup.configure(&session, PreviewOp::PressL, "1").unwrap();
        let frame = |n| data.frames.row_data(n).unwrap();
        assert!(frame(1).can_l && frame(1).right.barrier);
        assert_eq!(frame(3).detail, "防护罩挡下了攻击");
        assert!(!frame(3).right.barrier);
        assert_eq!((frame(3).right.hp, frame(4).right.hp), (500, 450));
        assert!(data.stop.contains("KO"));
    }

    #[test]
    #[ignore = "local A89J"]
    fn barrier_preview_shows_absorption_miss_and_expiry() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = Deck::default().replacing(&cat, 1, 145).unwrap();
        let rival = Deck::default().replacing(&cat, 0, 239).unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        let mut setup = Setup {
            rival: Some((rival, "Navi".into())),
            seed: 0x000a,
            ..Setup::default()
        };
        let data = setup.view(&session).unwrap();
        let frame = |n| data.frames.row_data(n).unwrap();
        assert_eq!(frame(2).detail, "攻击未命中");
        assert!(frame(2).left.barrier);
        assert_eq!(frame(4).detail, "防护罩失效");
        assert!(!frame(4).left.barrier);
        assert_eq!(frame(5).title, "恢复 SP");
        assert_eq!(frame(7).left.hp, 470);
        assert!(data.stop.contains("KO"));
        setup.seed = 0xe2ea;
        let data = setup.view(&session).unwrap();
        let blocked = data.frames.row_data(2).unwrap();
        assert_eq!(blocked.detail, "防护罩挡下了攻击");
        assert!(!blocked.left.barrier);
        assert_eq!((blocked.left.hp, blocked.left.delta), (500, 0));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn roll_attack_shows_damage_separately_from_healing() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
        for player in [false, true] {
            let (deck, rival) = if player {
                (roll, Deck::default())
            } else {
                (Deck::default(), roll)
            };
            let session = Session::new(cat.clone(), Draft::untitled(), deck, &rom);
            let data = Setup {
                rival: Some((rival, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let hit = data.frames.row_data(2).unwrap();
            assert_eq!(hit.detail, "对方 HP −50  ·  回复 50");
            assert_eq!(hit.left.delta, if player { 50 } else { -50 });
            assert_eq!(hit.right.delta, -hit.left.delta);
            let miss = data.frames.row_data(6).unwrap();
            assert_eq!(miss.detail, "未命中  ·  回复 50 HP");
            assert_eq!(miss.left.delta + miss.right.delta, 50);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn roll_shows_healing_when_barrier_absorbs_the_attack() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
        let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
        let session = Session::new(cat, Draft::untitled(), roll, &rom);
        let data = Setup {
            seed: 0x1a2b,
            rival: Some((shield, "Navi".into())),
            ..Setup::default()
        }
        .view(&session)
        .unwrap();
        let hit = data.frames.row_data(3).unwrap();
        assert_eq!(hit.detail, "防护罩挡下了攻击  ·  回复 50 HP");
        assert_eq!((hit.left.delta, hit.right.delta), (50, 0));
        assert!(!hit.right.barrier);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn roll_sword_miss_leaves_barrier_for_the_healing_attack() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let roll = Deck::default()
            .replacing(&cat, 0, 201)
            .unwrap()
            .replacing(&cat, 1, 37)
            .unwrap();
        let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
        let session = Session::new(cat, Draft::untitled(), roll, &rom);
        for (seed, sword_detail, heal_detail, damage) in [
            (0x0008, "防护罩挡下了攻击", "对方 HP −50  ·  回复 50", 50),
            (0x0352, "攻击未命中", "防护罩挡下了攻击  ·  回复 50 HP", 0),
        ] {
            let data = Setup {
                seed,
                rival: Some((shield, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let sword = data.frames.row_data(2).unwrap();
            assert_eq!(sword.detail, sword_detail);
            assert_eq!(sword.right.barrier, damage == 0);
            let heal = data.frames.row_data(4).unwrap();
            assert_eq!(heal.detail, heal_detail);
            assert_eq!(
                (heal.left.hp, heal.left.delta, heal.right.delta),
                (400, 50, -damage)
            );
            assert!(!heal.right.barrier);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn roll_mirror_shows_each_sides_recovery_after_muramasa() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let mut roll = Deck::default();
        for (slot, id) in [(0, 201), (1, 1), (3, 37)] {
            roll = roll.replacing(&cat, slot, id).unwrap();
        }
        let session = Session::new(cat, Draft::untitled(), roll, &rom);
        let data = Setup::default().view(&session).unwrap();
        assert!(data.mirror);
        let miss = data.frames.row_data(5).unwrap();
        assert_eq!(miss.detail, "未命中  ·  回复 50 HP");
        assert_eq!((miss.left.hp, miss.right.hp), (330, 220));
        let hit = data.frames.row_data(6).unwrap();
        assert_eq!(hit.detail, "对方 HP −50  ·  回复 50");
        assert_eq!((hit.left.delta, hit.right.delta), (-50, 50));
        assert_eq!((hit.left.hp, hit.right.hp), (280, 270));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn blues_hits_one_spent_chip_after_elecman_hits_both() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = |id| {
            Deck::default()
                .replacing(&cat, 0, id)
                .unwrap()
                .replacing(&cat, 1, 145)
                .unwrap()
                .replacing(&cat, 3, 38)
                .unwrap()
        };
        let blues = deck(203);
        let elec = deck(210);
        for (player, rival) in [(blues, elec), (elec, blues)] {
            let session = Session::new(cat.clone(), Draft::untitled(), player, &rom);
            let data = Setup {
                seed: 0xe2ea,
                rival: Some((rival, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            for (step, left_acts, hp, losses) in [
                (5, player == elec, 530, [20, 20, 0]),
                (6, player == blues, 390, [60, 0, 0]),
            ] {
                let frame = data.frames.row_data(step).unwrap();
                assert_eq!(frame.left.acting, left_acts);
                let target = if left_acts { frame.right } else { frame.left };
                assert_eq!(target.hp, hp);
                assert!(!target.barrier);
                assert!(target.slots.iter().take(2).all(|slot| slot.recent));
                assert_eq!(
                    target
                        .slots
                        .iter()
                        .map(|slot| slot.loss)
                        .collect::<Vec<_>>(),
                    losses
                );
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn blues_mirror_distinguishes_a_blocked_hit_from_a_miss() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let mut blues = Deck::default().replacing(&cat, 0, 203).unwrap();
        for slot in [1, 2] {
            blues = blues.replacing(&cat, slot, 145).unwrap();
        }
        let session = Session::new(cat, Draft::untitled(), blues, &rom);
        let data = Setup {
            seed: 0x19f7,
            ..Setup::default()
        }
        .view(&session)
        .unwrap();
        let frame = |step| data.frames.row_data(step).unwrap();
        assert_eq!(frame(3).detail, "防护罩挡下了攻击");
        assert!(!frame(3).left.barrier);
        assert_eq!(frame(4).detail, "攻击未命中");
        assert!(frame(4).right.barrier);
        assert!(!frame(5).right.barrier);
        assert_eq!(frame(5).word, "27E3");
        assert_eq!((frame(5).left.hp, frame(5).right.hp), (550, 550));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn muramasa_decides_whether_normal_navis_barrier_blocks_the_follow_up() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        for (id, hp, target, word, blocked) in [
            (201, 400, 450, "A045", "防护罩挡下了攻击  ·  回复 30 HP"),
            (203, 520, 440, "3DE5", "防护罩挡下了攻击"),
        ] {
            let cat = Catalog::read(&rom).unwrap();
            let deck = |navi, chip| {
                Deck::default()
                    .replacing(&cat, 0, navi)
                    .unwrap()
                    .replacing(&cat, 1, chip)
                    .unwrap()
            };
            let player = deck(id, 37);
            let normal = deck(239, 145);
            let session = Session::new(cat, Draft::untitled(), player, &rom);
            let mut setup = Setup {
                seed: 0x0218,
                rival: Some((normal, "Navi".into())),
                ..Setup::default()
            };
            let data = setup.view(&session).unwrap();
            let sword = data.frames.row_data(2).unwrap();
            assert_eq!(sword.detail, "防护罩挡下了攻击");
            assert!(!sword.right.barrier);
            let hit = data.frames.row_data(4).unwrap();
            assert_eq!(hit.right.hp, target);
            assert_eq!(hit.word, word);

            setup.seed = 0x016b;
            let data = setup.view(&session).unwrap();
            let miss = data.frames.row_data(2).unwrap();
            assert_eq!(miss.detail, "攻击未命中");
            assert!(miss.right.barrier);
            let reply = data.frames.row_data(4).unwrap();
            assert_eq!(reply.detail, blocked);
            assert_eq!((reply.left.hp, reply.right.hp), (hp, 500));
            assert_eq!(reply.word, "4E63");
            assert!(!reply.right.barrier);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn variable_sword_against_normal_navi_can_consume_a_shield_on_roll_99() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let sword = Deck::default().replacing(&cat, 1, 38).unwrap();
        let shield = Deck::default()
            .replacing(&cat, 0, 239)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), sword, &rom);
        // Branch 2 hits through 97. Branch 3 reaches 99 and still rolls accuracy.
        for (seed, detail, guarded, hp, word) in [
            (0x0698, "防护罩挡下了攻击", false, 450, "5C33"),
            (0x0817, "攻击未命中", true, 500, "D34D"),
            (0x0014, "防护罩挡下了攻击", false, 450, "EC22"),
        ] {
            let data = Setup {
                seed,
                rival: Some((shield, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let sword = data.frames.row_data(2).unwrap();
            assert_eq!(sword.detail, detail);
            assert_eq!(sword.right.barrier, guarded);
            let shot = data.frames.row_data(4).unwrap();
            assert_eq!((shot.right.barrier, shot.right.hp), (false, hp));
            assert_eq!(shot.word, word);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn woodman_acts_before_the_charge_shot_after_variable_sword() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let sword = Deck::default().replacing(&cat, 1, 38).unwrap();
        let shield = Deck::default()
            .replacing(&cat, 0, 211)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), sword, &rom);
        for (seed, detail, guarded, word, hp) in [
            (0x05b4, "攻击未命中", true, "3491", 600),
            (0x0014, "防护罩挡下了攻击", false, "766F", 550),
        ] {
            let data = Setup {
                seed,
                rival: Some((shield, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let cut = data.frames.row_data(2).unwrap();
            assert_eq!(cut.detail, detail);
            assert_eq!(cut.right.barrier, guarded);
            assert_eq!(cut.word, word);
            assert!(data.frames.row_data(3).unwrap().right.acting);
            let shot = data.frames.row_data(4).unwrap();
            assert!(shot.left.acting);
            assert_eq!(shot.right.hp, hp);
            assert!(!shot.right.barrier);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn blues_sword_can_spend_rolls_shield_before_his_attack() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let roll = Deck::default()
            .replacing(&cat, 0, 201)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap();
        let blues = Deck::default()
            .replacing(&cat, 0, 203)
            .unwrap()
            .replacing(&cat, 1, 37)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), roll, &rom);
        let mut setup = Setup {
            seed: 0x00de,
            rival: Some((blues, "Navi".into())),
            ..Setup::default()
        };
        let data = setup.view(&session).unwrap();
        let frame = |step| data.frames.row_data(step).unwrap();
        assert_eq!(frame(2).detail, "防护罩挡下了攻击");
        assert!(!frame(2).left.barrier);
        assert_eq!(frame(3).left.hp, 340);
        assert_eq!(frame(4).detail, "未命中  ·  回复 50 HP");
        assert_eq!((frame(4).left.hp, frame(4).right.hp), (390, 550));

        setup.seed = 0x002c;
        let data = setup.view(&session).unwrap();
        let frame = |step| data.frames.row_data(step).unwrap();
        assert_eq!(frame(2).detail, "攻击未命中");
        assert!(frame(2).left.barrier);
        assert_eq!(frame(3).detail, "防护罩挡下了攻击");
        assert!(!frame(3).left.barrier);
        assert_eq!((frame(4).left.hp, frame(4).right.hp), (400, 500));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn variable_sword_and_blues_share_one_opposing_barrier() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let blues = Deck::default()
            .replacing(&cat, 0, 203)
            .unwrap()
            .replacing(&cat, 1, 38)
            .unwrap();
        let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
        let session = Session::new(cat, Draft::untitled(), blues, &rom);
        for (seed, detail, guarded, hp, word) in [
            (0x07a8, "防护罩挡下了攻击", false, 440, "ACAC"),
            (0x0eea, "攻击未命中", true, 500, "ABE8"),
        ] {
            let data = Setup {
                seed,
                rival: Some((shield, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let sword = data.frames.row_data(2).unwrap();
            assert_eq!(sword.detail, detail);
            assert_eq!((sword.right.barrier, sword.right.hp), (guarded, 500));
            let follow = data.frames.row_data(3).unwrap();
            assert_eq!((follow.right.barrier, follow.right.hp), (false, hp));
            assert_eq!(follow.word, word);
            if guarded {
                assert_eq!(follow.detail, "防护罩挡下了攻击");
            }
        }
    }

    #[test]
    #[ignore = "local A89J"]
    fn mixed_opponent_entries_and_attacks_are_separate_preview_steps() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let draft = Deck::default();
        let session = Session::new(cat, Draft::untitled(), draft, &rom);
        for (id, l, step, slot, word, damage) in
            [(210, 0, 27, "R", "B762", 10), (239, 1, 23, "L", "3670", 60)]
        {
            let other = draft
                .replacing(&session.catalog, 0, id)
                .unwrap()
                .replacing(&session.catalog, exegp_compat::R, 16)
                .unwrap()
                .replacing(&session.catalog, exegp_compat::L, l)
                .unwrap();
            let data = Setup {
                rival: Some((other, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let entry = data.frames.row_data(step).unwrap();
            let attack = data.frames.row_data(step + 1).unwrap();
            assert_eq!(entry.title, "Slot-In");
            assert_eq!(entry.detail, format!("插入 {slot} 槽芯片"));
            assert_eq!(entry.word, word);
            assert!(entry.gauge.ends_with("对手 0"));
            assert_eq!(entry.left.delta, 0);
            assert_eq!(attack.actor, entry.actor);
            assert_eq!(attack.left.delta, -damage);
            assert!(attack.gauge.ends_with("对手 5"));
            assert!(!data.has_sockets && !attack.can_r && !attack.can_l);
            assert!(data.stop.contains("KO"));
        }
        assert_eq!(session.deck, draft);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn roll_recovers_after_woodman_and_wins_on_net_hp_lost() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
        let wood = Deck::default().replacing(&cat, 0, 211).unwrap();
        for (player, rival, winner, losses) in [
            (roll, wood, "我方获胜", "损失 HP  我方 150 / 对手 500"),
            (wood, roll, "对手获胜", "损失 HP  我方 500 / 对手 150"),
        ] {
            let session = Session::new(cat.clone(), Draft::untitled(), player, &rom);
            let data = Setup {
                seed: 0xe2ea,
                rival: Some((rival, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let attack = data.frames.row_data(1).unwrap();
            assert_eq!(attack.left.acting, player == wood);
            assert_eq!(attack.detail, "命中  ·  对方 HP −80");
            let reply = data.frames.row_data(2).unwrap();
            assert_eq!(reply.left.acting, player == roll);
            assert_eq!(reply.detail, "对方 HP −50  ·  回复 50");
            assert_eq!(reply.left.delta, if player == roll { 50 } else { -50 });
            let end = data.frames.row_data(data.frames.row_count() - 1).unwrap();
            assert_eq!(end.turn, 10);
            assert_eq!(end.title, winner);
            assert_eq!(end.detail, losses);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn elecman_beats_normal_navi_on_hp_lost_despite_lower_remaining_hp() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let elec = Deck::default().replacing(&cat, 0, 210).unwrap();
        let normal = Deck::default().replacing(&cat, 0, 239).unwrap();
        for (player, rival, hp, winner, losses) in [
            (
                elec,
                normal,
                [270, 300],
                "我方获胜",
                "损失 HP  我方 180 / 对手 200",
            ),
            (
                normal,
                elec,
                [300, 270],
                "对手获胜",
                "损失 HP  我方 200 / 对手 180",
            ),
        ] {
            let session = Session::new(cat.clone(), Draft::untitled(), player, &rom);
            let data = Setup {
                seed: 0xe2ea,
                rival: Some((rival, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            assert!(!data.mirror && !data.has_sockets);
            let first = data.frames.row_data(1).unwrap();
            assert_eq!(first.detail, "命中  ·  对方 HP −20");
            assert_eq!(first.left.acting, player == elec);
            let end = data.frames.row_data(data.frames.row_count() - 1).unwrap();
            assert_eq!((end.turn, [end.left.hp, end.right.hp]), (10, hp));
            assert_eq!(end.word, "02A1");
            assert_eq!(end.title, winner);
            assert_eq!(end.detail, losses);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn empty_elemental_mirrors_display_the_actual_finish() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        for (id, turn, hp, word) in [
            (208, 10, [20, 20], "65F5"),
            (209, 9, [20, 0], "6A7B"),
            (210, 10, [290, 270], "704D"),
            (211, 8, [0, 40], "5771"),
        ] {
            let deck = Deck::default().replacing(&cat, 0, id).unwrap();
            let session = Session::new(cat.clone(), Draft::untitled(), deck, &rom);
            let data = Setup {
                seed: 0xe2ea,
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            assert!(data.mirror && !data.has_sockets);
            let end = data.frames.row_data(data.frames.row_count() - 1).unwrap();
            assert_eq!((end.turn, [end.left.hp, end.right.hp]), (turn, hp));
            assert_eq!(end.word, word);
            match id {
                208 => {
                    assert_eq!(end.title, "对手获胜");
                    assert_eq!(end.detail, "双方损失相同，抽签决胜");
                }
                210 => {
                    assert_eq!(end.title, "我方获胜");
                    assert_eq!(end.detail, "损失 HP  我方 160 / 对手 180");
                }
                _ => assert!(data.stop.contains("KO")),
            }
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn perpetual_barrier_mirror_ends_with_a_lottery() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let shield = Deck::default()
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 2, 145)
            .unwrap();
        for (navi, seed, frames, winner, word) in [
            (200, 0xe2ea, 60, "我方获胜", "664C"),
            (239, 0x000c, 61, "我方获胜", "5D0A"),
            (239, 0x000f, 62, "对手获胜", "AABF"),
        ] {
            let deck = shield.replacing(&cat, 0, navi).unwrap();
            let session = Session::new(cat.clone(), Draft::untitled(), deck, &rom);
            let data = Setup {
                seed,
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            assert_eq!(data.stop, format!("第 10 回合结束，判定{winner}").as_str());
            assert_eq!(data.frames.row_count(), frames);
            if navi == 239 {
                let expiry = data.frames.row_data(frames - 2).unwrap();
                assert_eq!(expiry.detail, "防护罩失效");
                assert!(!expiry.left.barrier && !expiry.right.barrier);
            }
            let last = data.frames.row_data(frames - 1).unwrap();
            assert_eq!((last.turn, last.left.hp, last.right.hp), (10, 500, 500));
            assert_eq!(last.title, winner);
            assert_eq!(last.detail, "双方损失相同，抽签决胜");
            assert_eq!(last.word, word);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn time_up_shows_the_deciding_counts_in_player_order() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let roll = Deck::default().replacing(&cat, 0, 201).unwrap();
        let shield = Deck::default().replacing(&cat, 1, 145).unwrap();
        let extra = roll
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 9, 4)
            .unwrap();
        for (player, rival, seed, title, detail) in [
            (
                extra,
                shield.replacing(&cat, 2, 145).unwrap(),
                1,
                "对手获胜",
                "芯片被击破  我方 1 / 对手 0",
            ),
            (
                roll,
                shield,
                0x3f40,
                "我方获胜",
                "损失 HP  我方 0 / 对手 150",
            ),
        ] {
            let session = Session::new(cat.clone(), Draft::untitled(), player, &rom);
            let data = Setup {
                seed,
                rival: Some((rival, "Navi".into())),
                ..Setup::default()
            }
            .view(&session)
            .unwrap();
            let end = data.frames.row_data(data.frames.row_count() - 1).unwrap();
            assert_eq!(end.title, title);
            assert_eq!(end.detail, detail);
            assert!(!end.can_r && !end.can_l);
            assert_eq!(session.deck, player);
        }
    }

    #[test]
    #[ignore = "local A89J"]
    fn mirror_draft_with_empty_sockets_reaches_ko() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = [(1, 1), (3, 7), (6, 19), (7, 23)]
            .into_iter()
            .fold(Deck::default(), |deck, (slot, id)| {
                deck.replacing(&cat, slot, id).unwrap()
            });
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        let data = Setup::default().view(&session).unwrap();
        assert_eq!(data.frames.row_count(), 29);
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
        assert_eq!(frame(6).title, "蓄力射击");
        assert_eq!(frame(9).turn, 2);
        assert_eq!(frame(23).word, "175C");
        assert_eq!(frame(23).gauge, "Slot-In    我方 75    /    对手 75");
        assert_eq!(frame(24).word, "E8B0");
        assert_eq!(frame(24).gauge, "Slot-In    我方 80    /    对手 80");
        let last = frame(28);
        assert_eq!((last.turn, last.left.hp, last.right.hp), (6, 0, 20));
        assert_eq!(last.word, "4281");
        assert!(data.stop.contains("KO"));

        let mixed = |id| {
            Setup {
                rival: Some((
                    deck.replacing(&session.catalog, 0, id).unwrap(),
                    "Navi".into(),
                )),
                ..Setup::default()
            }
            .view(&session)
            .unwrap()
        };
        let normal = mixed(239);
        assert_eq!(normal.frames.row_data(6).unwrap().detail, "攻击未命中");
        assert_eq!(normal.frames.row_data(21).unwrap().word, "E7FE");
        assert!(normal.stop.contains("KO"));
        let area = mixed(210);
        let hit = area.frames.row_data(6).unwrap();
        assert_eq!(hit.title, "落雷 电属性");
        assert_eq!(hit.left.delta, -20);
        assert!(
            hit.left
                .slots
                .iter()
                .all(|slot| slot.loss == 20 && slot.recent)
        );
        assert_eq!(area.frames.row_data(24).unwrap().right.hp, 0);
        assert_eq!(session.deck, deck);

        let rival = deck
            .replacing(&session.catalog, exegp_compat::R, 16)
            .unwrap();
        let setup = Setup {
            rival: Some((rival, "R".into())),
            ..Setup::default()
        };
        let data = setup.view(&session).unwrap();
        let frame = |n| data.frames.row_data(n).unwrap();
        assert_eq!(frame(22).title, "选槽完成");
        assert_eq!(frame(23).detail, "插入 R 槽芯片");
        assert_eq!(frame(23).gauge, "Slot-In    我方 70    /    对手 0");
        assert_eq!(frame(24).actor, "对手  /  R 槽");
        assert!(frame(24).right.acting);
        assert_eq!(frame(24).left.delta, -10);
        assert_eq!(frame(25).title, "蓄力射击");
        assert_eq!(frame(30).word, "2A3C");
    }

    #[test]
    #[ignore = "local A89J"]
    fn sockets_only_mirror_replays_and_clears_manual_input() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = Deck::default()
            .replacing(&cat, exegp_compat::R, 16)
            .unwrap()
            .replacing(&cat, exegp_compat::L, 1)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        let mut setup = Setup::default();
        let automatic = setup.view(&session).unwrap();
        assert!(automatic.has_sockets && !automatic.manual);
        let gap = automatic.frames.row_data(22).unwrap();
        assert!(gap.can_l && gap.can_r);
        assert_eq!(gap.word, "947D");
        let end = automatic.frames.row_data(36).unwrap();
        assert_eq!((end.left.hp, end.right.hp), (0, 50));
        assert_eq!(end.word, "8E98");

        let manual = setup.configure(&session, PreviewOp::PressL, "22").unwrap();
        let frame = |n| manual.frames.row_data(n).unwrap();
        assert!(manual.manual);
        assert_eq!(frame(23).word, "55AA");
        assert_eq!(frame(24).word, "14D4");
        assert!(frame(25).left.acting && frame(26).right.acting);
        assert_eq!((frame(37).left.hp, frame(37).right.hp), (100, 0));
        assert_eq!(frame(37).word, "A012");

        let early = setup.configure(&session, PreviewOp::PressR, "1").unwrap();
        assert_eq!(setup.presses, [(1, Side::Left, Socket::R)]);
        assert_eq!(early.frames.row_data(2).unwrap().detail, "本次未插入攻击");
        let reply = early.frames.row_data(3).unwrap();
        assert!(reply.can_l && !reply.can_r);
        let sel = early.frames.row_data(5).unwrap();
        assert_eq!(sel.title, "选槽完成");
        assert!(sel.can_l && !sel.can_r);
        let cleared = setup
            .configure(&session, PreviewOp::ClearPresses, "")
            .unwrap();
        assert!(!cleared.manual);
        assert_eq!(cleared.frames.row_count(), automatic.frames.row_count());
        assert_eq!(cleared.frames.row_data(36).unwrap().word, end.word);
        let chained = setup.configure(&session, PreviewOp::PressR, "22").unwrap();
        assert!(!chained.frames.row_data(25).unwrap().can_l);
        assert!(chained.frames.row_data(26).unwrap().can_l);
        let second = setup.configure(&session, PreviewOp::PressL, "26").unwrap();
        assert_eq!(
            setup.presses,
            [(22, Side::Left, Socket::R), (26, Side::Left, Socket::L)]
        );
        let end2 = second
            .frames
            .row_data(second.frames.row_count() - 1)
            .unwrap();
        assert_eq!((end2.left.hp, end2.right.hp), (40, 0));
        assert_eq!(end2.word, "3EE4");
        assert_eq!(session.deck, deck);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn non_megaman_sockets_preview_manual_simultaneous_entry_and_decision() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let ice = Deck::default()
            .replacing(&cat, 0, 208)
            .unwrap()
            .replacing(&cat, exegp_compat::R, 16)
            .unwrap()
            .replacing(&cat, exegp_compat::L, 1)
            .unwrap();
        let session = Session::new(cat, Draft::untitled(), ice, &rom);
        let mut setup = Setup::default();
        let auto = setup.view(&session).unwrap();
        assert!(auto.has_sockets && !auto.manual);
        assert_eq!(auto.stop, "第 10 回合结束，判定我方获胜");
        let last = auto.frames.row_data(auto.frames.row_count() - 1).unwrap();
        assert_eq!((last.left.hp, last.right.hp), (10, 20));
        assert_eq!(last.detail, "芯片被击破  我方 0 / 对手 1");
        let press_step = (0..auto.frames.row_count())
            .find(|&i| {
                auto.frames.row_data(i).unwrap().gauge == "Slot-In    我方 70    /    对手 70"
            })
            .unwrap();
        assert!(auto.frames.row_data(press_step).unwrap().can_l);
        let manual = setup
            .configure(&session, PreviewOp::PressL, &press_step.to_string())
            .unwrap();
        assert!(manual.manual);
        assert_eq!(manual.stop, "KO  ·  对手 HP 归零");
        let ko = manual
            .frames
            .row_data(manual.frames.row_count() - 1)
            .unwrap();
        assert_eq!((ko.left.hp, ko.right.hp), (70, 0));
        assert_eq!(ko.word, "A928");
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn elemental_program_preview_scales_same_element_and_weakness() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let elec = Deck::default()
            .replacing(&cat, 0, 210)
            .unwrap()
            .replacing(&cat, 1, 68)
            .unwrap();
        let ice = [(0, 208), (1, 19), (3, 19), (6, 19), (7, 19)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| {
                d.replacing(&cat, s, id).unwrap()
            });
        let session = Session::new(cat, Draft::untitled(), elec, &rom);
        let data = Setup {
            rival: Some((ice, "IceMan".into())),
            ..Setup::default()
        }
        .view(&session)
        .unwrap();
        let hit = data.frames.row_data(1).unwrap();
        assert!(hit.left.acting);
        assert_eq!(hit.right.hp, 360);
        assert_eq!(hit.right.delta, -140);
        assert_eq!(hit.right.slots.row_data(2).unwrap().loss, 140);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn recovery_and_multihit_preview_in_ordinary_slots_and_sockets() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let left = [(1, 52), (3, 120), (exegp_compat::L, 53)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| {
                d.replacing(&cat, s, id).unwrap()
            });
        let right = [(1, 145), (3, 77)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| {
                d.replacing(&cat, s, id).unwrap()
            });
        let session = Session::new(cat, Draft::untitled(), left, &rom);
        let data = Setup {
            rival: Some((right, "Rival".into())),
            ..Setup::default()
        }
        .view(&session)
        .unwrap();
        // Step 1: right Barrier; step 2: left 52 absorbed; step 3: left 120 recovers 0 at full HP;
        // step 4: right 77 hits for 150 (3 hits).
        assert_eq!(data.frames.row_data(2).unwrap().detail, "防护罩挡下了攻击");
        assert_eq!(data.frames.row_data(3).unwrap().detail, "回复 0 HP");
        assert_eq!(
            data.frames.row_data(4).unwrap().detail,
            "3 连击  ·  HP −150"
        );
        assert_eq!(data.frames.row_data(4).unwrap().left.hp, 350);
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn field_settlement_and_hole_sockets_display_accurately() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        // Lava with FireMan vs MegaMan: one-sided damage ("对手 HP −50").
        let fire = Deck::default().replacing(&cat, 0, 209).unwrap();
        let session = Session::new(cat.clone(), Draft::untitled(), fire, &rom);
        let lava = Setup {
            stage: 1,
            rival: Some((Deck::default(), "MegaMan".into())),
            ..Setup::default()
        }
        .view(&session)
        .unwrap();
        assert_eq!(lava.frames.row_data(3).unwrap().detail, "对手 HP −50");
        // Grass with full-HP WoodMan vs MegaMan + Barriers -> "无 HP 变化" after barriers absorb Navis.
        let wood_bar = Deck::default()
            .replacing(&cat, 0, 211)
            .unwrap()
            .replacing(&cat, 1, 145)
            .unwrap();
        let rock_bar = Deck::default().replacing(&cat, 1, 145).unwrap();
        let session_w = Session::new(cat.clone(), Draft::untitled(), wood_bar, &rom);
        let grass = Setup {
            stage: 3,
            rival: Some((rock_bar, "MegaMan".into())),
            ..Setup::default()
        }
        .view(&session_w)
        .unwrap();
        assert_eq!(grass.frames.row_data(5).unwrap().detail, "无 HP 变化");
        // Poison + unused Barrier -> combined detail.
        let bar_only = Deck::default()
            .replacing(&cat, 1, 145)
            .unwrap()
            .replacing(&cat, 2, 145)
            .unwrap();
        let session_p = Session::new(cat, Draft::untitled(), bar_only, &rom);
        let poison = Setup {
            stage: 6,
            seed: 0x000a,
            ..Setup::default()
        }
        .view(&session_p)
        .unwrap();
        let field_step = (0..poison.frames.row_count())
            .map(|i| poison.frames.row_data(i).unwrap())
            .find(|f| f.title == "毒地结算")
            .unwrap();
        assert!(field_step.detail.contains("双方 HP −20"));
    }

    #[test]
    #[ignore = "local A89J"]
    fn manual_slot_rebuilds_the_suffix_and_can_be_cleared() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let cat = Catalog::read(&rom).unwrap();
        let deck = [
            (1, 1),
            (3, 7),
            (6, 19),
            (7, 23),
            (exegp_compat::R, 4),
            (exegp_compat::L, 9),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (i, id)| {
            d.replacing(&cat, i, id).unwrap()
        });
        let session = Session::new(cat, Draft::untitled(), deck, &rom);
        let mut setup = Setup::default();
        let manual = setup.configure(&session, PreviewOp::PressR, "22").unwrap();
        let frame = |n| manual.frames.row_data(n).unwrap();
        assert!(manual.manual && manual.has_sockets && frame(22).can_r);
        assert_eq!(frame(22).word, "5B07");
        assert_eq!(frame(23).word, "078B");
        assert_eq!(frame(24).word, "9BE9");
        assert!(frame(24).left.acting);
        assert_eq!(frame(24).right.hp, 40);
        assert_eq!(frame(27).word, "544F");
        assert!(setup.configure(&session, PreviewOp::PressL, "23").is_err());
        assert_eq!(setup.presses, [(22, Side::Left, Socket::R)]);
        let rewind = setup.configure(&session, PreviewOp::PressL, "1").unwrap();
        assert_eq!(setup.presses, [(1, Side::Left, Socket::L)]);
        let resumed = rewind.frames.row_data(3).unwrap();
        assert_eq!(resumed.word, "1534");
        assert!(resumed.can_r && !resumed.can_l);
        let cleared = setup
            .configure(&session, PreviewOp::ClearPresses, "")
            .unwrap();
        assert!(!cleared.manual);
        assert_eq!(cleared.frames.row_count(), 31);
        assert_eq!(session.deck, deck);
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
        assert_eq!(view.frames.row_count(), 29);
        assert!(view.stop.contains("KO"));
        let fallback = view.frames.row_data(1).unwrap();
        assert_eq!(fallback.contact, 0);
        assert_eq!(fallback.left.poses.row_count(), 0);
        assert_eq!(fallback.right.poses.row_count(), 0);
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

    #[test]
    #[ignore = "local GP ROM"]
    fn pvp_visuals_and_status_badges_work_end_to_end() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        // BassGS (206) with ZapRing1 (63, paralyze), LifeAura (154, defense), Poison setter (188),
        // and R/L sockets (4, 9).
        let deck = [
            (0, 206),
            (1, 63),
            (3, 154),
            (6, 188),
            (exegp_compat::R, 4),
            (exegp_compat::L, 9),
        ]
        .into_iter()
        .fold(Deck::default(), |d, (slot, id)| {
            d.replacing(&catalog, slot, id).unwrap()
        });
        let session = Session::new(catalog, Draft::untitled(), deck, &rom);
        let mut setup = Setup::default();

        // Toggle PvP on: both sides have sockets, BassGS uses final-battle BGM (14),
        // poses load for non-MegaMan Navis, and dynamic 240x32 floor strips are attached.
        let pvp = setup.configure(&session, PreviewOp::TogglePvp, "").unwrap();
        assert!(pvp.pvp);
        assert!(pvp.has_sockets);
        assert!(pvp.has_right_sockets);
        assert_eq!(pvp.bgm, i32::from(audio::BGM_FINAL_BATTLE));
        let f0 = pvp.frames.row_data(0).unwrap();
        assert_eq!(f0.left.poses.row_count(), motion::TICKS);
        assert_eq!(f0.right.poses.row_count(), motion::TICKS);
        assert_eq!(f0.floor.size().to_tuple(), (240, 32));

        // Verify defense badge, paralysis badge, and dynamic floor transition appear.
        let mut saw_defense = false;
        let mut saw_paralyze = false;
        let mut saw_poison_field = false;
        let mut right_press_step = None;
        for i in 0..pvp.frames.row_count() {
            let fr = pvp.frames.row_data(i).unwrap();
            if !fr.left.defense.is_empty() || !fr.right.defense.is_empty() {
                saw_defense = true;
            }
            if fr.left.paralyzed || fr.right.paralyzed {
                saw_paralyze = true;
            }
            if fr.field == "毒地" {
                saw_poison_field = true;
                assert_eq!(fr.floor.size().to_tuple(), (240, 32));
            }
            if right_press_step.is_none() && fr.can_right_r {
                right_press_step = Some(i);
            }
        }
        assert!(saw_defense, "expected active defense badge");
        assert!(saw_paralyze, "expected paralysis badge");
        assert!(saw_poison_field, "expected Poison stage transition");

        // Trigger a manual P2 (Right) Slot-In R press and verify it succeeds!
        let step = right_press_step.expect("expected P2 R slot-in window in PvP");
        let after_p2 = setup
            .configure(&session, PreviewOp::PressRightR, &step.to_string())
            .unwrap();
        assert!(after_p2.manual);
        let inserted = after_p2.frames.row_data(step + 1).unwrap();
        assert_eq!(inserted.title, "Slot-In");
        assert!(inserted.actor.contains("对手"));

        // P1-2: Clicking P2 then P1 in the same simultaneous window canonicalizes to Left-first,
        // yielding the exact same battle outcome as clicking P1 then P2.
        let r4 = Deck::default()
            .replacing(&session.catalog, exegp_compat::R, 4)
            .unwrap();
        let sim_session = Session::new(session.catalog.clone(), Draft::untitled(), r4, &rom);
        let mut s_lr = Setup::default();
        let view = s_lr
            .configure(&sim_session, PreviewOp::TogglePvp, "")
            .unwrap();
        let win = (0..view.frames.row_count())
            .find(|&i| {
                let f = view.frames.row_data(i).unwrap();
                f.word == "1534" && f.can_r && f.can_right_r
            })
            .expect("simultaneous window at word 1534");
        let mut s_rl = s_lr.clone();
        s_lr.configure(&sim_session, PreviewOp::PressR, &win.to_string())
            .unwrap();
        let out_lr = s_lr
            .configure(&sim_session, PreviewOp::PressRightR, &(win + 1).to_string())
            .unwrap();
        s_rl.configure(&sim_session, PreviewOp::PressRightR, &win.to_string())
            .unwrap();
        let out_rl = s_rl
            .configure(&sim_session, PreviewOp::PressR, &(win + 1).to_string())
            .unwrap();
        assert_eq!(s_lr.presses, s_rl.presses);
        assert_eq!(out_lr.stop, out_rl.stop);
        assert_eq!(out_lr.frames.row_count(), out_rl.frames.row_count());
    }
}
