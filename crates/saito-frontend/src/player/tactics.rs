//! Translate local Tactics gestures into the same buttons recorded by replays.
use crate::pointer::{PointerEvent, PointerKind, ScreenPointer};
use saito_battle::custom::layer::{Gesture, Target};
use saito_battle::input::keys;
use saito_battle::tactics::{MAX_DISTANCE, MIN_DISTANCE, TacticsPhase, TacticsSideState};
use saito_render::Renderer;
use saito_render::tactics::Choice;

fn index(st: &TacticsSideState, choice: Choice) -> Option<u8> {
    match (st.phase, choice) {
        (TacticsPhase::Target, Choice::Target(obj)) => st.targets.iter().position(|&r| r == obj).map(|i| i as u8),
        (TacticsPhase::Distance, Choice::Distance(d)) => Some(d),
        (TacticsPhase::Target | TacticsPhase::Distance | TacticsPhase::ChipInfo { .. }, Choice::Chip(slot)) => Some(slot),
        (TacticsPhase::ChipInfo { slot, .. }, Choice::CloseChip) => Some(slot),
        _ => None,
    }
}

pub(super) fn active(renderer: &Renderer, st: &TacticsSideState) -> bool {
    renderer.tactics_targets().iter().any(|&(choice, _)| index(st, choice).is_some())
}

pub(super) fn at(renderer: &Renderer, st: &TacticsSideState, x: i32, y: i32) -> Option<Choice> {
    renderer.tactics_targets().iter().find_map(|&(choice, r)| {
        (x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h && index(st, choice).is_some()).then_some(choice)
    })
}

#[derive(Clone, Copy)]
struct Request {
    choice: Choice,
    confirm: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Input {
    request: Option<Request>,
    first: u16,
    wait: u32,
}

impl Input {
    /// The local arrow follows the pointer while the ordinary direction
    /// inputs catch up. The battle and replay still see the same buttons.
    pub(super) fn distance_preview(&self) -> Option<u8> {
        match self.request?.choice {
            Choice::Distance(d) => Some(d),
            _ => None,
        }
    }

    pub(super) fn point(&mut self, pointer: &mut ScreenPointer, e: PointerEvent, st: &TacticsSideState, renderer: &Renderer) {
        let choice = at(renderer, st, e.x.floor() as i32, e.y.floor() as i32);
        // ScreenPointer handles press, slide-off and release. Only the slot
        // identity matters here. No gesture reaches the custom-screen layer.
        let slot = choice.and_then(|c| index(st, c).map(|i| match c {
            Choice::Chip(_) | Choice::CloseChip => Target::Pick(i),
            _ => Target::Slot(i),
        }));
        let gesture = pointer.event(e, |_, _| slot);
        if self.request.is_some_and(|r| r.confirm) {
            return;
        }
        match (gesture, choice) {
            (Some(Gesture::Click(Some(_))), Some(choice)) => self.request = Some(Request { choice, confirm: true }),
            (Some(Gesture::Over(_)), Some(choice @ Choice::Distance(_))) if e.kind == PointerKind::Moved => {
                self.request = Some(Request { choice, confirm: false });
            }
            // Leaving the ruler keeps the last indicated distance, even
            // halfway through a multi-step move.
            _ if e.kind == PointerKind::Cancel => self.request = None,
            _ => {}
        }
    }

    /// R opens the current chip first. Only this request needs to survive
    /// the change of menu so it can step to the clicked slot.
    pub(super) fn switching_chip(&self, slot: u8) -> bool {
        matches!(self.request, Some(Request { choice: Choice::Chip(goal), .. }) if goal != slot)
    }

    /// Only commit this plan when the driver accepts the tick. Tactics
    /// moves on the second held frame and checks A separately from movement.
    pub(super) fn buttons(&mut self, st: &TacticsSideState, held: u16, delay: impl FnOnce() -> u32) -> u16 {
        // A confirms the indicated distance, even if the underlying
        // menu hasn't reached it yet. Other controls take over normally.
        if held == keys::A && let Some(Request { choice: Choice::Distance(_), confirm }) = &mut self.request {
            *confirm = true;
        } else if held != 0 {
            self.request = None;
            self.first = 0;
            self.wait = delay();
            return held;
        }
        if self.wait != 0 {
            self.wait -= 1;
            return 0;
        }
        let first = std::mem::take(&mut self.first);
        let Some(request) = self.request else { return 0 };
        let Some(goal) = index(st, request.choice) else {
            self.request = None;
            return 0;
        };
        let (current, count, forward, back) = match request.choice {
            Choice::CloseChip => {
                self.request = None;
                self.wait = delay();
                return keys::B;
            }
            Choice::Chip(_) => {
                let TacticsPhase::ChipInfo { slot, .. } = st.phase else {
                    self.first = 0;
                    self.wait = delay();
                    return keys::R;
                };
                (slot, 3, keys::RIGHT, keys::LEFT)
            }
            Choice::Target(_) => (st.target_cursor, st.targets.len() as u8, keys::DOWN, keys::UP),
            Choice::Distance(_) => (st.distance, MAX_DISTANCE - MIN_DISTANCE + 1, keys::LEFT, keys::RIGHT),
        };
        if goal == current {
            self.request = None;
            if request.confirm && !matches!(request.choice, Choice::Chip(_)) {
                self.wait = delay();
                return keys::A;
            }
            return 0;
        }
        let steps = (goal + count - current) % count;
        let direction = if steps <= count / 2 { forward } else { back };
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
