//! R5-S01 (R4-S01 with observed selections) reference data shared by the CLI verifier and the desktop inspector.
//! Selection is a measured property of this trace, independent of action order.

use super::{
    Battle, Error, Input,
    Side::{self, Left, Right},
    Source::{self, Slot},
    Step,
};
use crate::{Catalog, Deck};

pub const START: [u16; 2] = [500, 500];
pub const DECK: [u8; 12] = [200, 4, 31, 52, 6, 36, 68, 8, 30, 85, 4, 9];

/// Decoded setup records. Empty records still occur in the selected list.
pub const OPPONENT_FIRST: u8 = 11;
pub const OPPONENT_IDS: [u8; 11] = [239, 4, 4, 119, 5, 1, 1, 0, 0, 1, 16];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub player_slots: [usize; 3],
    pub opponent_records: [u8; 4],
}

/// Baseline only. Never derive the list for a custom deck from this sample.
pub fn selection(turn: u32) -> Option<Selection> {
    let (player_slots, opponent_records) = match turn {
        1 => ([1, 3, 6], [11, 12, 14, 18]),
        2 => ([1, 3, 6], [11, 13, 15, 19]),
        3 => ([2, 4, 8], [11, 13, 15, 18]),
        _ => return None,
    };
    Some(Selection {
        player_slots,
        opponent_records,
    })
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
