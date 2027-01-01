use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Choice {
    #[default]
    Open,
    Asking,
    Keep,
    Redraw,
}

#[derive(Clone, Default)]
pub(super) struct RouteInput {
    pub(super) live: bool,
    online: bool,
    half_tick: bool,
    choices: [Choice; 2],
}

impl RouteInput {
    pub(super) fn reset(&mut self) {
        self.choices = [Choice::Open; 2];
        self.half_tick = false;
    }
}

impl GpSession {
    /// Live matches have a route decision. Replays and autonomous previews never wait for one.
    pub fn enable_route_input(&mut self, online: bool) {
        self.route.live = true;
        self.route.online = online;
        // A89J starts with green arrows. Autonomous playback must never wait for input.
        if !self.pvp && !online {
            self.auto_confirm = false;
        }
    }

    fn fast_deck(&self) -> bool {
        self.auto_confirm && !(self.route.live && self.pvp)
    }

    pub(super) fn deck_progress(&self, tick: u32) -> u32 {
        tick * 2 + u32::from(self.route.half_tick)
    }

    // One manual frame or two per automatic frame. Keep the fractional tick when
    // B changes speed mid-draw. Only the deck clock pauses at the final chip.
    pub(super) fn advance_deck(&mut self) {
        let tick = self.selection_tick().unwrap();
        let progress = self.deck_progress(tick);
        let next = if self.dismiss_page {
            // From the A pulse to the banner, 17 manual or 10 automatic frames.
            TURN_BANNER_START * 2 - if self.fast_deck() { 20 } else { 17 }
        } else if self.fast_deck() {
            progress + 2 + u32::from(progress == 0)
        } else {
            progress + 1
        };
        self.route.half_tick = !next.is_multiple_of(2) && next / 2 < TURN_BANNER_START;
        self.phase_tick += next / 2 - tick;
        if [19, 42, 65, 88].into_iter().any(|at| progress < at && next >= at) {
            self.cues.push(AudioCue::Sfx(SFX_DECK_TICK));
        }
        if tick < DECK_CLOSE_TICK && next / 2 >= DECK_CLOSE_TICK {
            self.cues.push(AudioCue::Sfx(SFX_DECK_CONFIRM));
        }
    }

    pub fn route_open(&self) -> bool {
        // In solo auto mode the ROM keeps polling through the slide-out, up to the banner.
        self.route.live && self.selection_tick().is_some_and(|t| {
            t < DECK_CLOSE_TICK || (!self.pvp && self.auto_confirm && t < TURN_BANNER_START)
        })
    }

    pub fn route_waiting(&self) -> bool {
        self.route_open() && self.route_prompt() && !self.dismiss_page
    }

    pub fn route_asking(&self, side: Side) -> bool {
        self.route.choices[side as usize] == Choice::Asking
    }

    pub fn route_ready(&self, side: Side) -> bool {
        matches!(
            self.route.choices[side as usize],
            Choice::Keep | Choice::Redraw
        )
    }

    pub fn can_request_path(&self, side: Side) -> bool {
        self.route_open()
            && !self.dismiss_page
            && (side == Side::Left || self.pvp)
            && (self.route.online || !self.route.choices.contains(&Choice::Asking))
            && self.route.choices[side as usize] == Choice::Open
            && self
                .battle
                .state()
                .gauges
                .is_some_and(|g| g[side as usize] >= 50)
    }

    pub fn request_path(&mut self, side: Side) -> bool {
        if !self.can_request_path(side) {
            return false;
        }
        if let Some(t) = self.selection_tick().filter(|&t| t >= DECK_CLOSE_TICK) {
            self.phase_tick -= t - (DECK_CLOSE_TICK - 1);
        }
        self.route.choices[side as usize] = Choice::Asking;
        true
    }

    pub(super) fn hold_route(&self) -> bool {
        self.route.live && (self.pvp || self.route.choices.contains(&Choice::Asking))
    }

    /// A accepts the highlighted route or the redraw prompt. B declines a redraw.
    pub fn answer_route(&mut self, side: Side, accept: bool) {
        if !self.route_waiting()
            || self.route_ready(side)
            || (!self.route.online
                && self.route.choices.contains(&Choice::Asking)
                && !self.route_asking(side))
        {
            return;
        }
        self.route.choices[side as usize] = if accept && self.route_asking(side) {
            Choice::Redraw
        } else {
            Choice::Keep
        };
        if self.route.online
            && self
                .route
                .choices
                .iter()
                .any(|v| matches!(v, Choice::Open | Choice::Asking))
        {
            return;
        }
        // Both peers consume the random draws in seat order, regardless of packet arrival.
        let mut changed = false;
        for seat in [Side::Left, Side::Right] {
            if self.route.choices[seat as usize] == Choice::Redraw && self.battle.redraw_path(seat)
            {
                self.recorded_inputs.push(ReplayInput {
                    step: self.step_index,
                    side: seat,
                    socket: None,
                });
                changed = true;
            }
        }
        self.route.reset();
        if changed {
            self.displayed_gauges = self.battle.state().gauges.unwrap_or_default();
            self.phase_tick = if self.phase == RunPhase::Opening { FIRST_SELECTION } else { 0 };
            self.cues.push(AudioCue::Sfx(SFX_DECK_CONFIRM));
        } else {
            self.dismiss_page = true;
        }
    }

    pub fn local_route_button(&mut self, accept: bool) -> bool {
        if !self.route_open() {
            return false;
        }
        if !self.pvp && !accept && !self.route_asking(Side::Left) {
            return false;
        }
        let seat = if self.route_asking(Side::Right) {
            Side::Right
        } else {
            Side::Left
        };
        self.answer_route(seat, accept);
        true
    }

    pub(super) fn replay_redraws(&mut self) {
        let Some(script) = &self.replay_script else {
            return;
        };
        while let Some(input) = script.get(self.replay_cursor) {
            if input.step != self.step_index || input.socket.is_some() {
                break;
            }
            self.battle.redraw_path(input.side);
            self.replay_cursor += 1;
        }
    }

    pub fn can_queue_slot(&self, side: Side, slot: Socket) -> bool {
        self.slot_window_open()
            && self.queued_press[side as usize].is_none()
            && if self.route.live {
                // The presentation can still show the pre-hit gauge after SlowGauge or Slot-In.
                self.battle.can_press_side(side, slot)
                    && self.shown_state().gauges.is_some_and(|g| g[side as usize] >= 5)
            } else {
                self.battle.socket_available(side, slot)
            }
    }

    pub fn slot_window_open(&self) -> bool {
        let selecting = self.route.live
            && ((self.phase == RunPhase::Opening && self.phase_tick < FIRST_SELECTION)
                || self.selection_tick().is_some_and(|t| t < TURN_BANNER_START));
        !selecting && !((self.pvp || self.route.live) && self.slot_in().is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs};

    #[test]
    #[ignore = "local GP ROM"]
    fn live_solo_draws_at_manual_speed_and_waits_for_a() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut game = GpSession::new(
            catalog, [Deck::default(); 2], 0x3f52, 0, 0, false, Lang::Native,
        ).unwrap();
        game.enable_route_input(false);
        assert!(!game.auto_confirm());
        game.phase_tick = FIRST_SELECTION;
        let mut auto = game.clone();
        auto.set_auto_confirm(true);
        let ticks = |s: &mut GpSession, frames| {
            let mut sounds = Vec::new();
            for frame in 1..=frames {
                s.tick();
                if s.take_cues().contains(&AudioCue::Sfx(SFX_DECK_TICK)) {
                    sounds.push(frame);
                }
            }
            sounds
        };
        assert_eq!(ticks(&mut auto, 83), [9, 21, 32, 44]);
        assert_eq!(auto.active_banner().unwrap().kind, BannerKind::TurnStart);
        assert_eq!(ticks(&mut game, 87), [19, 42, 65]);
        assert!(!game.route_waiting());
        assert_eq!(ticks(&mut game, 600), [1]);
        assert!(game.route_waiting());
        // The battle menu pauses ticks while the player changes this option.
        game.set_auto_confirm(true);
        game.set_auto_confirm(false);
        game.tick();
        assert!(game.route_waiting());
        assert!(!game.slot_window_open());
        assert!(game.local_route_button(true));
        ticks(&mut game, 17);
        assert!(game.active_banner().is_none());
        game.tick();
        assert_eq!(game.active_banner().unwrap().kind, BannerKind::TurnStart);
        assert!(game.slot_window_open());
    }

    #[test]
    #[ignore = "local GP ROM"]
    fn paired_redraw_replays_in_seat_order_and_preserves_cancelled_gauge() {
        let rom = fs::read(env::var_os("SAITO_EXEGP_ROM").unwrap()).unwrap();
        let catalog = Catalog::read(&rom).unwrap();
        let mut assets = GpAssets::read(&rom).unwrap();
        let deck = [(0, 231), (1, 161), (3, 161), (6, 1), (10, 4), (11, 4)]
            .into_iter()
            .fold(Deck::default(), |d, (s, id)| {
                d.replacing(&catalog, s, id).unwrap()
            });
        let decks = [deck; 2];
        let mut game =
            GpSession::new(catalog.clone(), decks, 0xe2ea, 0, 0, true, Lang::ZhHans).unwrap();
        game.enable_route_input(true);
        let mut changed = None;
        for _ in 0..100_000 {
            if matches!(game.current_event.map(|e| e.action), Some(Action::Field | Action::Restore | Action::Decision(_))) {
                assert!(!game.press(Side::Left, Socket::R));
            }
            if game.route_waiting() {
                let before = game.battle().state();
                if changed.is_none() && before.gauges.unwrap().iter().all(|&g| g >= 50) {
                    let mut solo = game.clone();
                    solo.pvp = false;
                    solo.enable_route_input(false);
                    solo.auto_confirm = true; // Exercise the solo automatic slide-out window.
                    for _ in DECK_READY_TICK + 1..TURN_BANNER_START {
                        solo.tick();
                        assert!(!solo.slot_window_open());
                    }
                    let mut banner = solo.clone();
                    banner.tick();
                    assert!(!banner.request_path(Side::Left));
                    assert!(banner.slot_window_open());
                    assert!(banner.press(Side::Left, Socket::R));
                    for _ in 0..500 {
                        banner.tick();
                        if banner.slot_in().is_some() {
                            break;
                        }
                    }
                    assert!(banner.slot_in().is_some());
                    assert!(!banner.press(Side::Left, Socket::L));
                    assert!(solo.request_path(Side::Left));
                    solo.tick();
                    assert!(solo.route_waiting());
                    assert!(solo.local_route_button(false));
                    assert_eq!(solo.battle().state(), before);

                    let mut cancel = game.clone();
                    assert!(cancel.request_path(Side::Left));
                    let prompt = cancel.scene_for(&mut assets, Some(Side::Left));
                    let board = cancel.scene_for(&mut assets, Some(Side::Right));
                    assert!(prompt.deck_selection.is_none());
                    assert!(prompt.message.contains("重选"));
                    assert!(board.deck_selection.is_some());
                    let mut frame = crate::Frame::new();
                    let mut font = crate::PixelFont::new();
                    for scene in [prompt, board] {
                        crate::render_scene(&mut assets, &mut font, &scene, &mut frame);
                    }
                    cancel.answer_route(Side::Left, false);
                    cancel.answer_route(Side::Right, true);
                    assert_eq!(cancel.battle().state(), before);
                    assert!(cancel.recorded_inputs().is_empty());
                    for side in [Side::Right, Side::Left] {
                        assert!(game.request_path(side));
                        game.answer_route(side, true);
                        if side == Side::Right {
                            assert_eq!(game.battle().state(), before);
                        }
                    }
                    assert_eq!(game.battle().state().gauges, Some([0, 0]));
                    assert_eq!(game.recorded_inputs()[0].side, Side::Left);
                    assert_eq!(game.recorded_inputs()[1].side, Side::Right);
                    assert!(!game.can_request_path(Side::Left));
                    assert_eq!(game.scene(&mut assets).gauges, [0, 0]);
                    changed = Some((game.step_index(), game.battle().state()));
                } else {
                    assert!(!game.press(Side::Left, Socket::R));
                    game.answer_route(Side::Left, true);
                    game.tick();
                    assert!(game.route_waiting());
                    game.answer_route(Side::Right, false);
                    if before.gauges == Some([0, 0]) {
                        game.tick();
                        assert!(!game.route_open());
                        assert!(!game.press(Side::Left, Socket::R));
                    }
                }
            }
            game.tick();
            if game.finished().is_some() {
                break;
            }
        }
        let (step, after) = changed.expect("a redraw window");
        let stop = game.finished().expect("finished");
        let inputs = game.recorded_inputs();
        let summary = summarize_replay(&catalog, decks, 0xe2ea, 0, true, inputs).unwrap();
        assert_eq!(summary.stop, Some(stop));
        let mut replay = GpSession::replay(
            catalog,
            decks,
            0xe2ea,
            0,
            0,
            true,
            Lang::Native,
            inputs.to_vec(),
        )
        .unwrap();
        replay.seek_to_step(step).unwrap();
        assert_eq!(replay.battle().state(), after);
        replay.seek_to_step(summary.total_steps).unwrap();
        assert_eq!(replay.battle().state(), game.battle().state());
    }
}
