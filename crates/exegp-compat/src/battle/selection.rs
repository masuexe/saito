//! A89J automatic selection (0x08028F44, r3 = 0). A path may include empty
//! records. Action order, Slot-In and the next turn's state are separate.
pub const OPPONENT_FIRST: u8 = 11;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub player_slots: [usize; 3],
    pub opponent_records: [u8; 4],
}

pub(super) fn draw(state: &mut u16) -> u16 {
    *state = state.wrapping_add(0x8d94).wrapping_mul(5).swap_bytes();
    *state
}

fn path(state: &mut u16) -> [u8; 3] {
    let mut slot = 0;
    [1, 2, 3].map(|step| {
        slot += step + (draw(state) & 1) as u8;
        slot
    })
}

/// Physical 2/3/4 grid positions for both decks, before conversion to
/// opponent record numbers. The root, R and L are outside the six draws.
pub fn slot_paths(mut state: u16) -> [[usize; 3]; 2] {
    std::array::from_fn(|_| path(&mut state).map(usize::from))
}

impl Selection {
    /// Read 0x020070F8 immediately before the selection frame. Draws 1..=3
    /// feed the player and 4..=6 feed the opponent. See round6-selection-rule.md.
    pub fn from_state(state: u16) -> Self {
        let [player_slots, [a, b, c]] = slot_paths(state);
        Self {
            player_slots,
            opponent_records: [0, a, b, c].map(|slot| OPPONENT_FIRST + slot as u8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn selection_frame_vectors() {
        for (state, player_slots, opponent_records) in [
            (0xe2ea, [1, 3, 6], [11, 12, 14, 18]),
            (0x8b44, [1, 3, 6], [11, 13, 15, 19]),
            (0xcf97, [2, 4, 8], [11, 13, 15, 18]),
        ] {
            assert_eq!(
                Selection::from_state(state),
                Selection {
                    player_slots,
                    opponent_records
                }
            );
        }
        assert_eq!(Selection::from_state(0).player_slots, [2, 5, 8]);
    }

    #[test]
    fn both_sides_follow_exactly_eight_paths() {
        let expected = BTreeSet::from([
            [1, 3, 6],
            [1, 3, 7],
            [1, 4, 7],
            [1, 4, 8],
            [2, 4, 7],
            [2, 4, 8],
            [2, 5, 8],
            [2, 5, 9],
        ]);
        let mut player = BTreeSet::new();
        let mut opponent = BTreeSet::new();
        for state in 0..=u16::MAX {
            let selection = Selection::from_state(state);
            let [left, right] = slot_paths(state);
            assert_eq!(left, selection.player_slots);
            player.insert(left);
            let [root, a, b, c] = selection.opponent_records;
            assert_eq!(root, 11);
            assert_eq!(right, [a, b, c].map(|record| usize::from(record - root)));
            opponent.insert(right);
        }
        assert_eq!(player, expected);
        assert_eq!(opponent, expected);
    }
}
