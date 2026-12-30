//! A89J BattleSlotInStep (0x08033B3C). The operator speaks before the
//! portrait crosses the stage. The chip report is a separate card page.
//! Times below are phase ticks, paused by the normal dialogue readout.
use super::*;

/// ROM `0x0800B792..0x0800B7AE` BG2 swap frame: 11 frames fade out old BG2
/// (`lvl = 29, 26, ..., 2, 0`), then swap on frame +11.
pub(super) const BG_FADE_SWAP_TICK: u32 = 11;

/// ROM `0x0800B95C` total active BG2 fade frames (`0..=10` fade out, `11..=20` fade in, `21` settled).
pub(super) const BG_FADE_FRAMES: u32 = 21;

/// Exact ROM `0x0800B95C` BG2 palette fade level (`lvl` steps by `±3` per frame across `0..=32`).
pub(super) fn bg_fade_at(tone: BgFadeTone, elapsed: u32) -> Option<BgFade> {
    if elapsed >= BG_FADE_FRAMES {
        return None;
    }
    let lvl = if elapsed < BG_FADE_SWAP_TICK {
        32u32.saturating_sub(3 * (elapsed + 1))
    } else {
        3 * (elapsed - BG_FADE_SWAP_TICK + 1)
    };
    let alpha = match tone {
        // 0x0800BA4E: `inv = 31 - min(lvl, 31)`, `ch + ((31 - ch) * inv) >> 5`
        BgFadeTone::White => ((31 - lvl.min(31)) * 255 / 31) as u8,
        // 0x0800B9F6: `(ch * min(lvl, 31)) >> 5`
        BgFadeTone::Black => ((32 - lvl.min(32)) * 255 / 32) as u8,
    };
    (alpha != 0).then_some(BgFade { tone, alpha })
}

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

    /// Tick at which `gScreenSetup(0x3D/0x3E, 0xFF)` begins the BG2 white fade
    /// (`A89J 0x0801CD4A` at portrait arrival; `0x0801CC96` immediately for non-portrait operators).
    pub fn bg_fade_start_tick(self) -> u32 {
        self.cue_tick()
            + 1
            + if self.operator.is_none() {
                0
            } else {
                CutInOverlay::arrival(self.side)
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
                        assert_eq!(scene.speedlines.is_some(), t >= 97);
                        assert_eq!(
                            scene.bg_fade.map(|f| f.tone),
                            (86..107).contains(&t).then_some(BgFadeTone::White)
                        );
                        if t == 96 {
                            assert_eq!(scene.bg_fade.unwrap().alpha, 255);
                        }
                    }
                    if success && id == 231 {
                        assert_eq!(scene.speedlines.is_some(), t >= 60);
                        assert_eq!(
                            scene.bg_fade.map(|f| f.tone),
                            (49..70).contains(&t).then_some(BgFadeTone::White)
                        );
                        if t == 59 {
                            assert_eq!(scene.bg_fade.unwrap().alpha, 255);
                        }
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

    #[test]
    fn speedline_scanline_hofs_matches_rom_dma0_capture_and_directions() {
        // Live mGBA 0.10.2 DMA0 BG2HOFS captures from A89J (frame counter = 97) for
        // 0x3D Blue (0x0800C3B0) and 0x3E Orange (0x0800C460).
        const EXPECTED_BLUE: [u8; 36] = [
            26, 161, 10, 77, 77, 77, 77, 77, 18, 212, 146, 76, 76, 76, 76, 76, 182, 13, 79, 121,
            121, 121, 121, 121, 168, 201, 118, 35, 35, 35, 35, 35, 202, 61, 141, 177,
        ];
        const EXPECTED_ORANGE: [u8; 36] = [
            229, 94, 245, 178, 178, 178, 178, 178, 237, 43, 109, 179, 179, 179, 179, 179, 73, 242,
            176, 134, 134, 134, 134, 134, 87, 54, 137, 220, 220, 220, 220, 220, 133, 38, 239, 234,
        ];

        let blue = crate::render::speedline_scanline_hofs::<152>(SpeedlineBg::Blue, 97);
        let orange = crate::render::speedline_scanline_hofs::<152>(SpeedlineBg::Orange, 97);
        assert_eq!(&blue[..36], &EXPECTED_BLUE);
        assert_eq!(&orange[..36], &EXPECTED_ORANGE);

        // Verify opposite scroll directions between consecutive frames:
        // Blue BG2HOFS decreases (scrolls left-to-right), Orange increases (scrolls right-to-left).
        let blue_next = crate::render::speedline_scanline_hofs::<32>(SpeedlineBg::Blue, 98);
        let orange_next = crate::render::speedline_scanline_hofs::<32>(SpeedlineBg::Orange, 98);
        for y in 0..32 {
            let db = blue_next[y].wrapping_sub(blue[y]) as i8;
            let do_ = orange_next[y].wrapping_sub(orange[y]) as i8;
            assert!(db < 0, "Blue scanline {y} must decrease HOFS (scroll right), got {db}");
            assert!(do_ > 0, "Orange scanline {y} must increase HOFS (scroll left), got {do_}");
            assert_eq!(db, -do_, "Blue and Orange must have equal magnitude opposite velocity");
        }
    }

    #[test]
    fn bg_fade_matches_rom_11_plus_11_white_and_black_ramps() {
        for tone in [BgFadeTone::White, BgFadeTone::Black] {
            let f0 = bg_fade_at(tone, 0).unwrap();
            let f10 = bg_fade_at(tone, 10).unwrap();
            let f11 = bg_fade_at(tone, 11).unwrap();
            let f20 = bg_fade_at(tone, 20).unwrap();
            assert_eq!(f0.tone, tone);
            assert!(f0.alpha > 0 && f0.alpha < 32);
            assert_eq!(f10.alpha, 255);
            assert!(f11.alpha < 255 && f11.alpha > 200);
            assert!(f20.alpha > 0 && f20.alpha < 24);
            assert_eq!(bg_fade_at(tone, 21), None);
        }
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn repeated_same_side_slot_in_skips_fade_and_restore_fades_black() {
        let Some(path) = std::env::var_os("SAITO_EXEGP_ROM") else {
            return;
        };
        let rom = std::fs::read(path).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let deck = Deck::default()
            .replacing(&catalog, 0, 200)
            .unwrap()
            .replacing(&catalog, exegp_compat::R, 4)
            .unwrap()
            .replacing(&catalog, exegp_compat::L, 9)
            .unwrap();
        let mut b = GpSession::new(catalog, [deck, deck], 0xe2ea, 0, 0, true, Lang::Native).unwrap();
        let state = b.battle.state();

        // First Left Slot-In: Blue active, white fade runs.
        b.start_event(Event {
            before: state,
            after: state,
            action: Action::SlotIn {
                side: Side::Left,
                slot: Socket::R,
                outcome: SlotOutcome::Insert,
            },
            draws: 1,
        });
        b.phase_tick = 96;
        assert_eq!(b.scene(&mut assets).bg_fade, Some(BgFade { tone: BgFadeTone::White, alpha: 255 }));

        // Second Left Slot-In in the same turn (Blue -> Blue): 0x0800BCA2 skips redundant fade.
        b.start_event(Event {
            before: state,
            after: state,
            action: Action::SlotIn {
                side: Side::Left,
                slot: Socket::L,
                outcome: SlotOutcome::Insert,
            },
            draws: 1,
        });
        for t in 0..115 {
            b.phase_tick = t;
            let sc = b.scene(&mut assets);
            assert_eq!(sc.speedlines, Some(SpeedlineBg::Blue));
            assert_eq!(sc.bg_fade, None);
        }

        // Turn-end Restore (3 ticks) -> Selection: 11+11 frame black fade carries across events.
        b.start_event(Event {
            before: state,
            after: state,
            action: Action::Restore,
            draws: 0,
        });
        for step in 0..=21 {
            let sc = b.scene(&mut assets);
            if step < 11 {
                assert_eq!(sc.speedlines, Some(SpeedlineBg::Blue), "step {step}");
                assert_eq!(sc.bg_fade.map(|f| f.tone), Some(BgFadeTone::Black));
                if step == 10 {
                    assert_eq!(sc.bg_fade.unwrap().alpha, 255);
                }
            } else if step < 21 {
                assert_eq!(sc.speedlines, None, "step {step}");
                assert_eq!(sc.bg_fade.map(|f| f.tone), Some(BgFadeTone::Black));
            } else {
                assert_eq!(sc.speedlines, None);
                assert_eq!(sc.bg_fade, None);
            }
            if step == 2 {
                // Simulate Restore advancing into Selection after 3 ticks.
                b.start_event(Event {
                    before: state,
                    after: state,
                    action: Action::Selection,
                    draws: 0,
                });
            }
            b.tick();
        }
    }
}
