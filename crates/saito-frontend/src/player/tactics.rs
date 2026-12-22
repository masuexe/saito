//! Translate local Tactics gestures into the same buttons recorded by replays.
use crate::pointer::{PointerEvent, PointerKind, ScreenPointer};
use saito_battle::custom::layer::{Gesture, Target};
use saito_battle::input::keys;
use saito_battle::object::ObjectRef;
use saito_battle::tactics::{MAX_DISTANCE, MIN_DISTANCE, TARGETS_PER_PAGE, TacticsPhase, TacticsSideState};
use saito_render::Renderer;
use saito_render::tactics::Choice;

/// How far a wheel or trackpad scroll must accumulate before turning a target page.
const WHEEL_NOTCH: f32 = 40.0;

fn index(st: &TacticsSideState, choice: Choice) -> Option<u8> {
    match (st.phase, choice) {
        (TacticsPhase::Target, Choice::Target(obj)) => st.targets.iter().position(|&r| r == obj).map(|i| i as u8),
        (TacticsPhase::Target, Choice::TargetPage(delta)) if st.targets.len() > TARGETS_PER_PAGE && delta != 0 => {
            Some(u8::from(delta > 0))
        }
        (TacticsPhase::Distance, Choice::Distance(d)) => Some(d),
        (TacticsPhase::OpponentPrompt { .. }, Choice::OpponentPrompt(c)) if c <= 1 => Some(c),
        (TacticsPhase::Target | TacticsPhase::Distance | TacticsPhase::ChipInfo { .. }, Choice::Chip(slot)) => Some(slot),
        (TacticsPhase::ChipInfo { slot, .. }, Choice::CloseChip) => Some(slot),
        _ => None,
    }
}

fn page_step_target(st: &TacticsSideState, preview: Option<ObjectRef>, delta: i8) -> Option<ObjectRef> {
    let len = st.targets.len();
    if st.phase != TacticsPhase::Target || len <= TARGETS_PER_PAGE || delta == 0 {
        return None;
    }
    let pages = len.div_ceil(TARGETS_PER_PAGE);
    let cur = preview
        .and_then(|obj| st.targets.iter().position(|&r| r == obj))
        .unwrap_or(st.target_cursor as usize);
    let cur_page = cur / TARGETS_PER_PAGE;
    let next_page = if delta < 0 {
        (cur_page + pages - 1) % pages
    } else {
        (cur_page + 1) % pages
    };
    st.targets.get(next_page * TARGETS_PER_PAGE).copied()
}

fn ring_distance(from: u8, to: u8, count: u8) -> u8 {
    let forward = (to + count - from) % count;
    forward.min((from + count - to) % count)
}

fn target_direction(current: u8, goal: u8, count: u8) -> u16 {
    let mut best_steps = ring_distance(current, goal, count);
    let forward = (goal + count - current) % count;
    let mut best_dir = if forward <= count / 2 { keys::DOWN } else { keys::UP };
    if usize::from(count) > TARGETS_PER_PAGE {
        let page_size = TARGETS_PER_PAGE as u8;
        let pages = count.div_ceil(page_size);
        let cur_page = current / page_size;
        for (dir, next_page) in [
            (keys::RIGHT, (cur_page + 1) % pages),
            (keys::LEFT, (cur_page + pages - 1) % pages),
        ] {
            let landed = next_page * page_size;
            let steps = 1 + ring_distance(landed, goal, count);
            if steps < best_steps {
                best_steps = steps;
                best_dir = dir;
            }
        }
    }
    best_dir
}

pub(super) fn can_back(st: &TacticsSideState) -> bool {
    match st.phase {
        TacticsPhase::Target => st.mask & 1 == 0,
        TacticsPhase::Distance
        | TacticsPhase::ChipInfo { .. }
        | TacticsPhase::OpponentPrompt { .. }
        | TacticsPhase::RunMessage { .. } => true,
        TacticsPhase::PromptOpening
        | TacticsPhase::PromptClosing { .. }
        | TacticsPhase::Opening { .. }
        | TacticsPhase::Closing { .. }
        | TacticsPhase::Waiting => false,
    }
}

pub(super) fn active(renderer: &Renderer, st: &TacticsSideState) -> bool {
    renderer.tactics_targets().iter().any(|&(choice, _)| index(st, choice).is_some())
}

pub(super) fn at(renderer: &Renderer, st: &TacticsSideState, x: i32, y: i32) -> Option<Choice> {
    renderer.tactics_at(x, y).filter(|&choice| index(st, choice).is_some())
}

#[derive(Clone, Copy)]
enum Action {
    Choice(Choice),
    Back,
}

#[derive(Clone, Copy)]
struct Request {
    action: Action,
    confirm: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Input {
    request: Option<Request>,
    first: u16,
    wait: u32,
    wheel: f32,
    /// Ignore stale hover hits on the old target page until `Player::frame()`
    /// refreshes `Renderer::tactics_targets` for the newly requested page.
    stale_page_hover: bool,
    /// Tracks physical A state separately from synthesized direction frames so
    /// an already-held A button cannot confirm a newly hovered target/distance.
    phys_a_held: bool,
}

impl Input {
    /// Called once `Renderer::render` has refreshed hitboxes for the current preview.
    pub(super) fn mark_rendered(&mut self, pointer: &mut ScreenPointer) {
        if std::mem::take(&mut self.stale_page_hover) {
            pointer.clear_over();
        }
    }
    /// The local arrow follows the pointer while the ordinary direction
    /// inputs catch up. The battle and replay still see the same buttons.
    pub(super) fn distance_preview(&self) -> Option<u8> {
        match self.request?.action {
            Action::Choice(Choice::Distance(d)) => Some(d),
            _ => None,
        }
    }

    /// The local target cursor, reticle and highlight follow the pointer
    /// while the ordinary direction inputs catch up.
    pub(super) fn target_preview(&self) -> Option<ObjectRef> {
        match self.request?.action {
            Action::Choice(Choice::Target(obj)) => Some(obj),
            _ => None,
        }
    }

    /// The local OpponentPrompt Yes/No cursor follows the pointer while input catches up.
    pub(super) fn prompt_preview(&self) -> Option<u8> {
        match self.request?.action {
            Action::Choice(Choice::OpponentPrompt(c)) => Some(c),
            _ => None,
        }
    }

    /// The local inspected chip card jumps directly to the clicked slot while
    /// `R` + `LEFT`/`RIGHT` catches up, avoiding a flash of slot 0.
    pub(super) fn chip_preview(&self) -> Option<u8> {
        match self.request?.action {
            Action::Choice(Choice::Chip(slot)) => Some(slot),
            _ => None,
        }
    }

    pub(super) fn has_back(&self) -> bool {
        matches!(self.request, Some(Request { action: Action::Back, .. }))
    }

    /// Queue a `B` (cancel / go back) input if the current Tactics sub-menu accepts it.
    pub(super) fn back(&mut self, st: &TacticsSideState) -> bool {
        if !can_back(st) {
            return false;
        }
        if self.request.is_some_and(|r| r.confirm) {
            return true;
        }
        self.request = Some(Request { action: Action::Back, confirm: true });
        self.first = 0;
        self.wheel = 0.0;
        self.stale_page_hover = false;
        true
    }

    pub(super) fn point(&mut self, pointer: &mut ScreenPointer, e: PointerEvent, st: &TacticsSideState, renderer: &Renderer) {
        let (px, py) = (e.x.floor() as i32, e.y.floor() as i32);
        let choice = at(renderer, st, px, py);
        let in_viewport = renderer.tactics_viewport().is_some_and(|r| r.contains(px, py));
        let in_menu = renderer.tactics_menu_rect().is_some_and(|r| r.contains(px, py));
        let blank_back = choice.is_none() && in_viewport && !in_menu && can_back(st);
        // ScreenPointer handles press, slide-off and release. Only the slot
        // identity matters here. No gesture reaches the custom-screen layer.
        let slot = if let Some(c) = choice {
            index(st, c).map(|i| match c {
                Choice::Chip(_) | Choice::CloseChip => Target::Pick(i),
                Choice::TargetPage(_) => Target::Form(i),
                _ => Target::Slot(i),
            })
        } else if blank_back {
            Some(Target::FormExit)
        } else {
            None
        };
        let gesture = pointer.event(e, |_, _| slot);
        if self.request.is_some_and(|r| r.confirm) {
            return;
        }
        match (gesture, choice) {
            (Some(Gesture::Click(Some(Target::FormExit))), None) if blank_back => {
                self.back(st);
            }
            (Some(Gesture::Describe(_) | Gesture::TakeBack), Some(choice @ (Choice::Chip(_) | Choice::CloseChip))) if in_viewport => {
                self.request = Some(Request { action: Action::Choice(choice), confirm: true });
                self.wheel = 0.0;
                self.stale_page_hover = false;
            }
            (Some(Gesture::Describe(_) | Gesture::TakeBack), _) if in_viewport => {
                self.back(st);
            }
            (Some(Gesture::Click(Some(_))), Some(Choice::TargetPage(delta))) => {
                if let Some(target) = page_step_target(st, self.target_preview(), delta) {
                    self.request = Some(Request { action: Action::Choice(Choice::Target(target)), confirm: false });
                    self.wheel = 0.0;
                    self.stale_page_hover = true;
                    pointer.clear_over();
                }
            }
            (Some(Gesture::Click(Some(_))), Some(choice)) => {
                self.request = Some(Request { action: Action::Choice(choice), confirm: true });
                self.wheel = 0.0;
                self.stale_page_hover = false;
            }
            (Some(Gesture::Over(_)), Some(choice @ Choice::Target(_))) if e.kind == PointerKind::Moved => {
                if !self.stale_page_hover {
                    self.request = Some(Request { action: Action::Choice(choice), confirm: false });
                }
            }
            (Some(Gesture::Over(_)), Some(choice @ (Choice::Distance(_) | Choice::OpponentPrompt(_))))
                if e.kind == PointerKind::Moved =>
            {
                self.request = Some(Request { action: Action::Choice(choice), confirm: false });
            }
            // Leaving a target or ruler keeps the last indicated choice, even
            // halfway through a multi-step move.
            _ if e.kind == PointerKind::Cancel => {
                self.request = None;
                self.wheel = 0.0;
                self.stale_page_hover = false;
            }
            _ if e.kind == PointerKind::Left => {
                self.wheel = 0.0;
            }
            _ => {}
        }
    }

    /// Wheel or trackpad scroll over the left target list pages through targets
    /// when more than one page is present.
    pub(super) fn scroll(&mut self, pointer: &mut ScreenPointer, x: f32, y: f32, delta_y: f32, st: &TacticsSideState, renderer: &Renderer) -> bool {
        if self.request.is_some_and(|r| r.confirm) || delta_y == 0.0 {
            return false;
        }
        let Some(rect) = renderer.tactics_scroll_rect() else {
            self.wheel = 0.0;
            return false;
        };
        let (px, py) = (x.floor() as i32, y.floor() as i32);
        if !rect.contains(px, py) {
            self.wheel = 0.0;
            return false;
        }
        self.wheel += delta_y;
        if self.wheel.abs() < WHEEL_NOTCH {
            return true;
        }
        // Negative `delta_y` scrolls down (next page); positive scrolls up (previous page).
        let delta = if self.wheel < 0.0 { 1 } else { -1 };
        self.wheel = 0.0;
        if let Some(target) = page_step_target(st, self.target_preview(), delta) {
            self.request = Some(Request { action: Action::Choice(Choice::Target(target)), confirm: false });
            self.stale_page_hover = true;
            pointer.clear_over();
        }
        true
    }

    /// R opens the current chip first. Only this request needs to survive
    /// the change of menu so it can step to the clicked slot.
    pub(super) fn switching_chip(&self, slot: u8) -> bool {
        matches!(self.request, Some(Request { action: Action::Choice(Choice::Chip(goal)), .. }) if goal != slot)
    }

    /// Only commit this plan when the driver accepts the tick. Tactics
    /// moves on the second held frame and checks A separately from movement.
    pub(super) fn buttons(&mut self, st: &TacticsSideState, held: u16, delay: impl FnOnce() -> u32) -> u16 {
        // Require a fresh physical A press to confirm the indicated target or
        // distance, even if the underlying menu hasn't reached it yet.
        let fresh_a = held == keys::A && !self.phys_a_held && st.joypad.held & keys::A == 0;
        self.phys_a_held = held & keys::A != 0;
        if self.has_back() {
            if !can_back(st) {
                self.request = None;
            } else if self.wait != 0 {
                self.wait -= 1;
                return 0;
            } else if st.joypad.held & keys::B != 0 {
                return 0;
            } else {
                self.request = None;
                self.wait = delay();
                return keys::B;
            }
        }
        if fresh_a
            && let Some(Request {
                action: Action::Choice(Choice::Distance(_) | Choice::Target(_) | Choice::OpponentPrompt(_)),
                confirm,
            }) = &mut self.request
        {
            *confirm = true;
        } else if held != 0 {
            self.request = None;
            self.first = 0;
            self.wheel = 0.0;
            self.stale_page_hover = false;
            self.wait = delay();
            return held;
        }
        if self.wait != 0 {
            self.wait -= 1;
            return 0;
        }
        let first = std::mem::take(&mut self.first);
        let Some(request) = self.request else { return 0 };
        let Action::Choice(choice) = request.action else {
            self.request = None;
            return 0;
        };
        let Some(goal) = index(st, choice) else {
            self.request = None;
            return 0;
        };
        let direction = match choice {
            Choice::CloseChip => {
                if st.joypad.held & keys::B != 0 {
                    return 0;
                }
                self.request = None;
                self.wait = delay();
                return keys::B;
            }
            Choice::TargetPage(_) => {
                self.request = None;
                return 0;
            }
            Choice::Chip(_) => {
                let TacticsPhase::ChipInfo { slot, .. } = st.phase else {
                    self.first = 0;
                    self.wait = delay();
                    return keys::R;
                };
                if goal == slot {
                    self.request = None;
                    return 0;
                }
                let steps = (goal + 3 - slot) % 3;
                if steps <= 1 { keys::RIGHT } else { keys::LEFT }
            }
            Choice::Target(_) => {
                let current = st.target_cursor;
                if goal == current {
                    self.request = None;
                    if request.confirm {
                        self.wait = delay();
                        return keys::A;
                    }
                    return 0;
                }
                target_direction(current, goal, st.targets.len() as u8)
            }
            Choice::OpponentPrompt(_) => {
                let TacticsPhase::OpponentPrompt { choice: current } = st.phase else {
                    self.request = None;
                    return 0;
                };
                if goal == current {
                    self.request = None;
                    if request.confirm {
                        self.wait = delay();
                        return keys::A;
                    }
                    return 0;
                }
                if goal == 0 { keys::LEFT } else { keys::RIGHT }
            }
            Choice::Distance(_) => {
                let current = st.distance;
                if goal == current {
                    self.request = None;
                    if request.confirm {
                        self.wait = delay();
                        return keys::A;
                    }
                    return 0;
                }
                let count = MAX_DISTANCE - MIN_DISTANCE + 1;
                let steps = (goal + count - current) % count;
                if steps <= count / 2 { keys::LEFT } else { keys::RIGHT }
            }
        };
        if first == direction {
            // Let the direction release and the displayed cursor catch up
            // before computing the next step, including on delayed peers.
            self.wait = delay();
        } else {
            self.first = direction;
        }
        direction
    }
}
