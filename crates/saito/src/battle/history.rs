//! Recent battle input history for diagnosing command inputs (搓招, `S-236`):
//! records consecutive runs of the local player's joypad bitmask with exact
//! battle tick counts, formatting 8-way directions (including diagonals and
//! simultaneous opposites) and held action buttons.

use saito_battle::input::keys;
use std::collections::VecDeque;

/// Maximum number of recent input entries shown in the on-screen history strip.
pub const MAX_ENTRIES: usize = 8;

/// One contiguous run of identical non-neutral button state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputEntry {
    pub mask: u16,
    pub frames: u16,
}

/// Rolling command-input history for the local player during a live battle.
#[derive(Clone, Debug, Default)]
pub struct InputHistory {
    entries: VecDeque<InputEntry>,
    /// Previous tick's mask (including `0` for neutral so repeated taps split cleanly).
    last_mask: u16,
    /// Set whenever `entries` changed since the last UI sync.
    dirty: bool,
}

impl InputHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all recorded entries (e.g. on battle start, restart, or end).
    pub fn clear(&mut self) {
        let had = !self.entries.is_empty();
        self.entries.clear();
        self.last_mask = 0;
        if had {
            self.dirty = true;
        }
    }

    /// Record `mask` held for `ticks` consecutive battle ticks.
    ///
    /// Neutral (`0`) does not append a row, but separates identical consecutive presses
    /// so double-taps (e.g. `←`, neutral, `←`) appear as two distinct entries.
    pub fn push(&mut self, mask: u16, ticks: u32) {
        if ticks == 0 {
            return;
        }
        let mask = mask & (keys::GBA | keys::EXTRA);
        if mask == 0 {
            self.last_mask = 0;
            return;
        }
        let add = ticks.min(u16::MAX as u32) as u16;
        if mask == self.last_mask
            && let Some(front) = self.entries.front_mut()
        {
            let next = front.frames.saturating_add(add);
            if next != front.frames {
                front.frames = next;
                self.dirty = true;
            }
            return;
        }
        self.entries.push_front(InputEntry { mask, frames: add });
        self.entries.truncate(MAX_ENTRIES);
        self.last_mask = mask;
        self.dirty = true;
    }

    /// Whether the UI model should be refreshed; resets the flag on read.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Entries from newest to oldest.
    #[cfg(test)]
    pub fn entries(&self) -> impl Iterator<Item = &InputEntry> {
        self.entries.iter()
    }

    /// Convert to Slint UI items (newest first).
    pub fn ui_items(&self) -> Vec<saito_ui::InputHistoryItem> {
        self.entries
            .iter()
            .map(|e| saito_ui::InputHistoryItem {
                dir: format_dir(e.mask).into(),
                buttons: format_buttons(e.mask).into(),
                frames: e.frames as i32,
            })
            .collect()
    }
}

/// Format the directional bits of `mask` as an 8-way arrow glyph (or explicit multi-arrow string
/// when opposing directions are held simultaneously, so SOCD / stuck inputs stay visible).
pub fn format_dir(mask: u16) -> &'static str {
    let up = mask & keys::UP != 0;
    let down = mask & keys::DOWN != 0;
    let left = mask & keys::LEFT != 0;
    let right = mask & keys::RIGHT != 0;
    match (up, down, left, right) {
        (false, false, false, false) => "",
        (true, false, false, false) => "↑",
        (false, true, false, false) => "↓",
        (false, false, true, false) => "←",
        (false, false, false, true) => "→",
        (true, false, true, false) => "↖",
        (true, false, false, true) => "↗",
        (false, true, true, false) => "↙",
        (false, true, false, true) => "↘",
        (false, false, true, true) => "←→",
        (true, true, false, false) => "↑↓",
        (true, false, true, true) => "←→↑",
        (false, true, true, true) => "←→↓",
        (true, true, true, false) => "↑↓←",
        (true, true, false, true) => "↑↓→",
        (true, true, true, true) => "←→↑↓",
    }
}

/// Format the non-directional buttons held in `mask`.
pub fn format_buttons(mask: u16) -> String {
    let mut parts = Vec::with_capacity(8);
    for (bit, label) in [
        (keys::A, "A"),
        (keys::B, "B"),
        (keys::X, "X"),
        (keys::Y, "Y"),
        (keys::L, "L"),
        (keys::R, "R"),
        (keys::SELECT, "SEL"),
        (keys::START, "STA"),
    ] {
        if mask & bit != 0 {
            parts.push(label);
        }
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ds_buttons_survive_while_host_shortcuts_stay_out_of_history() {
        let mut history = InputHistory::new();
        history.push(keys::X | keys::Y | keys::B | crate::input::MODERN, 2);
        history.push(keys::X | keys::Y | keys::B, 3);
        let first = *history.entries().next().unwrap();
        assert_eq!(first.frames, 5);
        assert_eq!(first.mask, keys::B | keys::EXTRA);
        assert_eq!(format_buttons(first.mask), "B X Y");
    }

    #[test]
    fn merges_consecutive_ticks_and_splits_across_neutral() {
        let mut h = InputHistory::new();
        h.push(keys::LEFT, 2);
        h.push(keys::LEFT, 3);
        h.push(0, 4);
        h.push(keys::LEFT, 1);
        let got: Vec<_> = h.entries().copied().collect();
        assert_eq!(
            got,
            vec![
                InputEntry { mask: keys::LEFT, frames: 1 },
                InputEntry { mask: keys::LEFT, frames: 5 },
            ]
        );
    }

    #[test]
    fn records_varswrd_diagonal_command_sequence() {
        let mut h = InputHistory::new();
        // Classic VarSwrd command: hold B, then ↓ ↘ → while holding B.
        h.push(keys::B, 8);
        h.push(keys::B | keys::DOWN, 3);
        h.push(keys::B | keys::DOWN | keys::RIGHT, 2);
        h.push(keys::B | keys::RIGHT, 4);
        let items = h.ui_items();
        assert_eq!(items.len(), 4);
        assert_eq!((items[0].dir.as_str(), items[0].buttons.as_str(), items[0].frames), ("→", "B", 4));
        assert_eq!((items[1].dir.as_str(), items[1].buttons.as_str(), items[1].frames), ("↘", "B", 2));
        assert_eq!((items[2].dir.as_str(), items[2].buttons.as_str(), items[2].frames), ("↓", "B", 3));
        assert_eq!((items[3].dir.as_str(), items[3].buttons.as_str(), items[3].frames), ("", "B", 8));
    }

    #[test]
    fn caps_at_max_entries_and_formats_socd() {
        let mut h = InputHistory::new();
        for i in 0..12 {
            let mask = if i % 2 == 0 { keys::A } else { keys::B };
            h.push(mask, 1);
        }
        assert_eq!(h.entries().count(), MAX_ENTRIES);
        assert_eq!(format_dir(keys::LEFT | keys::RIGHT), "←→");
        assert_eq!(format_dir(keys::UP | keys::DOWN), "↑↓");
        assert_eq!(format_buttons(keys::A | keys::R | keys::SELECT), "A R SEL");
        h.clear();
        assert!(h.take_dirty());
        assert_eq!(h.entries().count(), 0);
    }
}
