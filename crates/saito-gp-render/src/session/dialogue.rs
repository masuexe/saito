//! Pages shown by the battle presentation layer between simulation events.
use super::*;
use saito_gp_battle::Decision;

/// State 14 uses the same window before the deck and after every turn banner.
/// The two durations follow the A89J recording with A pressed every 31 ticks.
#[derive(Clone, Copy)]
pub(super) struct ProgPage {
    elapsed: u32,
    duration: u32,
}

impl ProgPage {
    pub(super) fn slide_y(self) -> i32 {
        let left = self.duration - self.elapsed;
        if self.elapsed < 8 {
            (8 - self.elapsed) as i32 * 8
        } else if left <= 9 {
            (11 - left) as i32 * 8
        } else {
            0
        }
    }

    pub(super) fn reveal(self) -> Option<usize> {
        if self.elapsed < 11 || self.duration - self.elapsed <= 9 {
            Some(0)
        } else if self.duration - self.elapsed > 45 {
            Some(1 + (self.elapsed - 11) as usize / 5)
        } else {
            None
        }
    }

    pub(super) fn speaking(self) -> bool {
        self.elapsed >= 12 && self.duration - self.elapsed > 45 && (self.elapsed - 12) % 10 < 5
    }

    pub(super) fn prompt(self) -> bool {
        (14..=44).contains(&(self.duration - self.elapsed))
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
    pub(super) fn prog_page(&self) -> Option<ProgPage> {
        let (elapsed, duration) =
            if self.phase == RunPhase::Opening && self.phase_tick < FIRST_SELECTION {
                (
                    self.phase_tick.checked_sub(OPENING_BANNER_TICKS)?,
                    START_CALLOUT_TICKS,
                )
            } else {
                (
                    self.selection_tick()?.checked_sub(TURN_PAGE_START)?,
                    TURN_CALLOUT_TICKS,
                )
            };
        (2..duration - 3)
            .contains(&elapsed)
            .then_some(ProgPage { elapsed, duration })
    }

    pub(super) fn prog_line(&self, page: ProgPage, turn: u32) -> String {
        if page.duration == START_CALLOUT_TICKS {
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
    Recovered(Side, u16),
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
            let recovered = ev.after.health.navis[actor as usize]
                .saturating_sub(ev.before.health.navis[actor as usize]);
            let amount = self
                .catalog
                .get(chip)
                .map_or(recovered, |c| c.ap.max(recovered));
            add(Reply::Recovered(actor, amount));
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

    pub(super) fn reply_line(&self, reply: Reply) -> (Portrait, String) {
        let (side, id) = match reply {
            Reply::Placed(s, _) | Reply::Recovered(s, _) | Reply::Evaded(s, _) => {
                (s, self.decks[s as usize].slots()[0])
            }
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
            Reply::Recovered(_, amount) => match lang {
                (Lang::ZhHans, _) => format!("{n}回复了\n{amount} 点 HP！"),
                (Lang::Native, Region::Japan) => format!("{n}は\nHPを{amount}かいふく!"),
                (Lang::Native, Region::Us) => format!("{n}\nrecovered\n{amount} HP!"),
            },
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
                    before_hp,
                    after_hp,
                });
            } else if before_hp < after_hp {
                beats.push(ReportBeat::Reply(Reply::Recovered(
                    side,
                    after_hp - before_hp,
                )));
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
    use std::{env, fs};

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
