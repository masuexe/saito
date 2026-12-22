//! R6-S01 and R4-B01 reference data shared by the CLI verifier and desktop inspector.
//! Selection and action order are independent inputs to the inspector.

use super::{
    Battle, Error, Input,
    Side::{self, Left, Right},
    Source::{self, Slot},
    Step,
};
use crate::{Catalog, Deck};

pub const START: [u16; 2] = [500, 500];
pub const DECK: [u8; 12] = [200, 4, 31, 52, 6, 36, 68, 8, 30, 85, 4, 9];

pub use super::selection::{OPPONENT_FIRST, Selection};

/// Decoded setup records. Empty records still occur in the selected list.
pub const OPPONENT_IDS: [u8; 11] = [239, 4, 4, 119, 5, 1, 1, 0, 0, 1, 16];

/// Measured immediately before each selection frame, never extrapolated
/// from the previous turn. At frame 3824 the word still reads 0x19BB.
pub const SELECTION_STATES: [u16; 3] = [0xe2ea, 0x8b44, 0xcf97];

pub fn selection(turn: u32) -> Option<Selection> {
    let state = *SELECTION_STATES.get(turn.checked_sub(1)? as usize)?;
    Some(Selection::from_state(state))
}

const fn opponent(index: u8) -> Option<(Side, Source)> {
    let chip_id = OPPONENT_IDS[(index - OPPONENT_FIRST) as usize];
    Some((Right, Source::Record { index, chip_id }))
}

// Frame one follows one warm-up frame after natural entry. Source assignments
// come from turn1-actions.md, round5-turn2-ap.md and navi-ap.md.
// None means the amount must be observed even if the screen names the action.
pub type SampleRow = (u32, [u16; 2], Option<(Side, Source)>);
pub const BASELINE: [SampleRow; 17] = [
    (388, [500, 470], Some((Left, Slot(1)))),
    (936, [470, 470], opponent(12)),
    (1494, [470, 410], Some((Left, Slot(3)))),
    (1866, [470, 460], opponent(14)),
    (2176, [470, 400], Some((Left, Slot(6)))),
    (2832, [440, 400], opponent(11)),
    (3136, [440, 350], None),
    (4139, [410, 350], opponent(13)),
    (4687, [410, 320], Some((Left, Slot(1)))),
    (5245, [410, 260], Some((Left, Slot(3)))),
    (5617, [360, 260], opponent(15)),
    (6175, [360, 200], Some((Left, Slot(6)))),
    (6800, [330, 200], opponent(11)),
    (7136, [330, 150], Some((Left, Slot(0)))),
    (8002, [320, 150], opponent(21)),
    (9068, [320, 60], Some((Left, Slot(2)))),
    (9585, [320, 0], Some((Left, Slot(4)))),
];

// Frame of the first counter change to turns 2 and 3 in the same capture.
const TURNS: [u32; 2] = [3825, 8780];
pub const STEPS: usize = BASELINE.len() + TURNS.len();

fn step_at(frame: u32) -> usize {
    BASELINE.partition_point(|row| row.0 <= frame) + TURNS.partition_point(|&turn| turn <= frame)
}

/// Steps include the start of the trace and both turn boundaries.
pub fn turn_starts() -> [usize; 3] {
    [0, step_at(TURNS[0]), step_at(TURNS[1])]
}

/// First different HP pair and its step, in baseline / swapped order.
pub fn first_difference() -> Option<(usize, [u16; 2], [u16; 2])> {
    Variant::Baseline.rows().zip(Variant::Swap.rows()).find_map(
        |((frame, before, _), (_, after, _))| {
            (before != after).then(|| (step_at(frame), before, after))
        },
    )
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize)]
pub enum Variant {
    #[default]
    #[serde(rename = "R4-S01")]
    Baseline,
    #[serde(rename = "R4-B01")]
    Swap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mismatch {
    Invalid(Error),
    Hp {
        frame: u32,
        expected: [u16; 2],
        actual: [u16; 2],
    },
}

impl Variant {
    pub fn start(self, catalog: &Catalog) -> Result<Battle, Error> {
        let mut slots = DECK;
        if self == Self::Swap {
            slots.swap(2, 4);
        }
        let deck = Deck {
            slots,
            ..Deck::default()
        };
        Battle::new(catalog, [Some(deck), None], START)
    }

    /// The two captures have identical frame numbers. The swap changes
    /// damage on both final hits and HP only between them.
    pub fn rows(self) -> impl Iterator<Item = SampleRow> {
        BASELINE.into_iter().map(move |(frame, mut hp, source)| {
            if self == Self::Swap && frame == 9068 {
                hp = [320, 90];
            }
            (frame, hp, source)
        })
    }

    /// Stop before a divergent action. Advancing a restored snapshot uses its own clock.
    pub fn advance(self, battle: &mut Battle) -> Result<Option<Step>, Mismatch> {
        let Some((frame, hp, action)) = self.rows().find(|row| row.0 > battle.frame()) else {
            return Ok(None);
        };
        if let Some(&turn) = TURNS.iter().find(|&&t| t > battle.frame() && t < frame) {
            return battle
                .apply(turn, Input::NextTurn)
                .map(Some)
                .map_err(Mismatch::Invalid);
        }
        let input = match action {
            Some((actor, source)) => Input::Action(actor, source),
            None => Input::Observe(hp),
        };
        let mut next = battle.clone();
        let step = next.apply(frame, input).map_err(Mismatch::Invalid)?;
        if step.after != hp {
            return Err(Mismatch::Hp {
                frame,
                expected: hp,
                actual: step.after,
            });
        }
        *battle = next;
        Ok(Some(step))
    }
}
