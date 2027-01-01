//! Pages shown by the battle presentation layer between simulation events.
use super::*;
use saito_gp_battle::Decision;

/// A89J/A89E state 12 and 14. The automatic prompt lasts ten frames
/// starting on the frame after the last line. A is independent of B.
pub(super) const AUTO_PROMPT_TICKS: u8 = 10;
const GLYPH_TICKS: u8 = 5;

#[derive(Clone, Copy, Default)]
pub(super) struct Readout {
    // Count script cells, including line breaks but excluding color codes.
    elapsed: u32,
    cells: usize,
    visible: usize,
    delay: u8,
    filled: bool,
    prompt_ticks: u8,
    skip: bool,
}

impl Readout {
    fn advance(&mut self, message: &str, auto: bool, jp: bool) {
        self.elapsed = self.elapsed.saturating_add(1);
        if self.filled {
            self.prompt_ticks = self.prompt_ticks.saturating_add(1);
            return;
        }
        if self.skip {
            self.filled = true;
            return;
        }
        if !auto && self.delay > 0 {
            self.delay -= 1;
            return;
        }

        // Count the same cells as draw_native_text, but pass the renderer a
        // limit in visible Unicode characters for both native and local text.
        let mut chars = message
            .chars()
            .filter(|c| !matches!(c, '\x01'..='\x03'))
            .peekable();
        let mut visible = 0;
        let mut cells = 0;
        while let Some(c) = chars.next() {
            cells += 1;
            if c != '\n' {
                visible += 1;
                if jp && c == 'V' && matches!(chars.peek(), Some('2'..='5')) {
                    chars.next();
                    visible += 1;
                }
            }
            if cells <= self.cells {
                continue;
            }
            if !auto || c == '\n' {
                self.cells = cells;
                self.visible = visible;
                self.delay = if auto { 0 } else { GLYPH_TICKS - 1 };
                return;
            }
        }
        self.filled = true;
    }
}

/// The page clock can reach its last prompt frame before a long line
/// finishes. Only the dialogue clock keeps advancing at that point.
#[derive(Clone, Copy)]
pub(super) struct Page {
    pub(super) tick: u32,
    first: u32,
    end: u32,
}

impl Page {
    pub(super) fn card(tick: u32, first: u32) -> Self {
        Self {
            tick,
            first,
            end: first + CARD_TAIL - CARD_CLOSE_TICKS,
        }
    }

    pub(super) fn next_card_frame(mut self) -> Option<Self> {
        self.tick += 1;
        (self.tick < self.end + CARD_CLOSE_TICKS).then_some(self)
    }

    fn active(&self) -> bool {
        (self.first..self.end).contains(&self.tick)
    }
}

#[derive(Clone, Copy)]
pub(super) struct ProgPage {
    elapsed: u32,
    greeting: bool,
}

impl ProgPage {
    pub(super) fn slide_y(self) -> i32 {
        let left = CALLOUT_TICKS - self.elapsed;
        if self.elapsed < 8 {
            (8 - self.elapsed) as i32 * 8
        } else if left <= 9 {
            (11 - left) as i32 * 8
        } else {
            0
        }
    }
}

pub(super) fn acting_navi(action: Action) -> Option<Side> {
    match action {
        Action::Program(a, _) => Some(a.side),
        Action::SlotAttack { side, .. } | Action::Navi { side, .. } => Some(side),
        _ => None,
    }
}

impl GpSession {
    /// B changes presentation only.
    pub fn auto_confirm(&self) -> bool {
        self.auto_confirm
    }

    pub fn set_auto_confirm(&mut self, enabled: bool) {
        if enabled != self.auto_confirm && self.route_prompt() && !self.hold_route() {
            self.dismiss_page = enabled;
        }
        self.auto_confirm = enabled;
    }

    fn page(&self) -> Option<Page> {
        let page = |tick, first, end| Some(Page { tick, first, end });
        if let Some(prog) = self.prog_page() {
            return page(prog.elapsed, 11, CALLOUT_TICKS - 13);
        }
        if let Some(actor) = self.actor_page {
            return Some(actor);
        }
        if self.announcing() {
            return Some(Page::card(
                self.card_tick,
                self.announcement_ticks - CARD_TAIL,
            ));
        }
        if let Some((beat, local)) = self.active_report_beat() {
            let end = match beat {
                ReportBeat::GuardBroken { .. } if local < GUARD_STATIC_TICK => GUARD_STATIC_TICK,
                ReportBeat::Reply(_) | ReportBeat::NaviDamage { .. } => {
                    beat.duration() - CARD_CLOSE_TICKS
                }
                _ => beat.duration(),
            };
            return page(local, beat.text_start(local), end);
        }
        let t = self.phase_tick;
        match self.phase {
            RunPhase::PlayingStep => match self.current_event?.action {
                action if hole_blocked_actor(action).is_some() => {
                    Some(Page::card(t.checked_sub(HOLE_REPLY_START)?, SAME_CARD))
                }
                Action::SlotIn { .. } => {
                    let slot = self.slot_in()?;
                    if t < slot.cue_tick() {
                        page(t, 24, slot.cue_tick() - 13)
                    } else if t >= slot.report() {
                        page(t, slot.report() + OPEN_CARD, self.step_duration - CARD_CLOSE_TICKS)
                    } else {
                        None
                    }
                }
                Action::Field if !self.report_beats.is_empty() => {
                    page(t, self.contact_tick, self.report_start_tick)
                }
                _ => None,
            },
            RunPhase::Finished(Stop::Decided(d)) if t < result_tick(d.reason) => {
                page(t.checked_sub(70)? % JUDGE_PAGE_TICKS, 11, JUDGE_PAGE_TICKS)
            }
            RunPhase::Finished(Stop::KnockedOut(_)) => Some(Page::card(t, SAME_CARD)),
            RunPhase::Finished(stop) => {
                let first = match stop {
                    Stop::Decided(d) => result_tick(d.reason) + 14,
                    _ => DIALOG_SLIDE_TICKS,
                };
                page(t, first, outro_duration(stop))
            }
            _ => None,
        }
    }

    pub(super) fn route_prompt(&self) -> bool {
        self.selection_tick().is_some_and(|t| (DECK_READY_TICK..DECK_CLOSE_TICK).contains(&t))
    }

    // Field narration shares the deletion clock. A may reveal its text early,
    // but must not jump over the burst and vanish cue or the final banner.
    fn unskippable_animation(&self) -> bool {
        if self.phase == RunPhase::PlayingStep
            && self.current_event.is_some_and(|ev| ev.action == Action::Field && ev.after.health.navis.contains(&0))
        {
            return self.phase_tick < self.contact_tick + KO_VANISH;
        }
        matches!(self.phase, RunPhase::Finished(stop)
            if self.phase_tick + 1 < outro_duration(stop)
            && !matches!(stop, Stop::Decided(d) if self.phase_tick < result_tick(d.reason))
            && !matches!(stop, Stop::KnockedOut(_) if self.phase_tick < KO_LOGOUT_START))
    }

    pub fn waiting_for_confirm(&self) -> bool {
        !self.dismiss_page && ((!self.auto_confirm && (self.route_prompt() || self.prompt_visible()))
            || (self.route_prompt() && self.hold_route()))
    }

    pub(super) fn hold_page(&self) -> bool {
        if self.dismiss_page {
            return false;
        }
        if self.route_prompt() {
            return !self.auto_confirm || self.hold_route();
        }
        self.page().is_some_and(|page| {
            page.tick + 1 == page.end
                && (!self.auto_confirm || self.readout.prompt_ticks < AUTO_PROMPT_TICKS)
        })
    }

    /// A during printing reveals the rest on the next tick. Only another
    /// press at the prompt can dismiss the page. Never queue input across pages.
    pub fn confirm(&mut self) {
        if self.auto_confirm || self.dismiss_page {
            return;
        }
        if self.route_prompt() {
            self.dismiss_page = true;
            return;
        }
        let Some(page) = self.page().filter(Page::active) else {
            return;
        };
        if self.readout.prompt_ticks == 0 {
            self.readout.skip = true;
            return;
        }
        if self.unskippable_animation() {
            return;
        }
        let remaining = page.end - 1 - page.tick;
        if let Some(actor) = &mut self.actor_page {
            actor.tick += remaining;
        } else if self.announcing() {
            self.card_tick += remaining;
        } else {
            self.phase_tick += remaining;
            self.card_tick += remaining;
        }
        self.dismiss_page = true;
    }

    pub(super) fn current_dialog(&self) -> (Portrait, String) {
        let shown = self.shown_state();
        if let Some(prog) = self.prog_page() {
            (Portrait::MrProg, self.prog_line(prog, shown.turn))
        } else if self.actor_page.is_some() {
            self.actor_line()
        } else {
            let pending =
                self.phase == RunPhase::PlayingStep && self.phase_tick < self.contact_tick;
            self.format_dialog(pending, &shown)
        }
    }

    pub(super) fn update_readout(&mut self) {
        if !self.page().is_some_and(|p| p.active()) {
            self.readout = Readout::default();
            return;
        }
        let line = if self.readout.filled {
            String::new()
        } else {
            let (portrait, message) = self.current_dialog();
            self.last_card = match portrait {
                Portrait::Card { side, chip_id, .. } => Some((side, chip_id)),
                _ => None,
            };
            message
        };
        self.readout.advance(
            &line,
            self.auto_confirm,
            self.lang == Lang::Native && self.region == Region::Japan,
        );
    }

    pub(super) fn text_reveal(&self, message: &str) -> Option<usize> {
        if let Some(prog) = self.prog_page()
            && CALLOUT_TICKS - prog.elapsed <= 9
        {
            return Some(0);
        }
        if let Some(page) = self.page() {
            if page.tick < page.first {
                return Some(0);
            }
            if page.active() && !self.readout.filled {
                return Some(self.readout.visible);
            }
        }
        if self.settled_seek || message.is_empty() {
            None
        } else {
            Some(visible_chars(message))
        }
    }

    pub(super) fn prog_speaking(&self) -> bool {
        self.readout.elapsed >= 2 && !self.readout.filled && (self.readout.elapsed - 2) % 10 < 5
    }

    pub(super) fn prompt_visible(&self) -> bool {
        self.readout.prompt_ticks > 0
            && !self.unskippable_animation()
            && (!self.auto_confirm || self.readout.prompt_ticks <= AUTO_PROMPT_TICKS)
    }

    pub(super) fn prog_page(&self) -> Option<ProgPage> {
        let greeting = self.phase == RunPhase::Opening && self.phase_tick < FIRST_SELECTION;
        let elapsed = if greeting {
            self.phase_tick.checked_sub(OPENING_BANNER_TICKS)?
        } else {
            self.selection_tick()?.checked_sub(TURN_PAGE_START)?
        };
        (2..CALLOUT_TICKS - 3)
            .contains(&elapsed)
            .then_some(ProgPage { elapsed, greeting })
    }

    pub(super) fn prog_line(&self, page: ProgPage, turn: u32) -> String {
        if page.greeting {
            return match (self.lang, self.region) {
                (Lang::ZhHans, _) => "战斗开始！",
                (Lang::Native, Region::Japan) => "バトルスタート!",
                (Lang::Native, Region::Us) => "Begin battle!",
            }
            .into();
        }
        match (self.lang, self.region) {
            (Lang::ZhHans, _) => format!("第{turn}回合，开始！"),
            (Lang::Native, Region::Japan) => format!("{turn}ターン!! ファイト!"),
            (Lang::Native, Region::Us) => format!("Turn {turn}!! Fight!"),
        }
    }

    pub(super) fn navi_card(&self, side: Side) -> Portrait {
        let chip_id = self.decks[side as usize].slots()[0];
        Portrait::Card {
            side,
            chip_id,
            hp: self.displayed_hp[side as usize],
            max_hp: self.catalog.get(chip_id).map_or(500, |c| c.hp),
            fx: CardFx::Normal,
        }
    }

    pub(super) fn navi_name(&self, side: Side) -> String {
        self.colored_name(side, self.decks[side as usize].slots()[0])
    }

    pub(super) fn actor_line(&self) -> (Portrait, String) {
        let side = self
            .current_event
            .and_then(|ev| acting_navi(ev.action))
            .expect("actor page");
        let name = self.navi_name(side);
        let text = match (self.lang, self.region) {
            (Lang::ZhHans, _) => format!("{name}的行动！"),
            (Lang::Native, Region::Japan) => format!("{name}のアクション!"),
            (Lang::Native, Region::Us) => format!("{name}'s\naction!"),
        };
        (self.navi_card(side), text)
    }

    pub(super) fn move_name(&self, side: Side) -> String {
        let id = self.decks[side as usize].slots()[0];
        let name = self.catalog.get(id).and_then(|navi| match self.lang {
            Lang::Native => navi.attack_name.as_deref(),
            Lang::ZhHans => navi.zh_hans()?.action.as_deref()?.split_whitespace().next(),
        });
        let tag = if side == Side::Left { '\x03' } else { '\x01' };
        match name {
            Some(label) => format!("{tag}{label}\x02"),
            None => self.navi_name(side),
        }
    }

    pub(super) fn program_line(&self, side: Side, chip: u8, impact: Impact) -> String {
        let n = self.navi_name(side);
        let c = self.colored_name(side, chip);
        if impact == Impact::Paralyzed {
            return self.stunned_line(side);
        }
        if impact == Impact::Blocked && self.phase_tick >= HOLE_REPLY_START {
            return match (self.lang, self.region) {
                (Lang::ZhHans, _) => format!("{c}被空洞阻挡，\n无法接近对手！"),
                (Lang::Native, Region::Japan) => {
                    format!("しかし{c}は\nあなパネルに はばまれて\nあいてに ちかづくことができない!")
                }
                (Lang::Native, Region::Us) => format!("{c} can't\nreach the enemy\nacross the holes!"),
            };
        }
        let message = self
            .catalog
            .get(chip)
            .and_then(|c| c.launch_message)
            .unwrap_or(0x19);
        match (self.lang, self.region, message) {
            (Lang::ZhHans, _, 0x23) => format!("{n} 发射了\n{c}！"),
            (Lang::ZhHans, _, 0x24) => format!("{n} 投出了\n{c}！"),
            (Lang::ZhHans, _, 0x25) => format!("{n} 挥动了\n{c}！"),
            (Lang::ZhHans, _, 0x30 | 0x31) => format!("{n} 用{c}\n发动了攻击！"),
            (Lang::ZhHans, _, 0x32) => format!("{n} 设置了\n{c}！"),
            (Lang::ZhHans, _, 0x42) => format!("{n}使用了{c}，\n可以跨越空洞地面！"),
            (Lang::ZhHans, _, _) => format!("{n} 使用了\n{c}！"),
            (Lang::Native, Region::Japan, 0x23) => format!("{n}は\n{c}を発射した!"),
            (Lang::Native, Region::Us, 0x23) => format!("{n} fired\n{c}!"),
            (Lang::Native, Region::Japan, 0x24) => format!("{n}は\n{c}をなげた!"),
            (Lang::Native, Region::Us, 0x24) => format!("{n} threw\n{c}!"),
            (Lang::Native, Region::Japan, 0x25) => format!("{n}は\n{c}できりかかった!"),
            (Lang::Native, Region::Us, 0x25) => format!("{n} sliced\nwith {c}!"),
            (Lang::Native, Region::Japan, 0x30) => format!("{n}は\n{c}で\nなぐりかかった!"),
            (Lang::Native, Region::Us, 0x30) => format!("{n}\npunched with\n{c}!"),
            (Lang::Native, Region::Japan, 0x31) => format!("{n}は\n{c}を\nふりおろした!"),
            (Lang::Native, Region::Us, 0x31) => format!("{n}\nsmashed with\n{c}!"),
            (Lang::Native, Region::Japan, 0x32) => format!("{n}は\n{c}をセットした!"),
            (Lang::Native, Region::Us, 0x32) => format!("{n} set\n{c}!"),
            (Lang::Native, Region::Japan, 0x42) => {
                format!("{n}は\nエアシューズをつかった\nあなパネルの上をいどうできる!")
            }
            (Lang::Native, Region::Us, 0x42) => {
                format!("{n} used\nAirShoes to fly over\nthe hole panel!")
            }
            (Lang::Native, Region::Japan, _) => format!("{n}が\n{c}を つかった!"),
            (Lang::Native, Region::Us, _) => format!("{n} used\n{c} chip!"),
        }
    }

    pub(super) fn stunned_line(&self, side: Side) -> String {
        let n = self.navi_name(side);
        match (self.lang, self.region) {
            (Lang::ZhHans, _) => format!("{n}麻痹了，\n无法行动！"),
            (Lang::Native, Region::Japan) => format!("{n}は\nシビれて うごけない!"),
            (Lang::Native, Region::Us) => format!("{n} stunned\nand can't move!"),
        }
    }

    pub(super) fn decision_line(&self, decision: Decision, page: u32) -> (Portrait, String) {
        let [left, right] = [Side::Left, Side::Right].map(|side| self.navi_name(side));
        let zh = self.lang == Lang::ZhHans;
        let jp = self.region == Region::Japan;
        let line = match page {
            0 => match (zh, jp) {
                (true, _) => "战斗结束！\n正在分析数据……",
                (_, true) => "バトル シュウリョウ!\nデータハンテイヲ シマス",
                _ => "Battle complete!\nAnalyzing data...",
            }
            .into(),
            1 => {
                let [l, r] = match decision.reason {
                    DecisionReason::Destroyed(counts) => counts,
                    _ => self
                        .battle
                        .state()
                        .destroyed
                        .map(|slots| slots[1..].iter().filter(|&&v| v).count() as u8),
                };
                match (zh, jp) {
                    (true, _) => format!("被删除的战斗芯片\n{left} {l} 枚\n{right} {r} 枚"),
                    (_, true) => {
                        format!("デリートサレタ バトルチップ\n{left}ガ{l}マイ\n{right}ガ{r}マイ")
                    }
                    _ => format!("Deleted chips:\n{left}: {l}\n{right}: {r}"),
                }
            }
            2 => {
                let [l, r] = match decision.reason {
                    DecisionReason::HpLost(losses) => losses,
                    _ => [0, 1].map(|i| {
                        self.catalog.get(self.decks[i].slots()[0]).map_or(0, |n| {
                            n.hp.saturating_sub(self.battle.state().health.navis[i])
                        })
                    }),
                };
                match (zh, jp) {
                    (true, _) => format!("领航员受到的伤害\n{left} {l}\n{right} {r}"),
                    (_, true) => format!("ナビノ ダメージリョウハ\n{left}ガ{l}\n{right}ガ{r}"),
                    _ => format!("Damage taken:\n{left}: {l}\n{right}: {r}"),
                }
            }
            3 if decision.reason == DecisionReason::Lottery => match (zh, jp) {
                (true, _) => "双方平手！\n抽签决定胜负！",
                (_, true) => "データハンテイハ ヒキワケ\nチュウセンヲ シマス",
                _ => "It's a draw!\nRandom decision!",
            }
            .into(),
            _ => {
                let n = self.navi_name(decision.winner);
                let result = match (zh, jp) {
                    (true, _) => format!("判定结果\n{n}获胜！"),
                    (_, true) => format!("ハンテイノ ケッカ\n{n}ノ ショウリデス!"),
                    _ => format!("Data analyzed.\n{n} Wins!"),
                };
                return (self.navi_card(decision.winner), result);
            }
        };
        (Portrait::MrProg, line)
    }
}

/// Short result pages that do not have an HP drain or deletion animation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Reply {
    Placed(Side, u8),
    Recovered {
        side: Side,
        amount: u16,
        before_hp: u16,
        after_hp: u16,
        max_hp: u16,
    },
    Evaded(Side, u8),
    Guarded(Side, u8),
    NoDamage(Side, u8),
}

impl GpSession {
    pub(super) fn replies(
        &self,
        ev: Event,
        actor: Side,
        chip: u8,
        impact: Option<Impact>,
    ) -> Vec<ReportBeat> {
        let target = other_side(actor);
        let guard = ev.before.active_defense[target as usize];
        let navi = self.decks[target as usize].slots()[0];
        let mut pages = Vec::new();
        let mut add = |p| pages.push(ReportBeat::Reply(p));
        if matches!(impact, Some(Impact::Barrier | Impact::DefenseSet))
            && ev.after.active_defense[actor as usize] == Some(chip)
        {
            add(Reply::Placed(actor, chip));
        } else if impact == Some(Impact::Recover) {
            let before_hp = ev.before.health.navis[actor as usize];
            let after_hp = ev.after.health.navis[actor as usize];
            let actor_navi = self.decks[actor as usize].slots()[0];
            let max_hp = self.catalog.get(actor_navi).map_or(500, |c| c.hp);
            let recovered = after_hp.saturating_sub(before_hp);
            let amount = self
                .catalog
                .get(chip)
                .map_or(recovered, |c| c.ap.max(recovered));
            add(Reply::Recovered {
                side: actor,
                amount,
                before_hp,
                after_hp,
                max_hp,
            });
        } else if impact == Some(Impact::Miss)
            || matches!(
                ev.action,
                Action::Navi {
                    outcome: NaviOutcome::Miss,
                    ..
                }
            )
        {
            add(Reply::Evaded(target, chip));
            add(Reply::NoDamage(target, navi));
        } else if impact == Some(Impact::Absorbed)
            && let Some(id) = guard
        {
            add(Reply::Guarded(target, id));
            add(Reply::NoDamage(target, id));
        }
        pages
    }

    pub(super) fn reply_line(&self, reply: Reply, local: u32, text_start: u32) -> (Portrait, String) {
        if let Reply::Recovered {
            side,
            amount,
            before_hp,
            after_hp,
            max_hp,
        } = reply
        {
            let navi_id = self.decks[side as usize].slots()[0];
            let (hp, bar_max_hp) = if local < SWAP_CARD {
                (before_hp, max_hp)
            } else if local >= text_start {
                (after_hp, max_hp)
            } else {
                let gained = 1 + (local - SWAP_CARD) / HP_SEGMENT_TICKS;
                let lit = (card_hp_ticks(before_hp, max_hp) + gained).min(24);
                (lit as u16, 24)
            };
            let msg = if local < text_start {
                String::new()
            } else {
                let n = self.navi_name(side);
                match (self.lang, self.region) {
                    (Lang::ZhHans, _) => format!("{n}回复了\n{amount} 点 HP！"),
                    (Lang::Native, Region::Japan) => format!("{n}は\nHPを{amount}かいふく!"),
                    (Lang::Native, Region::Us) => format!("{n}\nrecovered\n{amount} HP!"),
                }
            };
            return (
                Portrait::Card {
                    side,
                    chip_id: navi_id,
                    hp,
                    max_hp: bar_max_hp,
                    fx: CardFx::Normal,
                },
                msg,
            );
        }
        let (side, id) = match reply {
            Reply::Placed(s, _) | Reply::Evaded(s, _) => {
                (s, self.decks[s as usize].slots()[0])
            }
            Reply::Recovered { side, .. } => (side, self.decks[side as usize].slots()[0]),
            Reply::Guarded(s, id) | Reply::NoDamage(s, id) => (s, id),
        };
        let n = self.navi_name(side);
        let lang = (self.lang, self.region);
        let line = match reply {
            Reply::Placed(_, chip) => {
                let c = self.colored_name(side, chip);
                match lang {
                    (Lang::ZhHans, _) => format!("{c}装入了\n{n}的防御槽！"),
                    (Lang::Native, Region::Japan) => {
                        format!("{n}の\nガードボックスに\n{c}がチップイン!!")
                    }
                    (Lang::Native, Region::Us) => format!("{c} chip\nplaced in\n{n}'s box!!"),
                }
            }
            Reply::Recovered { .. } => unreachable!(),
            Reply::Evaded(_, chip) => {
                let attacker = other_side(side);
                let c = if chip >= 200 {
                    self.move_name(attacker)
                } else {
                    self.colored_name(attacker, chip)
                };
                match lang {
                    (Lang::ZhHans, _) => format!("{n}躲开了\n{c}！"),
                    (Lang::Native, Region::Japan) => format!("{n}は\n{c}をかわした!"),
                    (Lang::Native, Region::Us) => format!("{n} parried\n{c}!"),
                }
            }
            Reply::Guarded(_, chip) => {
                let c = self.colored_name(side, chip);
                match lang {
                    (Lang::ZhHans, _) => format!("{n}用\n{c}完全挡住了\n攻击！"),
                    (Lang::Native, Region::Japan) => {
                        format!("しかし {n}は\n{c}で\n攻撃をかんぜんにガード!")
                    }
                    (Lang::Native, Region::Us) => format!("But {n}\ntotally blocked\nwith {c}!"),
                }
            }
            Reply::NoDamage(_, chip) => {
                let c = self.colored_name(side, chip);
                match lang {
                    (Lang::ZhHans, _) => format!("{c}没有\n受到伤害！"),
                    (Lang::Native, Region::Japan) => format!("{c}は\nダメージをうけなかった!"),
                    (Lang::Native, Region::Us) => format!("{c} didn't\ntake damage!"),
                }
            }
        };
        let card = if id >= 200 {
            self.navi_card(side)
        } else {
            let max_hp = self.catalog.get(id).map_or(0, |chip| chip.hp);
            let before = self.current_event.expect("guard report").before;
            let i = side as usize;
            let hp = before.paths[i]
                .iter()
                .enumerate()
                .find(|&(j, &slot)| {
                    self.decks[i].slots()[slot] == id && before.health.programs[i][j] > 0
                })
                .map_or(max_hp, |(j, _)| before.health.programs[i][j]);
            Portrait::Card {
                side,
                chip_id: id,
                hp,
                max_hp,
                fx: CardFx::Normal,
            }
        };
        (card, line)
    }
}

impl GpSession {
    // State 13 narrates the field without a portrait, then state 12 reports
    // each side's Navi followed by the chips on its active path.
    pub(super) fn field_reports(&self, ev: Event) -> Vec<ReportBeat> {
        let mut beats = Vec::new();
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            let before_hp = ev.before.health.navis[i];
            let after_hp = ev.after.health.navis[i];
            let slots = self.decks[i].slots();
            if before_hp > after_hp {
                beats.push(ReportBeat::NaviDamage {
                    side,
                    navi_id: slots[0],
                    max_hp: self.catalog.get(slots[0]).map_or(500, |c| c.hp),
                    before_hp,
                    after_hp,
                });
            } else if before_hp < after_hp {
                beats.push(ReportBeat::Reply(Reply::Recovered {
                    side,
                    amount: after_hp - before_hp,
                    before_hp,
                    after_hp,
                    max_hp: self.catalog.get(slots[0]).map_or(500, |c| c.hp),
                }));
            }
            if ev.before.stage != 6 {
                continue;
            }
            for (j, &slot) in ev.before.paths[i].iter().enumerate() {
                let chip_id = slots[slot];
                let before_hp = ev.before.health.programs[i][j];
                let after_hp = ev.after.health.programs[i][j];
                if slot == 0
                    || chip_id == 0
                    || before_hp <= after_hp
                    || ev.before.paths[i][..j].contains(&slot)
                {
                    continue;
                }
                beats.push(ReportBeat::ChipDamage {
                    side,
                    slot,
                    chip_id,
                    max_hp: self.catalog.get(chip_id).map_or(100, |c| c.hp),
                    before_hp,
                    after_hp,
                });
                if after_hp == 0 {
                    beats.push(ReportBeat::ChipDeleted {
                        side,
                        slot,
                        chip_id,
                    });
                }
            }
        }
        beats
    }

    pub(super) fn field_line(&self, stage: u8) -> (Portrait, String) {
        let line = match (stage, self.lang, self.region) {
            (1, Lang::ZhHans, _) => "地面喷出了火焰！",
            (1, _, Region::Japan) => "パネルから 炎がふき出した!",
            (1, _, Region::Us) => "Fire sprayed\nfrom the panel!",
            (3, Lang::ZhHans, _) => "从地面吸收了大地的能量！",
            (3, _, Region::Japan) => "パネルから 大地のエネルギーを\nとりこんだ!",
            (3, _, Region::Us) => "Earth energy rose\nfrom the panel!",
            (6, Lang::ZhHans, _) => "地面冒出了毒气！",
            (6, _, Region::Japan) => "パネルから どくガスがハッセイ!",
            (6, _, Region::Us) => "Poison gas came\nfrom the panel!",
            _ => return (Portrait::None, String::new()),
        };
        (Portrait::Narration, line.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Frame, PixelFont, render_scene};
    use std::{env, fs};

    fn battle(rom: &[u8], chip: u8, stage: u8) -> GpSession {
        let catalog = Catalog::read(rom).unwrap();
        let decks = [200, 239].map(|navi| {
            (0..=9).fold(Deck::default(), |deck, slot| {
                deck.replacing(&catalog, slot, if slot == 0 { navi } else { chip })
                    .unwrap()
            })
        });
        GpSession::new(catalog, decks, 0x3f52, stage, 0, true, Lang::Native).unwrap()
    }

    fn next_prompt(s: &mut GpSession) {
        for _ in 0..500 {
            s.tick();
            if s.waiting_for_confirm() {
                return;
            }
        }
        panic!("no prompt at step {}", s.step_index());
    }

    #[test]
    fn damage_page_waits_for_the_last_hp_segment() {
        for (after_hp, start) in [(470, 27), (440, 30), (420, 33), (380, 39), (0, 93)] {
            let beat = ReportBeat::NaviDamage {
                side: Side::Left,
                navi_id: 200,
                max_hp: 500,
                before_hp: 500,
                after_hp,
            };
            assert_eq!(beat.text_start(0), start);
        }
        // Chip HP drain follows the exact same 3-frame/segment ROM cadence (`A89J 0x0800F74C`).
        for (before_hp, after_hp, max_hp, lost) in [
            (100, 40, 100, 15), // Sword 100 -> 40 HP (24 -> 9 ticks)
            (100, 0, 100, 24),
            (10, 0, 10, 24),    // max_hp < 24 edge case
            (499, 490, 500, 0), // both 23/24 ticks -> no segment lost, no drain ticks
        ] {
            let beat = ReportBeat::ChipDamage {
                side: Side::Left,
                slot: 1,
                chip_id: 23,
                max_hp,
                before_hp,
                after_hp,
            };
            assert_eq!(beat.text_start(0), CHIP_DRAIN_START + lost * HP_SEGMENT_TICKS);
        }
        // Navi HP recovery refills 1 segment every 3 frames with SFX 118 (`A89J 0x0800F8F0`).
        for (before_hp, after_hp, max_hp, gained) in [
            (250, 350, 500, 4), // 12 -> 16 ticks
            (500, 500, 500, 0), // already full -> no refill ticks
        ] {
            let beat = ReportBeat::Reply(Reply::Recovered {
                side: Side::Left,
                amount: 100,
                before_hp,
                after_hp,
                max_hp,
            });
            assert_eq!(beat.text_start(0), SWAP_CARD + gained * HP_SEGMENT_TICKS);
        }
    }

    #[test]
    fn printer_counts_space_break_and_packed_japanese_version_but_not_color() {
        let mut text = Readout::default();
        let line = "\x03A V3\x02\nB";
        for t in 0..=26 {
            text.advance(line, false, true);
            let shown = if text.filled {
                visible_chars(line)
            } else {
                text.visible
            };
            assert_eq!(shown, [1, 2, 4, 4, 5, 5][t / 5]);
            assert_eq!(text.prompt_ticks > 0, t == 26);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn iceman_pages_follow_rom_frames_and_input() {
        for path in std::iter::once(env::var_os("SAITO_EXEGP_ROM").unwrap())
            .chain(env::var_os("SAITO_EXEGP_US_ROM"))
        {
            let rom = fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let catalog = Catalog::read(&rom).unwrap();
            let deck = [0, 1, 3, 4].into_iter().fold(Deck::default(), |d, slot| {
                d.replacing(
                    &catalog,
                    slot,
                    match slot {
                        0 => 208,
                        1 => 154,
                        _ => 19,
                    },
                )
                .unwrap()
            });
            let actor = |lang| {
                let mut s =
                    GpSession::new(catalog.clone(), [deck; 2], 0x3f52, 0, 0, true, lang).unwrap();
                s.advance_next_step();
                assert!(s.actor_page.is_some());
                s
            };
            for lang in [Lang::Native, Lang::ZhHans] {
                let mut s = actor(lang);
                // First actor, chip use, placement, other side, same-side
                // placement followed by another action on the same card.
                let mut pages = Vec::new();
                for _ in 0..900 {
                    if let Some(p) = s.page() {
                        let sc = s.scene(&mut assets);
                        if p.tick == 0 {
                            pages.push((p.first, sc.message.clone(), 0));
                        }
                        let (start, message, age) = pages.last_mut().unwrap();
                        assert_eq!(sc.message, *message);
                        let lines = (*age + 1_u32).saturating_sub(*start) as usize;
                        let expected: usize = message.lines().take(lines).map(visible_chars).sum();
                        assert_eq!(sc.text_reveal, Some(expected), "{message:?} at +{age}");
                        let prompt = *start + message.lines().count() as u32;
                        assert_eq!(sc.show_prompt_arrow, (prompt..prompt + 10).contains(age));
                        *age += 1;
                        if pages.len() == 8 {
                            break;
                        }
                    }
                    s.tick();
                }
                assert_eq!(
                    pages.iter().map(|p| p.0).collect::<Vec<_>>(),
                    [11, 14, 14, 21, 14, 14, 5, 14]
                );
            }

            let us = catalog.region() == Region::Us;
            for press in [None, Some(16), Some(24)] {
                let mut s = actor(Lang::Native);
                s.set_auto_confirm(false);
                let prompt = press.map_or(if us { 92 } else { 72 }, |t| t + 2);
                for t in 0..=prompt + 10 {
                    let sc = s.scene(&mut assets);
                    let total = visible_chars(&sc.message);
                    let mut n = (t as usize + 5).saturating_sub(11) / 5;
                    if us && n > 8 {
                        n -= 1;
                    }
                    if press.is_some_and(|a| t > a) {
                        n = total;
                    }
                    assert_eq!(sc.text_reveal, Some(n.min(total)), "{press:?} at +{t}");
                    assert_eq!(sc.show_prompt_arrow, t >= prompt);
                    assert_eq!(s.waiting_for_confirm(), t >= prompt);
                    if press == Some(t) {
                        s.confirm();
                    }
                    s.tick();
                }
                s.confirm();
                for _ in 0..40 {
                    if s.actor_page.is_none() && s.card_tick == 24 {
                        break;
                    }
                    s.tick();
                }
                assert_eq!(s.scene(&mut assets).text_reveal, Some(3));
                s.confirm();
                s.tick();
                let sc = s.scene(&mut assets);
                assert!(sc.message.contains('\n'));
                assert_eq!(sc.text_reveal, Some(visible_chars(&sc.message)));
                assert!(!sc.in_action && !sc.show_prompt_arrow);
            }

            let mut s = actor(Lang::Native);
            s.set_auto_confirm(false);
            for _ in 0..18 {
                s.tick();
            }
            assert_eq!(s.scene(&mut assets).text_reveal, Some(2));
            s.set_auto_confirm(true);
            s.tick();
            let sc = s.scene(&mut assets);
            assert_eq!(
                sc.text_reveal,
                Some(visible_chars(sc.message.lines().next().unwrap()))
            );
            if us {
                s.tick();
            }
            s.tick();
            s.set_auto_confirm(false);
            for _ in 0..100 {
                s.tick();
            }
            assert!(s.waiting_for_confirm());
            assert_eq!(
                s.scene(&mut assets).text_reveal,
                Some(visible_chars(&sc.message))
            );
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn auto_confirm_follows_the_switch_even_during_an_attack() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let mut font = PixelFont::new();
        let mut frame = Frame::new();
        let mut arrows = |s: &GpSession, red: bool| {
            let scene = s.scene(&mut assets);
            render_scene(&mut assets, &mut font, &scene, &mut frame);
            let mut colored = 0;
            for y in 153..159 {
                for x in 110..130 {
                    let i = 4 * (y * 240 + x);
                    let (r, g) = (frame.rgba[i], frame.rgba[i + 1]);
                    if r.abs_diff(g) > 40 {
                        assert_eq!(r > g, red);
                        colored += 1;
                    }
                }
            }
            assert!(colored > 10);
            scene.in_action
        };
        let mut s = battle(&rom, 1, 0);
        assert!(s.auto_confirm());
        assert!(!arrows(&s, true));
        for _ in 0..800 {
            s.tick();
            if s.step_index() == 1 && !s.announcing() {
                break;
            }
        }
        assert!(arrows(&s, true));
        s.set_auto_confirm(false);
        assert!(arrows(&s, false));
        s.confirm(); // Cannot pre-confirm the damage report during the attack.
        next_prompt(&mut s);
        assert!(matches!(
            s.active_report_beat(),
            Some((ReportBeat::NaviDamage { .. }, _))
        ));
        let before = s.battle().state();
        s.take_cues();
        for _ in 0..180 {
            s.tick();
        }
        assert_eq!(before, s.battle().state());
        assert!(s.take_cues().is_empty());
        arrows(&s, false);
        s.set_auto_confirm(true);
        arrows(&s, true);
        for _ in 0..7 {
            s.tick();
            assert_eq!(s.step_index(), 1);
            assert!(!s.scene(&mut assets).show_prompt_arrow);
        }
        s.tick();
        assert_eq!(s.step_index(), 2);
        assert!(s.recorded_inputs().is_empty());
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn manual_confirm_completes_text_then_accepts_one_page_or_route() {
        for path in std::iter::once(env::var_os("SAITO_EXEGP_ROM").unwrap())
            .chain(env::var_os("SAITO_EXEGP_US_ROM"))
        {
            let rom = fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let mut s = battle(&rom, 1, 0);
            s.set_auto_confirm(false);
            for _ in 0..OPENING_BANNER_TICKS + 11 {
                s.tick();
            }
            assert_eq!(s.scene(&mut assets).text_reveal, Some(1));
            s.confirm();
            s.tick();
            assert_eq!(
                s.scene(&mut assets).text_reveal,
                Some(visible_chars(&s.scene(&mut assets).message))
            );
            assert!(!s.waiting_for_confirm());
            s.tick();
            assert!(s.waiting_for_confirm());
            assert!(s.scene(&mut assets).show_prompt_arrow);
            s.confirm();
            next_prompt(&mut s);
            let deck = s.scene(&mut assets).deck_selection.unwrap();
            assert_eq!((deck.lit_steps, deck.slide_x), (3, 0));
            s.confirm();
            for id in [0, 200, 1, 239] {
                next_prompt(&mut s);
                let sc = s.scene(&mut assets);
                assert!(sc.show_prompt_arrow);
                match sc.portrait {
                    Portrait::MrProg => assert_eq!(id, 0),
                    Portrait::Card { chip_id, .. } => assert_eq!(chip_id, id),
                    _ => panic!("unexpected page"),
                }
                if id == 1 {
                    s.set_lang(Lang::ZhHans);
                    assert!(s.waiting_for_confirm());
                }
                s.confirm();
            }
            assert_eq!(s.step_index(), 1);
            s.seek_to_step(0).unwrap();
            assert!(!s.auto_confirm());
            next_prompt(&mut s);
            assert_eq!(s.scene(&mut assets).message, "战斗开始！");
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn manual_battles_end_with_the_same_result_and_audio_as_auto() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        for (chip, stage) in [(1, 0), (145, 0), (23, 6)] {
            let mut auto = battle(&rom, chip, stage);
            let mut manual = battle(&rom, chip, stage);
            manual.set_auto_confirm(false);
            let mut routes = 0;
            let mut run = |s: &mut GpSession| {
                let mut cues = Vec::new();
                for _ in 0..120_000 {
                    if s.waiting_for_confirm() {
                        let sc = s.scene(&mut assets);
                        if sc.deck_selection.is_some() {
                            routes += 1;
                        } else {
                            assert!(sc.show_prompt_arrow && !sc.message.is_empty());
                        }
                        s.tick();
                        assert!(s.waiting_for_confirm());
                        s.confirm();
                    }
                    s.tick();
                    let step = s.step_index();
                    cues.extend(s.take_cues().into_iter().map(|cue| (step, cue)));
                    if s.outro_done() {
                        return cues;
                    }
                }
                panic!("stalled at step {}", s.step_index());
            };
            assert_eq!(run(&mut auto), run(&mut manual));
            assert_eq!(auto.step_index(), manual.step_index());
            assert_eq!(auto.finished(), manual.finished());
            assert_eq!(auto.battle().state(), manual.battle().state());
            assert_eq!(manual.battle().state().turn, routes);
            assert!(manual.recorded_inputs().is_empty());
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn navi_guard_reports_distinguish_damage_shatter_and_expiry() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let reports = |navi, guard| {
            let decks = [(navi, 0), (239, guard)].map(|(id, chip)| {
                Deck::default()
                    .replacing(&catalog, 0, id)
                    .unwrap()
                    .replacing(&catalog, 1, chip)
                    .unwrap()
            });
            let mut session =
                GpSession::new(catalog.clone(), decks, 0xe2ea, 0, 0, true, Lang::ZhHans).unwrap();
            for _ in 0..3 {
                session.advance_next_step();
            }
            assert!(matches!(
                session.current_event.unwrap().action,
                Action::Navi {
                    side: Side::Left,
                    outcome: NaviOutcome::Absorbed,
                }
            ));
            session.report_beats
        };
        assert!(matches!(
            reports(201, 129).as_slice(),
            [ReportBeat::ChipDamage {
                chip_id: 129,
                before_hp: 250,
                after_hp: 200,
                ..
            }]
        ));
        assert!(matches!(
            reports(217, 131).as_slice(),
            [
                ReportBeat::ChipDamage {
                    chip_id: 131,
                    after_hp: 0,
                    ..
                },
                ReportBeat::ChipDeleted { chip_id: 131, .. },
                ReportBeat::GuardBroken {
                    chip_id: 131,
                    expired: false,
                    ..
                },
            ]
        ));
        assert!(matches!(
            reports(200, 145).as_slice(),
            [
                ReportBeat::Reply(Reply::Guarded(Side::Right, 145)),
                ReportBeat::Reply(Reply::NoDamage(Side::Right, 145)),
                ReportBeat::GuardBroken {
                    chip_id: 145,
                    expired: true,
                    ..
                },
            ]
        ));
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn greeting_actor_launch_and_result_keep_their_own_cards() {
        for path in std::iter::once(env::var_os("SAITO_EXEGP_ROM").unwrap())
            .chain(env::var_os("SAITO_EXEGP_US_ROM"))
        {
            let rom = fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            let catalog = Catalog::read(&rom).unwrap();
            let jp = catalog.region() == Region::Japan;
            for id in exegp_compat::NAVIS {
                assert!(catalog.get(id).unwrap().attack_name.is_some(), "{id}");
            }
            assert_eq!(
                catalog.get(220).unwrap().attack_name.as_deref(),
                Some("R.W.B.")
            );
            let mut messages = [0; 256];
            for id in exegp_compat::PROGRAMS {
                messages[catalog.get(id).unwrap().launch_message.unwrap() as usize] += 1;
            }
            assert_eq!(
                [0x19, 0x23, 0x24, 0x25, 0x30, 0x31, 0x32, 0x42].map(|i| messages[i]),
                [59, 34, 25, 17, 5, 2, 47, 1]
            );
            let decks = [200, 239].map(|id| {
                (0..=9).fold(Deck::default(), |d, slot| {
                    d.replacing(&catalog, slot, if slot == 0 { id } else { 1 })
                        .unwrap()
                })
            });
            let mut session =
                GpSession::new(catalog, decks, 0x3f52, 0, 0, true, Lang::Native).unwrap();
            let mut pages = Vec::new();
            for _ in 0..800 {
                session.tick();
                let sc = session.scene(&mut assets);
                if !sc.show_prompt_arrow
                    || pages.last().is_some_and(|(_, _, text)| *text == sc.message)
                {
                    continue;
                }
                let card = match sc.portrait {
                    Portrait::MrProg => 0,
                    Portrait::Card { chip_id, .. } => chip_id,
                    _ => panic!("unexpected portrait"),
                };
                pages.push((session.step_index(), card, sc.message));
                if pages.len() == 5 {
                    break;
                }
            }
            assert_eq!(
                pages
                    .iter()
                    .map(|(step, id, _)| (*step, *id))
                    .collect::<Vec<_>>(),
                [(0, 0), (0, 0), (1, 200), (1, 1), (1, 239)]
            );
            assert_eq!(
                pages[0].2,
                if jp {
                    "バトルスタート!"
                } else {
                    "Begin battle!"
                }
            );
            assert_eq!(
                pages[2].2,
                if jp {
                    "\x03ロックマン\x02のアクション!"
                } else {
                    "\x03MegaMan\x02's\naction!"
                }
            );
            assert!(pages[3].2.contains(if jp { "発射" } else { "fired" }));
            assert!(pages[4].2.contains("60"));
            session.seek_to_step(1).unwrap();
            assert!(matches!(
                session.scene(&mut assets).portrait,
                Portrait::Card { chip_id: 1, .. }
            ));
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn judgment_only_shows_the_tiebreakers_used_by_the_engine() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let deck = Deck::default().replacing(&catalog, 0, 200).unwrap();
        let mut s = GpSession::new(catalog, [deck; 2], 1, 0, 0, true, Lang::ZhHans).unwrap();
        for (reason, count) in [
            (DecisionReason::Destroyed([1, 2]), 2),
            (DecisionReason::HpLost([100, 200]), 3),
            (DecisionReason::Lottery, 4),
        ] {
            s.phase = RunPhase::Finished(Stop::Decided(Decision {
                winner: Side::Left,
                reason,
            }));
            s.phase_tick = 0;
            let mut prompts = Vec::new();
            while !s.outro_done() {
                s.tick();
                let sc = s.scene(&mut assets);
                if sc.portrait == Portrait::MrProg && prompts.last() != Some(&sc.message) {
                    prompts.push(sc.message);
                }
            }
            assert_eq!(prompts.len(), count);
            assert_eq!(prompts.iter().any(|l| l.contains("抽签")), count == 4);
            let result = s.scene(&mut assets);
            assert!(matches!(
                result.portrait,
                Portrait::Card {
                    side: Side::Left,
                    ..
                }
            ));
            assert!(result.message.contains("获胜"));
        }
    }
}
