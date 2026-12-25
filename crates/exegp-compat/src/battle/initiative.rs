//! A89J pair comparisons for the inspector. Each pair uses the records
//! still active when it is reached. An attempt need not cause HP damage.

use super::{
    Side::{self, Left, Right},
    selection::draw,
};
use crate::Chip;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub hp: u16,
    pub sp: u16,
    pub element: u8,
}

impl From<&Chip> for Record {
    fn from(chip: &Chip) -> Self {
        Self {
            hp: chip.hp,
            sp: chip.sp,
            element: super::effects::effective_element(chip.effect_word),
        }
    }
}

impl Record {
    pub fn eligible(self) -> bool {
        self.hp != 0 && self.sp != 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    Element,
    Speed,
    Tie,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Order {
    Skip,
    Only(Side),
    First(Side, Reason),
    NeedsState,
}

// High nibble of record +0x08. Fire beats wood, wood beats electric,
// electric beats water, and water beats fire. All four beat neutral.
fn advantage(a: u8, b: u8) -> bool {
    matches!((a, b), (1..=4, 0)) || super::hits_weakness(a, b)
}

/// The first pair in the measured setup uses the word left by the eight
/// selection-frame draws. Later comparisons use the advances in turn.rs.
pub fn opening_word(mut before_selection: u16) -> u16 {
    for _ in 0..8 {
        draw(&mut before_selection);
    }
    before_selection
}

/// For a tie supply the word at 0x020070F8 just before this comparison.
/// The comparison reads a copy. Additional draws depend on chip effects.
pub fn compare(left: Record, right: Record, live_word: Option<u16>) -> Order {
    compare_with_skip(left, right, live_word, 1)
}

/// Same as [`compare`], advancing `pre_draws` steps before the tie-break draw
/// (`1` in single-player AI mode after `0x0802EC7C`, `0` in Link/PvP mode).
pub fn compare_with_skip(
    left: Record,
    right: Record,
    live_word: Option<u16>,
    pre_draws: u8,
) -> Order {
    match (left.eligible(), right.eligible()) {
        (false, false) => return Order::Skip,
        (true, false) => return Order::Only(Left),
        (false, true) => return Order::Only(Right),
        (true, true) => {}
    }
    if advantage(left.element, right.element) {
        return Order::First(Left, Reason::Element);
    }
    if advantage(right.element, left.element) {
        return Order::First(Right, Reason::Element);
    }
    match left.sp.cmp(&right.sp) {
        Ordering::Greater => Order::First(Left, Reason::Speed),
        Ordering::Less => Order::First(Right, Reason::Speed),
        Ordering::Equal => {
            let Some(mut word) = live_word else {
                return Order::NeedsState;
            };
            for _ in 0..pre_draws {
                draw(&mut word);
            }
            let side = if draw(&mut word) & 1 == 0 {
                Left
            } else {
                Right
            };
            Order::First(side, Reason::Tie)
        }
    }
}
