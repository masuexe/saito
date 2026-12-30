//! A89J BattleSlotInStep (0x08033B3C). The operator speaks before the
//! portrait crosses the stage. The chip report is a separate card page.
//! Times below are phase ticks, paused by the normal dialogue readout.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct SlotIn {
    pub side: Side,
    pub operator: Option<usize>,
    pub success: bool,
}

impl SlotIn {
    pub fn new(action: Action, navis: [u8; 2]) -> Option<Self> {
        let Action::SlotIn { side, outcome, .. } = action else {
            return None;
        };
        // GP decks carry the Navi, not a separate story operator. Use the
        // canonical partners and leave unpaired Navis without a large cut-in.
        let operator = match navis[side as usize] {
            id @ 200..=205 => Some(usize::from(id - 200)),
            206 | 207 => Some(6),
            _ => None,
        };
        Some(Self {
            side,
            operator,
            success: outcome == SlotOutcome::Insert,
        })
    }

    pub fn cue_tick(self) -> u32 {
        // 24 ticks before text, one tick per line, then prompt and close.
        if self.operator.is_some_and(|i| i < 6) {
            49
        } else {
            48
        }
    }

    pub fn portrait_ticks(self) -> u32 {
        if self.operator.is_none() || !self.success {
            0
        } else if self.side == Side::Left {
            82
        } else {
            79
        }
    }

    pub fn report(self) -> u32 {
        self.cue_tick() + 2 + self.portrait_ticks()
    }

    pub fn duration(self) -> u32 {
        if self.success {
            self.report() + 31
        } else {
            self.cue_tick()
        }
    }

    // Land on the centered portrait or just past the last active text tick.
    pub fn seek_tick(self) -> u32 {
        if !self.success {
            self.cue_tick() - 13
        } else if self.operator.is_some() {
            self.cue_tick() + 64
        } else {
            self.duration() - CARD_CLOSE_TICKS
        }
    }

    pub fn cut_in(self, tick: u32) -> Option<CutInOverlay> {
        let elapsed = tick.checked_sub(self.cue_tick() + 1)?;
        let duration = self.portrait_ticks();
        (elapsed < duration).then_some(CutInOverlay {
            side: self.side,
            operator_idx: self.operator?,
            elapsed,
            duration,
        })
    }

    pub fn flash_alpha(self, tick: u32) -> u8 {
        if !self.success || tick <= self.cue_tick() {
            return 0;
        }
        let elapsed = tick - self.cue_tick() - 1;
        (29u32.saturating_sub(elapsed) * 255 / 31) as u8
    }

    pub fn speedline_tick(self) -> u32 {
        self.cue_tick()
            + 1
            + if self.operator.is_none() {
                0
            } else {
                CutInOverlay::arrival(self.side) + 10
            }
    }

    pub fn slide(self, tick: u32) -> i32 {
        // Close the preceding card, open the full-width operator window,
        // then slide it down before creating the cut-in object.
        let close = self.cue_tick() - 10;
        if tick < close {
            (21u32.saturating_sub(tick).min(8) * 8) as i32
        } else {
            ((tick - close + 1).min(8) * 8) as i32
        }
    }
}

impl GpSession {
    pub(super) fn slot_in(&self) -> Option<SlotIn> {
        if self.phase != RunPhase::PlayingStep {
            return None;
        }
        SlotIn::new(
            self.current_event?.action,
            self.decks.each_ref().map(|d| d.slots()[0]),
        )
    }

    pub(super) fn operator_line(&self, slot: SlotIn) -> (Portrait, String) {
        let n = self.navi_name(slot.side);
        let i = slot.operator.unwrap_or(7);
        let line = match (self.lang, self.region, slot.success) {
            (Lang::Native, Region::Japan, true) if i < 6 => {
                let call = ["いくぞ", "いくわよ", "いくぜ", "いくぞ", "いくよ", "いくよ"][i];
                format!("{call}! {n}!\nバトルチップ スロット! イン!")
            }
            (Lang::Native, Region::Japan, true) => "バトルチップ! スロットイン!!".into(),
            (Lang::Native, Region::Japan, false) => [
                "しまった!\nスロットインしっぱいだ!!",
                "あ・・・!\nスロットイン だめなの?",
                "うおおおぉ!\nスロットイン シッパイだぁ!!",
                "チッ!\nスロットイン しっぱいか!?",
                "カキン!? カラカラー\nスロットイン しっぱいだよ!!",
                "もうー?!\nスロットイン しっぱいだよー!!",
                "スロットインしっぱい",
                "スロットインしっぱい",
            ][i]
                .into(),
            (Lang::Native, Region::Us, true) => match i {
                0 | 4 => format!("OK, {n}!\nSlot in!"),
                1 => format!("OK,{n}!\nSlot in!"),
                2 => format!("Go, {n}!\nSlot in!"),
                3 => format!("Let's go!\n{n}!\nSlot in!"),
                5 => format!("Let's do it,\n{n}!\nSlot in!"),
                _ => "Slot in!".into(),
            },
            (Lang::Native, Region::Us, false) => [
                "What the!?\nSlot in failure!",
                "Huh?\nSlot in failed?",
                "Aaaagh!\nSlot in failure!",
                "No!!\nSlot in failed!",
                "Aw,man!\nSlot in failure?!",
                "What the...!?\nSlot in failure!",
                "Slot in failure!",
                "Slot in failure!",
            ][i]
                .into(),
            (Lang::ZhHans, _, true) if i < 6 => format!("上吧，{n}！\n战斗芯片，插入！"),
            (Lang::ZhHans, _, true) => "战斗芯片，插入！".into(),
            (Lang::ZhHans, _, false) => format!("{}芯片插入失败！", self.side_label(slot.side)),
        };
        (
            Portrait::Operator {
                side: slot.side,
                index: i,
            },
            line,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_trajectory_matches_oam_on_both_sides() {
        for (side, samples) in [
            (
                Side::Left,
                [
                    (0, -34),
                    (1, -12),
                    (2, 5),
                    (16, 55),
                    (36, 56),
                    (67, 56),
                    (68, 59),
                    (74, 119),
                    (81, 231),
                ],
            ),
            (
                Side::Right,
                [
                    (0, 211),
                    (1, 188),
                    (2, 171),
                    (16, 121),
                    (33, 121),
                    (64, 121),
                    (65, 118),
                    (71, 58),
                    (78, -54),
                ],
            ),
        ] {
            let slot = SlotIn {
                side,
                operator: Some(0),
                success: true,
            };
            assert!(slot.cut_in(49).is_none());
            for (t, x) in samples {
                assert_eq!(slot.cut_in(50 + t).unwrap().x(), x, "{side:?} frame {t}");
            }
            assert!(slot.cut_in(50 + slot.portrait_ticks()).is_none());
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn slot_in_pages_motion_and_sound_follow_the_decision() {
        for var in ["SAITO_EXEGP_ROM", "SAITO_EXEGP_US_ROM"] {
            let Some(path) = std::env::var_os(var) else {
                continue;
            };
            let rom = std::fs::read(path).unwrap();
            let mut assets = GpAssets::read(&rom).unwrap();
            for (side, id, success, duration) in [
                (Side::Left, 200, true, 164),
                (Side::Right, 203, true, 161),
                (Side::Right, 231, true, 81),
                (Side::Left, 200, false, 49),
            ] {
                let catalog = Catalog::read(&rom).unwrap();
                let deck = Deck::default()
                    .replacing(&catalog, 0, id)
                    .unwrap()
                    .replacing(&catalog, exegp_compat::L, 9)
                    .unwrap();
                let mut b = GpSession::new(catalog, [deck, deck], 0xe2ea, 0, 0, true, Lang::Native)
                    .unwrap();
                let state = b.battle.state();
                let outcome = if success {
                    SlotOutcome::Insert
                } else {
                    SlotOutcome::Short
                };
                b.start_event(Event {
                    before: state,
                    after: state,
                    action: Action::SlotIn {
                        side,
                        slot: Socket::L,
                        outcome,
                    },
                    draws: 1,
                });
                let mut scrub = b.clone();
                scrub.phase_tick = scrub.slot_in().unwrap().seek_tick();
                scrub.settled_seek = true;
                scrub.set_auto_confirm(false);
                let still = scrub.scene(&mut assets);
                if success && id != 231 {
                    assert!(still.cut_in.is_some());
                } else {
                    assert_eq!(still.dialog_slide_y, 0);
                    assert!(!still.message.is_empty());
                    assert_eq!(still.text_reveal, None);
                    for _ in scrub.phase_tick..duration {
                        scrub.tick();
                    }
                    assert_eq!(scrub.step_index(), 1);
                }
                let mut cues = Vec::new();
                let mut seen = Vec::new();
                let mut frame = crate::Frame::new();
                let mut font = crate::PixelFont::new();
                let extra_line = u32::from(id == 203 && b.region == Region::Us);
                for tick in 0..duration + extra_line {
                    let t = tick - if tick >= 36 { extra_line } else { 0 };
                    assert_eq!(b.phase_tick, t);
                    let scene = b.scene(&mut assets);
                    if t == 25 && id == 200 && success {
                        let mut manual = b.clone();
                        manual.set_auto_confirm(false);
                        manual.take_cues();
                        for _ in 0..90 {
                            manual.tick();
                        }
                        assert!(manual.waiting_for_confirm());
                        assert!(manual.take_cues().is_empty());
                        assert!(manual.scene(&mut assets).cut_in.is_none());
                        manual.confirm();
                        for _ in 0..15 {
                            manual.tick();
                        }
                        assert_eq!(manual.take_cues(), [AudioCue::Sfx(110)]);
                        assert_eq!(manual.scene(&mut assets).cut_in.unwrap().elapsed, 0);
                    }
                    if t == 25 {
                        assert!(matches!(scene.portrait, Portrait::Operator { .. }));
                    }
                    if t == duration - 12 && success {
                        assert!(matches!(scene.portrait, Portrait::Card { chip_id: 9, .. }));
                    }
                    if scene.cut_in.is_some() {
                        seen.push(t);
                    }
                    if success && id == 200 {
                        assert_eq!(scene.speedlines.is_some(), t >= 96);
                    }
                    for cue in b.take_cues() {
                        if let AudioCue::Sfx(sfx) = cue {
                            cues.push((t, sfx));
                        }
                    }
                    crate::render_scene(&mut assets, &mut font, &scene, &mut frame);
                    if let Some(cut) = scene.cut_in.filter(|cut| cut.elapsed == 35) {
                        let art = assets.operator_cut_in(cut.operator_idx);
                        for row in 0..152 {
                            for col in 0..64 {
                                let src = (row * 64
                                    + if side == Side::Left { col } else { 63 - col })
                                    * 4;
                                let dst = (row * 240 + cut.x() as usize + col) * 4;
                                assert_eq!(&frame.rgba[dst..dst + 4], &art.rgba[src..src + 4]);
                            }
                        }
                    }
                    b.tick();
                }
                assert_eq!(b.step_index(), 1);
                if !success {
                    assert_eq!(cues, [(1, 108)]);
                    assert!(seen.is_empty());
                } else if id == 231 {
                    assert_eq!(cues, [(1, 163), (48, 110)]);
                    assert!(seen.is_empty());
                } else {
                    assert_eq!(cues, [(1, 163), (49, 110)]);
                    assert_eq!(seen, (50..duration - 32).collect::<Vec<_>>());
                }
            }
        }
    }
}
