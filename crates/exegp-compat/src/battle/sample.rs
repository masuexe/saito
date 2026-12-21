//! R4-S01 reference data shared by the CLI verifier and the desktop inspector.
//! Only HP changes, their confirmed sources and two measured turn boundaries
//! are recorded here. The opponent deck and routing rules remain unknown.

use super::{
    Battle, Error, Input,
    Side::{self, Left, Right},
    Source::{self, Chip, Slot},
    Step,
};
use crate::{Catalog, Deck};

pub const START: [u16; 2] = [500, 500];
pub const DECK: [u8; 12] = [200, 4, 31, 52, 6, 36, 68, 8, 30, 85, 4, 9];

// Frame one follows one warm-up frame after natural entry. Source assignments
// come from turn1-actions.md, attribution-status.md and navi-ap.md.
// None means the amount must be observed even if the screen names the action.
pub type SampleRow = (u32, [u16; 2], Option<(Side, Source)>);
pub const BASELINE: [SampleRow; 17] = [
    (388, [500, 470], Some((Left, Slot(1)))),
    (936, [470, 470], Some((Right, Chip(4)))),
    (1494, [470, 410], Some((Left, Slot(3)))),
    (1866, [470, 460], Some((Right, Chip(119)))),
    (2176, [470, 400], Some((Left, Slot(6)))),
    (2832, [440, 400], Some((Right, Chip(239)))),
    (3136, [440, 350], None),
    (4139, [410, 350], None),
    (4687, [410, 320], Some((Left, Chip(4)))),
    (5245, [410, 260], Some((Left, Chip(52)))),
    (5617, [360, 260], None),
    (6175, [360, 200], Some((Left, Chip(68)))),
    (6800, [330, 200], None),
    (7136, [330, 150], Some((Left, Slot(0)))),
    (8002, [320, 150], None),
    (9068, [320, 60], Some((Left, Slot(2)))),
    (9585, [320, 0], Some((Left, Slot(4)))),
];

// Frame of the first counter change to turns 2 and 3 in the same capture.
const TURNS: [u32; 2] = [3825, 8780];
pub const STEPS: usize = BASELINE.len() + TURNS.len();

pub fn start(catalog: &Catalog) -> Result<Battle, Error> {
    let deck = Deck {
        slots: DECK,
        ..Deck::default()
    };
    Battle::new(catalog, [Some(deck), None], START)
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

/// Stop before a divergent action. Advancing a restored snapshot uses its own clock.
pub fn advance(battle: &mut Battle) -> Result<Option<Step>, Mismatch> {
    let Some(&(frame, hp, action)) = BASELINE.iter().find(|row| row.0 > battle.frame()) else {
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
