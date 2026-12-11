//! Cross-platform IME text & selection synchronization helpers for Slint `TextInput` fields (`S-316`).
//!
//! Slint reports and accepts cursor/anchor offsets in UTF-8 bytes, while Android's `InputConnection` and
//! `InputMethodManager` operate in UTF-16 code units. Keeping the conversion and latest field snapshot in a
//! platform-independent module lets desktop/CI unit tests verify all CJK/emoji boundary cases directly.

use std::sync::Mutex;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FieldSnapshot {
    text: String,
    sel_start_utf16: i32,
    sel_end_utf16: i32,
}

static FIELD: Mutex<FieldSnapshot> = Mutex::new(FieldSnapshot {
    text: String::new(),
    sel_start_utf16: 0,
    sel_end_utf16: 0,
});

/// Convert a UTF-8 byte offset within `text` into a UTF-16 code unit index, clamping to valid char boundaries.
pub(crate) fn utf8_byte_to_utf16(text: &str, byte_offset: i32) -> i32 {
    let target = (byte_offset.max(0) as usize).min(text.len());
    let mut utf16 = 0usize;
    for (idx, ch) in text.char_indices() {
        if idx >= target {
            break;
        }
        utf16 += ch.len_utf16();
    }
    utf16 as i32
}

/// Convert a UTF-16 code unit index within `text` into a UTF-8 byte offset, snapping to the nearest valid char boundary.
pub(crate) fn utf16_to_utf8_byte(text: &str, utf16_offset: i32) -> i32 {
    let target = utf16_offset.max(0) as usize;
    let mut seen = 0usize;
    for (idx, ch) in text.char_indices() {
        if seen >= target {
            return idx as i32;
        }
        let next = seen + ch.len_utf16();
        if target < next {
            // Offset lands inside a surrogate pair: snap cleanly to the start of that scalar.
            return idx as i32;
        }
        seen = next;
    }
    text.len() as i32
}

/// Record the active `TextInput`'s text and UTF-8 `(anchor, cursor)` offsets, and forward changes to Android's IME.
pub(crate) fn sync_selection(text: &str, anchor_byte: i32, cursor_byte: i32) {
    let sel_start_utf16 = utf8_byte_to_utf16(text, anchor_byte);
    let sel_end_utf16 = utf8_byte_to_utf16(text, cursor_byte);
    let changed = {
        let mut guard = FIELD.lock().unwrap_or_else(|e| e.into_inner());
        if guard.text == text && guard.sel_start_utf16 == sel_start_utf16 && guard.sel_end_utf16 == sel_end_utf16 {
            false
        } else {
            guard.text.clear();
            guard.text.push_str(text);
            guard.sel_start_utf16 = sel_start_utf16;
            guard.sel_end_utf16 = sel_end_utf16;
            true
        }
    };
    #[cfg(target_os = "android")]
    if changed {
        crate::activity::sync_input_state(text, sel_start_utf16, sel_end_utf16);
    }
    #[cfg(not(target_os = "android"))]
    let _ = changed;
}

/// Convert a UTF-16 selection range reported by Android's IME (`InputConnection.setSelection`) into UTF-8 byte
/// offsets against the latest synced field text, updating the snapshot to avoid echo feedback loops.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn resolve_utf16_selection(start_utf16: i32, end_utf16: i32) -> (i32, i32) {
    let mut guard = FIELD.lock().unwrap_or_else(|e| e.into_inner());
    let start_byte = utf16_to_utf8_byte(&guard.text, start_utf16);
    let end_byte = utf16_to_utf8_byte(&guard.text, end_utf16);
    guard.sel_start_utf16 = utf8_byte_to_utf16(&guard.text, start_byte);
    guard.sel_end_utf16 = utf8_byte_to_utf16(&guard.text, end_byte);
    (start_byte, end_byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_and_utf16_offsets_roundtrip_for_ascii_cjk_and_emoji() {
        // "草地种子-EXE6": 4 CJK chars (3 bytes each, 1 UTF-16 unit each) + 5 ASCII chars (1 byte, 1 UTF-16 unit).
        let text = "草地种子-EXE6";
        for (char_i, (byte_i, _)) in text.char_indices().enumerate() {
            assert_eq!(utf8_byte_to_utf16(text, byte_i as i32), char_i as i32);
            assert_eq!(utf16_to_utf8_byte(text, char_i as i32), byte_i as i32);
        }
        assert_eq!(utf8_byte_to_utf16(text, text.len() as i32), 9);
        assert_eq!(utf16_to_utf8_byte(text, 9), text.len() as i32);
        // Out-of-range offsets clamp safely.
        assert_eq!(utf16_to_utf8_byte(text, -3), 0);
        assert_eq!(utf16_to_utf8_byte(text, 999), text.len() as i32);

        // Surrogate pair emoji: "A🔥中" -> A(0,0), 🔥(1,1, 4 bytes / 2 UTF-16), 中(5,3, 3 bytes / 1 UTF-16), end(8,4).
        let emoji = "A🔥中";
        assert_eq!(utf8_byte_to_utf16(emoji, 0), 0);
        assert_eq!(utf8_byte_to_utf16(emoji, 1), 1);
        assert_eq!(utf8_byte_to_utf16(emoji, 5), 3);
        assert_eq!(utf8_byte_to_utf16(emoji, 8), 4);
        assert_eq!(utf16_to_utf8_byte(emoji, 0), 0);
        assert_eq!(utf16_to_utf8_byte(emoji, 1), 1);
        assert_eq!(utf16_to_utf8_byte(emoji, 2), 1); // mid-surrogate snaps cleanly to emoji start
        assert_eq!(utf16_to_utf8_byte(emoji, 3), 5);
        assert_eq!(utf16_to_utf8_byte(emoji, 4), 8);
    }

    #[test]
    fn resolve_utf16_selection_maps_against_synced_field() {
        sync_selection("草地种子-EXE6", 0, 17);
        assert_eq!(resolve_utf16_selection(2, 2), (6, 6));
        assert_eq!(resolve_utf16_selection(4, 9), (12, 17));
        sync_selection("", 0, 0);
    }
}
