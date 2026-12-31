//! The player's hands: the keyboard and a gamepad, as the GBA's buttons for the battle and as actions for the
//! menus (docs/app.md §1, "The keys", and §11).
//!
//! The keys come from the window's events before Slint sees them (`main`'s winit hook), read by where they are
//! on the keyboard, whatever its layout, and timestamped as they arrive. The battle's buttons are the player's
//! bindings ([`Bindings`], kept in the settings). The menus' keys are fixed (the arrows, Enter, Esc, Tab: the
//! user tried the keys bound to A and B and went back, "actually z and x for navigation is not very good,
//! enter + esc was fine"), with the keys bound to L and R as their previous and next ([`menu_action`]). A
//! gamepad is read through saito-gamepad and polled each frame ([`Pad::poll`]): its bound buttons for the
//! battle, and its presses as the menus' actions by the same bindings, the buttons bound to A and B confirming
//! and going back ([`Bindings::pad_action`]). On a phone
//! the battle's buttons are drawn under the picture, and the window's touches are theirs ([`TouchPad`]): each
//! finger by itself, so a direction and a button are held together.

use crate::nav::Rect;
use saito_gamepad::{Axis, Button, EventKind, Id};
use saito_battle::input::{Joypad, keys};
use saito_frontend::player::time_of;
use i_slint_backend_winit::winit::event::{ElementState, KeyEvent, MouseButton, TouchPhase};
use i_slint_backend_winit::winit::keyboard::{KeyCode, PhysicalKey};
use web_time::Instant;

/// Quick-Shout (EXE5DS Crisis Shout): a button of the app's own, past the GBA's ten bits, which triggers
/// `Player::ask_shout(settings.quick_shout_tier)` when the local navi is in Danger without needing a microphone.
pub const SHOUT: u16 = 1 << 13;
/// Modern Mode one-button command trigger (app-only bit; resolved into GBA inputs inside `Player::tick`).
pub const MODERN: u16 = 1 << 10;
/// Standalone `B+←` shortcut trigger (app-only bit; 2-charge 60t token bucket in `Player::tick`).
pub const BACK_SPECIAL: u16 = 1 << 11;
/// A party battle's switch to the member the left of the party panel's two buttons names (EXE5 DS's Y, docs/design/
/// exe5ds-map.md §4.2): a button of the app's own, past the GBA's ten bits, which the battle never sees as a button
/// (`crate::battle`'s frame asks the switch of the player: `Player::ask_switch`).
pub const SWITCH_LEFT: u16 = keys::Y;
/// The switch to the member the right button names (EXE5 DS's X).
pub const SWITCH_RIGHT: u16 = keys::X;
/// Both switches.
pub const SWITCHES: u16 = SWITCH_LEFT | SWITCH_RIGHT;

/// The battle's buttons, in the order the settings list them, each with its name in the settings' file: the GBA's,
/// the party battle's two switches ([`SWITCH_LEFT`], [`SWITCH_RIGHT`]), EXE5DS Quick-Shout ([`SHOUT`]), Modern command
/// ([`MODERN`]), and standalone `B+←` ([`BACK_SPECIAL`]).
pub const BUTTONS: [(u16, &str); 15] = [
    (keys::UP, "up"),
    (keys::DOWN, "down"),
    (keys::LEFT, "left"),
    (keys::RIGHT, "right"),
    (keys::A, "a"),
    (keys::B, "b"),
    (keys::L, "l"),
    (keys::R, "r"),
    (keys::START, "start"),
    (keys::SELECT, "select"),
    (SWITCH_LEFT, "switch-left"),
    (SWITCH_RIGHT, "switch-right"),
    (SHOUT, "quick-shout"),
    (MODERN, "modern-command"),
    (BACK_SPECIAL, "back-special"),
];

/// A GBA button's place in [`BUTTONS`].
pub fn button_index(bit: u16) -> usize {
    BUTTONS.iter().position(|(b, _)| *b == bit).unwrap_or(0)
}

/// What a key or a pad's button asks of the menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    /// Enter, Num Enter, Space; the pad's button bound to A (south at first).
    Confirm,
    /// Esc; the pad's button bound to B (west at first).
    Back,
    /// Tab and Shift+Tab.
    NextFocus,
    PreviousFocus,
    /// The keys and the pad's buttons bound to L and R: the game before and after, a tab before and after.
    Previous,
    Next,
    /// Delete or Backspace; the pad's face button left of A's and B's (east at first).
    Delete,
    /// The pad's north button (a screen's second action).
    Alternate,
    /// The pad's button bound to START (Start at first): it shuts the battle's menu it opened, and does nothing
    /// in the app's own menus.
    Menu,
    PageUp,
    PageDown,
    Home,
    End,
}

impl Action {
    /// Whether it repeats while its key or button is held (a move; a choice or a way back is pressed once).
    pub fn repeats(self) -> bool {
        matches!(self, Action::Up | Action::Down | Action::Left | Action::Right | Action::NextFocus | Action::PreviousFocus | Action::PageUp | Action::PageDown)
    }
}

/// A scroll that leaves the focus where it is, as the wheel does (`App::scroll`): the pad's right stick, and Shift
/// with Page Up, Page Down, Home or End ([`scroll_key`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// So far at once, down positive, with no slide (the right stick, each frame it is tilted).
    By(f32),
    /// A page up (-1) or down (1): the view's height less a step, slid there.
    Page(i32),
    Top,
    Bottom,
}

impl Scroll {
    /// What a page leaves in view of the one before it, and the least a page moves.
    pub const STEP: f32 = 56.0;

    /// The menus' moves as a view's scrolls, where a view of the screen's own takes them (`Screen::scroll`): Up and
    /// Down a step, Page Up and Down a page, Home and End to the ends.
    pub fn of(action: Action) -> Option<Scroll> {
        Some(match action {
            Action::Up => Scroll::By(-Self::STEP),
            Action::Down => Scroll::By(Self::STEP),
            Action::PageUp => Scroll::Page(-1),
            Action::PageDown => Scroll::Page(1),
            Action::Home => Scroll::Top,
            Action::End => Scroll::Bottom,
            _ => return None,
        })
    }

    /// Where a view `view` tall, scrolled `at` of the `span` it can be, is scrolled to.
    pub fn to(self, at: f32, span: f32, view: f32) -> f32 {
        let to = match self {
            Scroll::By(by) => at + by,
            Scroll::Page(dir) => at + dir as f32 * (view - Self::STEP).max(Self::STEP),
            Scroll::Top => 0.0,
            Scroll::Bottom => span,
        };
        to.clamp(0.0, span.max(0.0))
    }
}

/// Shift with Page Up, Page Down, Home or End: a scroll ([`Scroll`]). (Without Shift they move the focus.)
pub fn scroll_key(code: KeyCode, shift: bool) -> Option<Scroll> {
    if !shift {
        return None;
    }
    Some(match code {
        KeyCode::PageUp => Scroll::Page(-1),
        KeyCode::PageDown => Scroll::Page(1),
        KeyCode::Home => Scroll::Top,
        KeyCode::End => Scroll::Bottom,
        _ => return None,
    })
}

/// The keys that can be bound, each with its name in the settings' file and its cap in the UI.
const KEYS: &[(KeyCode, &str, &str)] = &[
    (KeyCode::ArrowUp, "ArrowUp", "↑"),
    (KeyCode::ArrowDown, "ArrowDown", "↓"),
    (KeyCode::ArrowLeft, "ArrowLeft", "←"),
    (KeyCode::ArrowRight, "ArrowRight", "→"),
    (KeyCode::KeyA, "KeyA", "A"),
    (KeyCode::KeyB, "KeyB", "B"),
    (KeyCode::KeyC, "KeyC", "C"),
    (KeyCode::KeyD, "KeyD", "D"),
    (KeyCode::KeyE, "KeyE", "E"),
    (KeyCode::KeyF, "KeyF", "F"),
    (KeyCode::KeyG, "KeyG", "G"),
    (KeyCode::KeyH, "KeyH", "H"),
    (KeyCode::KeyI, "KeyI", "I"),
    (KeyCode::KeyJ, "KeyJ", "J"),
    (KeyCode::KeyK, "KeyK", "K"),
    (KeyCode::KeyL, "KeyL", "L"),
    (KeyCode::KeyM, "KeyM", "M"),
    (KeyCode::KeyN, "KeyN", "N"),
    (KeyCode::KeyO, "KeyO", "O"),
    (KeyCode::KeyP, "KeyP", "P"),
    (KeyCode::KeyQ, "KeyQ", "Q"),
    (KeyCode::KeyR, "KeyR", "R"),
    (KeyCode::KeyS, "KeyS", "S"),
    (KeyCode::KeyT, "KeyT", "T"),
    (KeyCode::KeyU, "KeyU", "U"),
    (KeyCode::KeyV, "KeyV", "V"),
    (KeyCode::KeyW, "KeyW", "W"),
    (KeyCode::KeyX, "KeyX", "X"),
    (KeyCode::KeyY, "KeyY", "Y"),
    (KeyCode::KeyZ, "KeyZ", "Z"),
    (KeyCode::Digit0, "Digit0", "0"),
    (KeyCode::Digit1, "Digit1", "1"),
    (KeyCode::Digit2, "Digit2", "2"),
    (KeyCode::Digit3, "Digit3", "3"),
    (KeyCode::Digit4, "Digit4", "4"),
    (KeyCode::Digit5, "Digit5", "5"),
    (KeyCode::Digit6, "Digit6", "6"),
    (KeyCode::Digit7, "Digit7", "7"),
    (KeyCode::Digit8, "Digit8", "8"),
    (KeyCode::Digit9, "Digit9", "9"),
    (KeyCode::Enter, "Enter", "Enter"),
    (KeyCode::NumpadEnter, "NumpadEnter", "Num Enter"),
    (KeyCode::Space, "Space", "Space"),
    (KeyCode::Backspace, "Backspace", "Backspace"),
    (KeyCode::ShiftLeft, "ShiftLeft", "L Shift"),
    (KeyCode::ShiftRight, "ShiftRight", "R Shift"),
    (KeyCode::ControlLeft, "ControlLeft", "L Ctrl"),
    (KeyCode::ControlRight, "ControlRight", "R Ctrl"),
    (KeyCode::AltLeft, "AltLeft", "L Alt"),
    (KeyCode::AltRight, "AltRight", "R Alt"),
    (KeyCode::Comma, "Comma", ","),
    (KeyCode::Period, "Period", "."),
    (KeyCode::Slash, "Slash", "/"),
    (KeyCode::Semicolon, "Semicolon", ";"),
    (KeyCode::Quote, "Quote", "'"),
    (KeyCode::BracketLeft, "BracketLeft", "["),
    (KeyCode::BracketRight, "BracketRight", "]"),
    (KeyCode::Backslash, "Backslash", "\\"),
    (KeyCode::Minus, "Minus", "-"),
    (KeyCode::Equal, "Equal", "="),
    (KeyCode::Backquote, "Backquote", "`"),
    (KeyCode::Numpad0, "Numpad0", "Num 0"),
    (KeyCode::Numpad1, "Numpad1", "Num 1"),
    (KeyCode::Numpad2, "Numpad2", "Num 2"),
    (KeyCode::Numpad3, "Numpad3", "Num 3"),
    (KeyCode::Numpad4, "Numpad4", "Num 4"),
    (KeyCode::Numpad5, "Numpad5", "Num 5"),
    (KeyCode::Numpad6, "Numpad6", "Num 6"),
    (KeyCode::Numpad7, "Numpad7", "Num 7"),
    (KeyCode::Numpad8, "Numpad8", "Num 8"),
    (KeyCode::Numpad9, "Numpad9", "Num 9"),
];

/// The pad's buttons that can be bound, each with its name in the settings' file and its cap in the UI (a face
/// button is drawn by its place, so it has none).
const PAD_BUTTONS: &[(Button, &str, &str)] = &[
    (Button::South, "south", ""),
    (Button::East, "east", ""),
    (Button::West, "west", ""),
    (Button::North, "north", ""),
    (Button::LeftShoulder, "left-shoulder", "L"),
    (Button::RightShoulder, "right-shoulder", "R"),
    (Button::LeftTrigger, "left-trigger", "L2"),
    (Button::RightTrigger, "right-trigger", "R2"),
    (Button::Start, "start", "START"),
    (Button::Back, "back", "SELECT"),
    (Button::DPadUp, "dpad-up", "↑"),
    (Button::DPadDown, "dpad-down", "↓"),
    (Button::DPadLeft, "dpad-left", "←"),
    (Button::DPadRight, "dpad-right", "→"),
    (Button::LeftStick, "left-stick", "L3"),
    (Button::RightStick, "right-stick", "R3"),
    (Button::LeftPaddle1, "left-paddle-1", "P1"),
    (Button::RightPaddle1, "right-paddle-1", "P2"),
    (Button::LeftPaddle2, "left-paddle-2", "P3"),
    (Button::RightPaddle2, "right-paddle-2", "P4"),
];

/// The mouse buttons that can be bound, each with its name in the settings' file and its cap in the UI.
const MOUSE_BUTTONS: &[(MouseButton, &str, &str)] = &[
    (MouseButton::Left, "MouseLeft", "M1"),
    (MouseButton::Right, "MouseRight", "M2"),
    (MouseButton::Middle, "MouseMiddle", "M3"),
    (MouseButton::Back, "MouseBack", "M4"),
    (MouseButton::Forward, "MouseForward", "M5"),
];

/// A keyboard or mouse binding for a battle button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyBind {
    Key(KeyCode),
    Mouse(MouseButton),
}

impl From<KeyCode> for KeyBind {
    fn from(key: KeyCode) -> KeyBind {
        KeyBind::Key(key)
    }
}

impl From<MouseButton> for KeyBind {
    fn from(button: MouseButton) -> KeyBind {
        KeyBind::Mouse(button)
    }
}

/// A bindable key by its name in the settings' file.
pub fn key_named(name: &str) -> Option<KeyCode> {
    KEYS.iter().find(|(_, n, _)| *n == name).map(|(k, _, _)| *k)
}

/// A key's name in the settings' file, if it can be bound.
pub fn key_name(key: KeyCode) -> Option<&'static str> {
    KEYS.iter().find(|(k, _, _)| *k == key).map(|(_, n, _)| *n)
}

/// A key's cap, as the UI shows it.
pub fn key_cap(key: KeyCode) -> &'static str {
    match key {
        // (Esc can't be bound: it is a menu's fallback for going back, and asks a binding to stop.)
        KeyCode::Escape => "Esc",
        _ => KEYS.iter().find(|(k, _, _)| *k == key).map_or("?", |(_, _, c)| *c),
    }
}

/// A bindable mouse button by its name in the settings' file.
pub fn mouse_named(name: &str) -> Option<MouseButton> {
    MOUSE_BUTTONS.iter().find(|(_, n, _)| *n == name).map(|(b, _, _)| *b)
}

/// A mouse button's name in the settings' file, if it can be bound.
pub fn mouse_name(button: MouseButton) -> Option<&'static str> {
    MOUSE_BUTTONS.iter().find(|(b, _, _)| *b == button).map(|(_, n, _)| *n)
}

/// A mouse button's cap, as the UI shows it.
pub fn mouse_cap(button: MouseButton) -> &'static str {
    MOUSE_BUTTONS.iter().find(|(b, _, _)| *b == button).map_or("?", |(_, _, c)| *c)
}

/// A keyboard key or mouse button by its name in the settings' file.
pub fn bind_named(name: &str) -> Option<KeyBind> {
    key_named(name).map(KeyBind::Key).or_else(|| mouse_named(name).map(KeyBind::Mouse))
}

/// A binding's name in the settings' file, if it can be bound.
pub fn bind_name(bind: KeyBind) -> Option<&'static str> {
    match bind {
        KeyBind::Key(k) => key_name(k),
        KeyBind::Mouse(b) => mouse_name(b),
    }
}

/// A binding's cap, as the UI shows it.
pub fn bind_cap(bind: KeyBind) -> &'static str {
    match bind {
        KeyBind::Key(k) => key_cap(k),
        KeyBind::Mouse(b) => mouse_cap(b),
    }
}

pub fn pad_named(name: &str) -> Option<Button> {
    PAD_BUTTONS.iter().find(|(_, n, _)| *n == name).map(|(b, _, _)| *b)
}

pub fn pad_name(button: Button) -> Option<&'static str> {
    PAD_BUTTONS.iter().find(|(b, _, _)| *b == button).map(|(_, n, _)| *n)
}

/// A pad button's cap (empty for a face button, which is drawn by its place).
pub fn pad_cap(button: Button) -> &'static str {
    PAD_BUTTONS.iter().find(|(b, _, _)| *b == button).map_or("?", |(_, _, c)| *c)
}

/// The battle's buttons: the key (or mouse button) and the pad button of each of [`BUTTONS`], in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    pub keys: [KeyBind; 15],
    pub pad: [Button; 15],
}

impl Default for Bindings {
    /// The arrows move; Z is A, X is B, A is L, S is R; Enter is START, Backspace is SELECT; C and V switch to the
    /// party panel's left and right buttons' members (EXE5 DS's Y and X: X is B's here); B triggers EXE5DS Quick-Shout;
    /// D triggers Modern Mode command; F triggers standalone B+← shortcut.
    /// On a pad, as a Nintendo pad's face buttons lie: the D-pad, the east button A, the south button B, the shoulders,
    /// Start and Back; the west and north buttons switch, left and right; right stick (R3) triggers Quick-Shout;
    /// left stick (L3) triggers Modern command; P1 triggers B+←.
    fn default() -> Bindings {
        Bindings {
            keys: [
                KeyBind::Key(KeyCode::ArrowUp),
                KeyBind::Key(KeyCode::ArrowDown),
                KeyBind::Key(KeyCode::ArrowLeft),
                KeyBind::Key(KeyCode::ArrowRight),
                KeyBind::Key(KeyCode::KeyZ),
                KeyBind::Key(KeyCode::KeyX),
                KeyBind::Key(KeyCode::KeyA),
                KeyBind::Key(KeyCode::KeyS),
                KeyBind::Key(KeyCode::Enter),
                KeyBind::Key(KeyCode::Backspace),
                KeyBind::Key(KeyCode::KeyC),
                KeyBind::Key(KeyCode::KeyV),
                KeyBind::Key(KeyCode::KeyB),
                KeyBind::Key(KeyCode::KeyD),
                KeyBind::Key(KeyCode::KeyF),
            ],
            pad: [
                Button::DPadUp,
                Button::DPadDown,
                Button::DPadLeft,
                Button::DPadRight,
                Button::East,
                Button::South,
                Button::LeftShoulder,
                Button::RightShoulder,
                Button::Start,
                Button::Back,
                Button::West,
                Button::North,
                Button::RightStick,
                Button::LeftStick,
                Button::LeftPaddle1,
            ],
        }
    }
}

impl Bindings {
    /// The GBA button a key is bound to.
    pub fn of_key(&self, key: KeyCode) -> Option<u16> {
        self.keys.iter().position(|k| *k == KeyBind::Key(key)).map(|i| BUTTONS[i].0)
    }

    /// The GBA button a mouse button is bound to.
    pub fn of_mouse(&self, button: MouseButton) -> Option<u16> {
        self.keys.iter().position(|k| *k == KeyBind::Mouse(button)).map(|i| BUTTONS[i].0)
    }

    pub(crate) fn of_pad(&self, button: Button) -> u16 {
        self.pad.iter().position(|b| *b == button).map_or(0, |i| BUTTONS[i].0)
    }

    /// The key or mouse binding for a GBA button.
    pub fn key(&self, bit: u16) -> KeyBind {
        self.keys[button_index(bit)]
    }

    /// The pad's button bound to a GBA button.
    pub fn pad_button(&self, bit: u16) -> Button {
        self.pad[button_index(bit)]
    }

    /// The pad's button that confirms in the menus: the one bound to A, unless that is a direction of the
    /// D-pad (the menus' own) or bound twice: then the east button (A's at first).
    pub fn confirm_button(&self) -> Button {
        self.menu_button(keys::A).unwrap_or(Button::East)
    }

    /// The pad's button that goes back in the menus: the one bound to B, else the south button (B's at first).
    pub fn back_button(&self) -> Button {
        self.menu_button(keys::B).unwrap_or(Button::South)
    }

    /// The pad's button that deletes in the menus (a build, a chip from its slot): the west or the east face
    /// button, whichever doesn't confirm or go back.
    pub fn delete_button(&self) -> Button {
        let taken = [self.confirm_button(), self.back_button()];
        if taken.contains(&Button::East) { Button::West } else { Button::East }
    }

    fn menu_button(&self, bit: u16) -> Option<Button> {
        let button = self.pad_button(bit);
        let direction = matches!(button, Button::DPadUp | Button::DPadDown | Button::DPadLeft | Button::DPadRight);
        (!direction && self.pad.iter().filter(|b| **b == button).count() == 1).then_some(button)
    }

    /// What a pad's button asks of the menus: the D-pad moves; the buttons bound to A, B, L, R and START are
    /// confirm, back, previous, next and the menu (`Action::Menu`); of the rest, north is a screen's second
    /// action and the face button left of A and B deletes.
    pub fn pad_action(&self, button: Button) -> Option<Action> {
        Some(match button {
            Button::DPadUp => Action::Up,
            Button::DPadDown => Action::Down,
            Button::DPadLeft => Action::Left,
            Button::DPadRight => Action::Right,
            _ if button == self.confirm_button() => Action::Confirm,
            _ if button == self.back_button() => Action::Back,
            _ if button == self.delete_button() => Action::Delete,
            _ => match self.of_pad(button) {
                keys::L => Action::Previous,
                keys::R => Action::Next,
                keys::START => Action::Menu,
                _ if button == Button::North => Action::Alternate,
                _ => return None,
            },
        })
    }

    /// Bind `key` (or mouse button) to the GBA button at `index`; the button that had it takes the binding this one had.
    pub fn bind_key(&mut self, index: usize, key: impl Into<KeyBind>) {
        let key = key.into();
        if let Some(other) = self.keys.iter().position(|k| *k == key) {
            self.keys[other] = self.keys[index];
        }
        self.keys[index] = key;
    }

    /// Bind a pad's `button` to the GBA button at `index`, as [`Bindings::bind_key`].
    pub fn bind_pad(&mut self, index: usize, button: Button) {
        if let Some(other) = self.pad.iter().position(|b| *b == button) {
            self.pad[other] = self.pad[index];
        }
        self.pad[index] = button;
    }
}

/// A key pressed, as a screen may want it for itself (`Screen::key`): where it is on the keyboard, what it
/// types, and whether it is the system's repeat of a key held.
pub struct KeyPress {
    pub code: KeyCode,
    pub text: Option<String>,
    pub repeat: bool,
    pub shift: bool,
    /// Ctrl or Cmd/Super is held (without Alt): an editor shortcut chord.
    pub primary: bool,
}

/// How the footer's hints draw a pad's button: a face button by its place, START and SELECT by their caps,
/// a shoulder as the shoulders.
pub fn pad_face(button: Button) -> saito_ui::PadButton {
    use saito_ui::PadButton;
    match button {
        Button::South => PadButton::South,
        Button::East => PadButton::East,
        Button::West => PadButton::West,
        Button::North => PadButton::North,
        Button::Start => PadButton::Start,
        Button::Back => PadButton::Select,
        Button::LeftShoulder | Button::RightShoulder => PadButton::Shoulders,
        Button::LeftTrigger => PadButton::LeftTrigger,
        Button::RightTrigger => PadButton::RightTrigger,
        Button::DPadUp | Button::DPadDown | Button::DPadLeft | Button::DPadRight => PadButton::Move,
        _ => PadButton::None,
    }
}

/// The menus' fixed keys: the arrows, Enter, Num Enter and Space confirm, Esc goes back, Tab and Shift+Tab,
/// Delete and Backspace, Page Up and Down, Home and End. Whatever is bound, a binding can't take them.
fn fixed_action(code: KeyCode, shift: bool) -> Option<Action> {
    Some(match code {
        KeyCode::ArrowUp => Action::Up,
        KeyCode::ArrowDown => Action::Down,
        KeyCode::ArrowLeft => Action::Left,
        KeyCode::ArrowRight => Action::Right,
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Action::Confirm,
        KeyCode::Escape | KeyCode::BrowserBack => Action::Back,
        KeyCode::Tab if shift => Action::PreviousFocus,
        KeyCode::Tab => Action::NextFocus,
        KeyCode::Delete | KeyCode::Backspace => Action::Delete,
        KeyCode::PageUp => Action::PageUp,
        KeyCode::PageDown => Action::PageDown,
        KeyCode::Home => Action::Home,
        KeyCode::End => Action::End,
        _ => return None,
    })
}

/// What a key asks of the menus: their fixed keys first ([`fixed_action`]), then the keys bound to L and R
/// as previous and next. (The keys bound to A and B are nothing to the menus: the user, "actually z and x for
/// navigation is not very good, enter + esc was fine".) A text field being typed in takes its keys before this
/// (`App::key`).
pub fn menu_action(code: KeyCode, shift: bool, bindings: &Bindings) -> Option<Action> {
    if let Some(action) = fixed_action(code, shift) {
        return Some(action);
    }
    match bindings.of_key(code) {
        Some(keys::L) => Some(Action::Previous),
        Some(keys::R) => Some(Action::Next),
        _ => None,
    }
}

/// The keys and mouse buttons held, as GBA buttons, and when each press came (for the latency figures).
#[derive(Default)]
pub struct Keys {
    pub held: u16,
    /// The second local GP player uses U/I only when not claimed by the GBA bindings.
    pub gp_p2_held: u16,
    /// Battle buttons currently held via bound mouse buttons (kept separate from `held` so opening the custom
    /// screen can cleanly release mouse-bound battle inputs without disturbing held keyboard keys).
    pub mouse_held: u16,
    /// The presses since the last tick, when each came.
    pub pressed: Vec<Instant>,
    /// Tab is held: in an online match, both builds show while it is (no button is bound to it).
    pub tab: bool,
    /// The key held that repeats in the menus (a move, a scroll), on the app's clock (`App::repeat_key`).
    pub moving: Held<KeyCode>,
}

impl Keys {
    /// A key event of the window: the GBA button it is bound to, held or let go. (The buttons are followed
    /// whatever has the keys, so none sticks.) The button, if it was newly pressed.
    #[allow(dead_code)]
    pub fn event(&mut self, bindings: &Bindings, event: &KeyEvent, at: Instant) -> Option<u16> {
        let PhysicalKey::Code(code) = event.physical_key else { return None };
        self.key(bindings, code, event.state == ElementState::Pressed, event.repeat, at)
    }

    /// [`Keys::event`], of a key's parts.
    pub fn key(&mut self, bindings: &Bindings, code: KeyCode, pressed: bool, repeat: bool, at: Instant) -> Option<u16> {
        if code == KeyCode::Tab {
            self.tab = pressed;
        }
        let Some(bit) = bindings.of_key(code) else {
            let shoulder = match code {
                KeyCode::KeyU => keys::R,
                KeyCode::KeyI => keys::L,
                _ => return None,
            };
            if pressed {
                self.gp_p2_held |= shoulder;
            } else {
                self.gp_p2_held &= !shoulder;
            }
            return None;
        };
        if !pressed {
            self.held &= !bit;
            return None;
        }
        let fresh = !repeat && self.held & bit == 0;
        if fresh {
            self.pressed.push(at);
        }
        self.held |= bit;
        fresh.then_some(bit)
    }

    /// A mouse button event during real-time battle: the bound GBA button, held or let go.
    pub fn mouse(&mut self, bindings: &Bindings, button: MouseButton, pressed: bool, at: Instant) -> Option<u16> {
        let bit = bindings.of_mouse(button)?;
        if !pressed {
            self.mouse_held &= !bit;
            return None;
        }
        let fresh = self.mouse_held & bit == 0;
        if fresh {
            self.pressed.push(at);
        }
        self.mouse_held |= bit;
        fresh.then_some(bit)
    }

    /// Release all mouse-bound battle buttons (when the custom screen opens or battle loses focus).
    pub fn release_mouse(&mut self) {
        self.mouse_held = 0;
    }

    /// Every key let go (the window lost the keyboard, the bindings changed).
    pub fn release(&mut self) {
        self.held = 0;
        self.gp_p2_held = 0;
        self.mouse_held = 0;
        self.tab = false;
        self.moving.stop();
    }
}

/// A move held in the menus (a key, a pad's direction), repeated on the app's own clock as the game's menus repeat
/// a held button (`Joypad`): after 16 of its frames, then every 5th (some 268 ms, then every 84). The system's
/// repeat of a key isn't used there: it may be far quicker (macOS's quickest is every 30 ms), and each move
/// sounds the cursor, which ran together.
pub struct Held<T> {
    /// What is held, and when it next repeats.
    held: Option<(T, Instant)>,
}

impl<T> Default for Held<T> {
    fn default() -> Held<T> {
        Held { held: None }
    }
}

impl<T: Copy + PartialEq> Held<T> {
    /// `what` was pressed at `now`: it is the one held.
    pub fn start(&mut self, what: T, now: Instant) {
        self.held = Some((what, now + time_of(Joypad::REPEAT_DELAY.into())));
    }

    /// Nothing is held.
    pub fn stop(&mut self) {
        self.held = None;
    }

    /// `what` was let go: nothing is held, if it was the one.
    pub fn let_go(&mut self, what: T) {
        if self.held.is_some_and(|(held, _)| held == what) {
            self.held = None;
        }
    }

    /// What repeats at `now`, if it's time. (The repeats keep their beat from the press, not from the frame that
    /// last repeated, so a display whose frames don't divide it doesn't slow it; after a stall they start again
    /// from `now` rather than catching up.)
    pub fn due(&mut self, now: Instant) -> Option<T> {
        let (what, next) = self.held.as_mut()?;
        if now < *next {
            return None;
        }
        let every = time_of(Joypad::REPEAT_PERIOD.into());
        *next = if now >= *next + every { now + every } else { *next + every };
        Some(*what)
    }
}

/// How far the right stick is tilted before it scrolls, and how fast it scrolls tilted all the way (units a
/// second). Between, the speed grows as the square of the tilt past the dead zone, for fine control near it.
const TILT_DEAD: f32 = 0.2;
const TILT_SPEED: f32 = 1600.0;

/// What the pads did since the last poll.
#[derive(Default)]
pub struct PadEvents {
    /// The menus' actions, in order.
    pub actions: Vec<Action>,
    /// The buttons pressed (the settings' binding takes the first).
    pub buttons: Vec<Button>,
    /// The GBA buttons newly pressed, as bound.
    pub pressed: u16,
    /// When the first press came.
    pub at: Option<Instant>,
}

/// The gamepads, through saito-gamepad. Every pad plays the one player, unless practice's dummy has the second
/// ([`Pad::apart`]).
#[derive(Default)]
pub struct Pad {
    /// The buttons held, as pad buttons, by the pad holding them (the bindings may change under them).
    down: Vec<(Id, Button)>,
    /// Each pad's left stick: where it is, and the directions it holds as GBA buttons.
    sticks: Vec<(Id, (f32, f32), u16)>,
    /// Each pad's right stick, up and down (up negative): it scrolls ([`Pad::scroll_speed`]).
    tilts: Vec<(Id, f32)>,
    /// The pads, in the order they were first used (a pad is known by its first event).
    pads: Vec<Id>,
    /// The second pad is practice's dummy's (its Action "a second pad"): its buttons aren't the player's, and
    /// its presses don't reach the menus.
    pub apart: bool,
    /// Whether the player has actively used a non-dummy gamepad (cleared if all player pads disconnect or
    /// the player switches back to keyboard/touch in battle, `S-236`).
    active: bool,
    /// The direction held in the menus.
    repeat: Held<Action>,
}

impl Pad {
    /// Start reading gamepads: on the thread that polls them (the UI's).
    pub fn start() -> Pad {
        saito_gamepad::init("saito");
        Pad::default()
    }

    /// Whether `id` is the dummy's pad: the second used, while it is apart.
    fn dummys(&self, id: Id) -> bool {
        self.apart && self.pads.get(1) == Some(&id)
    }

    /// What the pads `of` hold, as `bindings` has them; the left stick moves whatever is bound.
    fn held_by(&self, bindings: &Bindings, of: impl Fn(Id) -> bool) -> u16 {
        let sticks = self.sticks.iter().filter(|(id, ..)| of(*id)).fold(0, |held, (.., at)| held | at);
        self.down.iter().filter(|(id, _)| of(*id)).fold(sticks, |held, (_, b)| held | bindings.of_pad(*b))
    }

    /// The GBA buttons the player's pads hold, as `bindings` has them; the left stick moves whatever is bound.
    pub fn held(&self, bindings: &Bindings) -> u16 {
        self.held_by(bindings, |id| !self.dummys(id))
    }

    /// Whether a player gamepad is currently active (used recently and still connected).
    pub fn active(&self) -> bool {
        self.active
    }

    /// Mark the player as no longer using a gamepad (e.g. switched back to keyboard/touch during battle).
    pub fn deactivate(&mut self) {
        self.active = false;
    }

    /// How fast the player's pads' right sticks scroll, in units a second (down positive; the one tilted
    /// furthest), or None while none is past its dead zone.
    pub fn scroll_speed(&self) -> Option<f32> {
        let tilt = self.tilts.iter().filter(|(id, _)| !self.dummys(*id)).map(|(_, y)| *y).max_by(|a, b| a.abs().total_cmp(&b.abs()))?;
        let past = ((tilt.abs() - TILT_DEAD) / (1.0 - TILT_DEAD)).min(1.0);
        (past > 0.0).then(|| tilt.signum() * past * past * TILT_SPEED)
    }

    /// The GBA buttons practice's dummy's pad holds, while there is one (the second used, while it is apart).
    pub fn second(&self, bindings: &Bindings) -> Option<u16> {
        let id = *self.pads.get(1).filter(|_| self.apart)?;
        Some(self.held_by(bindings, |of| of == id))
    }

    /// Take what the pads did since the last poll (the dummy's pad's presses aren't the menus').
    pub fn poll(&mut self, bindings: &Bindings, now: Instant) -> PadEvents {
        self.poll_events(bindings, now, std::iter::from_fn(saito_gamepad::next_event))
    }

    fn poll_events(&mut self, bindings: &Bindings, now: Instant, events: impl IntoIterator<Item = saito_gamepad::Event>) -> PadEvents {
        let mut out = PadEvents::default();
        for event in events {
            let id = event.id;
            if !matches!(event.kind, EventKind::Disconnected) && !self.pads.contains(&id) {
                self.pads.push(id);
            }
            let dummys = self.dummys(id);
            // Separate press and release thresholds keep a half-held trigger
            // from repeatedly firing a shortcut or binding the next control.
            let kind = match event.kind {
                EventKind::AxisMotion { axis: axis @ (Axis::TriggerLeft | Axis::TriggerRight), value } => {
                    let button = if axis == Axis::TriggerLeft { Button::LeftTrigger } else { Button::RightTrigger };
                    match self.down.contains(&(id, button)) {
                        false if value >= 0.5 => EventKind::ButtonDown(button),
                        true if value <= 0.3 => EventKind::ButtonUp(button),
                        _ => continue,
                    }
                }
                kind => kind,
            };
            match kind {
                EventKind::ButtonDown(button) => {
                    if !self.down.contains(&(id, button)) {
                        self.down.push((id, button));
                    }
                    if dummys {
                        continue;
                    }
                    self.active = true;
                    out.at.get_or_insert(now);
                    out.buttons.push(button);
                    out.pressed |= bindings.of_pad(button);
                    let Some(action) = bindings.pad_action(button) else { continue };
                    out.actions.push(action);
                    if matches!(action, Action::Up | Action::Down | Action::Left | Action::Right) {
                        self.repeat.start(action, now);
                    }
                }
                EventKind::ButtonUp(button) => {
                    self.down.retain(|d| *d != (id, button));
                    if !dummys && matches!(button, Button::DPadUp | Button::DPadDown | Button::DPadLeft | Button::DPadRight) {
                        self.repeat.stop();
                    }
                }
                EventKind::AxisMotion { axis: Axis::RightY, value } => {
                    if !dummys && value.abs() > TILT_DEAD {
                        self.active = true;
                    }
                    match self.tilts.iter_mut().find(|(of, _)| *of == id) {
                        Some((_, at)) => *at = value,
                        None => self.tilts.push((id, value)),
                    }
                }
                EventKind::AxisMotion { axis, value } => {
                    let at = match self.sticks.iter().position(|(of, ..)| *of == id) {
                        Some(at) => at,
                        None => {
                            self.sticks.push((id, (0.0, 0.0), 0));
                            self.sticks.len() - 1
                        }
                    };
                    let (_, stick_at, stick) = &mut self.sticks[at];
                    match axis {
                        Axis::LeftX => stick_at.0 = value,
                        // (Up is negative.)
                        Axis::LeftY => stick_at.1 = value,
                        _ => continue,
                    }
                    let was = *stick;
                    *stick = 0;
                    for (at, minus, plus) in [(stick_at.0, keys::LEFT, keys::RIGHT), (stick_at.1, keys::UP, keys::DOWN)] {
                        if at < -0.5 {
                            *stick |= minus;
                        } else if at > 0.5 {
                            *stick |= plus;
                        }
                    }
                    let (now_held, fresh) = (*stick, *stick & !was);
                    if dummys {
                        continue;
                    }
                    if now_held != 0 {
                        self.active = true;
                    }
                    if fresh != 0 {
                        out.at.get_or_insert(now);
                        out.pressed |= fresh;
                        let action = match fresh {
                            keys::UP => Action::Up,
                            keys::DOWN => Action::Down,
                            keys::LEFT => Action::Left,
                            _ => Action::Right,
                        };
                        out.actions.push(action);
                        self.repeat.start(action, now);
                    } else if now_held == 0 && was != 0 {
                        self.repeat.stop();
                    }
                }
                EventKind::Disconnected => {
                    self.down.retain(|(of, _)| *of != id);
                    self.sticks.retain(|(of, ..)| *of != id);
                    self.tilts.retain(|(of, _)| *of != id);
                    self.pads.retain(|of| *of != id);
                    if !dummys {
                        self.repeat.stop();
                    }
                    if self.pads.iter().all(|&of| self.dummys(of)) {
                        self.active = false;
                    }
                }
                EventKind::Connected => {}
            }
        }
        // A direction held repeats, as a key does.
        if let Some(action) = self.repeat.due(now) {
            out.actions.push(action);
        }
        out
    }
}

/// The on-screen pad (a phone, in battle): where its buttons are, and which finger holds which.
///
/// Slint's `TouchArea` follows one pointer, so the pad takes the window's touch events itself, before Slint
/// (`main`'s winit hook): a finger that comes down on a button is the pad's until it lifts, holds the button
/// under it, and holds another as it slides onto it (a thumb rolling from Left to Down). Initial touches must
/// land on an actual button (or the D-pad's neutral center cross) so tapping blank diagonal space never fires
/// a ghost direction (`S-174`); once a finger is on the D-pad, sliding across the diagonal corners rolls
/// smoothly between directions, and in the very middle it holds none.
#[derive(Clone, Copy)]
struct TouchFinger {
    id: u64,
    button: Option<u8>,
    on_dpad: bool,
}

#[derive(Default)]
pub struct TouchPad {
    /// Each button's place in the window, in units: a GBA button's bit number, and its rectangle (the UI says
    /// them as it lays the pad out).
    keys: Vec<(u8, Rect)>,
    /// Each finger on the pad, by the system's number for it, the button under it (none: between two), and
    /// whether it is currently rolling on the D-pad.
    fingers: Vec<TouchFinger>,
    /// The buttons that give way, by bit (`TouchPad::give_way`): hidden, they take no finger.
    away: u16,
}

impl TouchPad {
    /// The mouse, as one more finger (the pad clicked on a desktop).
    pub const MOUSE: u64 = u64::MAX;
    /// How far outside a button a sliding finger still holds it.
    const REACH: f32 = 8.0;
    /// Tighter forgiveness on initial touch-down so adjacent controls (12 units apart) never overlap and blank
    /// gaps around keys do not trigger false presses (`S-174`).
    const DOWN_REACH: f32 = 4.0;
    /// The directions' bits: right, left, up, down.
    const DIRECTIONS: [u8; 4] = [4, 5, 6, 7];
    const DIRECTIONS_MASK: u16 = (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7);
    /// Circular face buttons (`A`, `B`), which use radial hit-testing to match their round visual bounds.
    const ROUND_BUTTONS: [u8; 2] = [0, 1];

    /// The UI laid a button out at `rect`.
    pub fn place(&mut self, button: u8, rect: Rect) {
        // Hidden HUD buttons report an empty rectangle. Remove it before hit testing
        // expands the target by DOWN_REACH, or the top-left corner still fires it.
        if rect.w <= 0.0 || rect.h <= 0.0 {
            self.keys.retain(|&(b, _)| b != button);
            for finger in &mut self.fingers {
                if finger.button == Some(button) {
                    finger.button = None;
                }
            }
            return;
        }
        match self.keys.iter_mut().find(|(b, _)| *b == button) {
            Some(key) => key.1 = rect,
            None => self.keys.push((button, rect)),
        }
    }

    /// Where a button is, if the UI has said.
    pub fn rect(&self, button: u8) -> Option<Rect> {
        self.keys.iter().find(|(b, _)| *b == button).map(|(_, r)| *r)
    }

    /// The square the four directions make, if all four are laid out.
    fn directions(&self) -> Option<Rect> {
        let rects: Vec<Rect> = TouchPad::DIRECTIONS.iter().filter_map(|b| self.rect(*b)).collect();
        if rects.len() < 4 {
            return None;
        }
        let (x, y) = (rects.iter().map(|r| r.x).fold(f32::MAX, f32::min), rects.iter().map(|r| r.y).fold(f32::MAX, f32::min));
        let (right, bottom) = (rects.iter().map(Rect::right).fold(f32::MIN, f32::max), rects.iter().map(Rect::bottom).fold(f32::MIN, f32::max));
        Some(Rect { x, y, w: right - x, h: bottom - y })
    }

    /// The neutral middle cell of the D-pad's `+` cross (between UP, DOWN, LEFT, RIGHT).
    fn dpad_center(&self) -> Option<Rect> {
        let up = self.rect(6)?;
        let left = self.rect(5)?;
        let right = self.rect(4)?;
        let down = self.rect(7)?;
        let x = left.right().min(up.x);
        let r = right.x.max(up.right());
        let y = up.bottom().min(left.y);
        let b = down.y.max(left.bottom());
        (r > x && b > y).then_some(Rect { x, y, w: r - x, h: b - y })
    }

    fn hit_key(button: u8, r: &Rect, x: f32, y: f32, reach: f32) -> Option<f32> {
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        if Self::ROUND_BUTTONS.contains(&button) {
            let radius = r.w.min(r.h) / 2.0 + reach;
            let dist = (x - cx).hypot(y - cy);
            (dist <= radius).then_some(dist)
        } else {
            (x >= r.x - reach && x < r.right() + reach && y >= r.y - reach && y < r.bottom() + reach)
                .then(|| (x - cx).abs() + (y - cy).abs())
        }
    }

    fn dpad_sector(square: &Rect, x: f32, y: f32) -> Option<u8> {
        let (dx, dy) = (x - (square.x + square.w / 2.0), y - (square.y + square.h / 2.0));
        // (The middle sixth holds none: a thumb at rest there isn't pressing a direction.)
        if dx.abs().max(dy.abs()) < square.w.min(square.h) / 12.0 {
            return None;
        }
        Some(if dx.abs() > dy.abs() { if dx > 0.0 { 4 } else { 5 } } else if dy < 0.0 { 6 } else { 7 })
    }

    /// What is at a point: nothing of the pad's (`None`), or the pad's, with the button there if there is one.
    /// The buttons in `away` (by bit) give way to what is under them (a phone held sideways: its directions, L, R
    /// and SELECT over the custom screen's window while it is open): they take no finger, and a finger on one lets it
    /// go.
    pub fn give_way(&mut self, away: u16) {
        self.away = away;
        for f in &mut self.fingers {
            if f.button.is_some_and(|b| away >> b & 1 != 0) {
                f.button = None;
            }
            if f.on_dpad && away & Self::DIRECTIONS_MASK != 0 {
                f.on_dpad = false;
            }
        }
    }

    fn hit_any_key(&self, x: f32, y: f32, reach: f32) -> Option<(u8, bool)> {
        let dpad_away = self.away & Self::DIRECTIONS_MASK != 0;
        self.keys
            .iter()
            .filter_map(|&(b, r)| {
                let is_dir = Self::DIRECTIONS.contains(&b);
                if (is_dir && dpad_away) || (!is_dir && self.away >> b & 1 != 0) {
                    return None;
                }
                Self::hit_key(b, &r, x, y, reach).map(|dist| (b, is_dir, dist))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(b, is_dir, _)| (b, is_dir))
    }

    fn at_down(&self, x: f32, y: f32) -> Option<(Option<u8>, bool)> {
        if let Some((b, is_dir)) = self.hit_any_key(x, y, Self::DOWN_REACH) {
            return Some((Some(b), is_dir));
        }
        if self.away & Self::DIRECTIONS_MASK == 0
            && let Some(center) = self.dpad_center()
            && x >= center.x
            && x < center.right()
            && y >= center.y
            && y < center.bottom()
        {
            return Some((None, true));
        }
        None
    }

    fn at_moved(&self, x: f32, y: f32, on_dpad: bool) -> (Option<u8>, bool) {
        let within = |r: &Rect, reach: f32| x >= r.x - reach && x < r.right() + reach && y >= r.y - reach && y < r.bottom() + reach;
        if on_dpad
            && let Some(square) = self.directions().filter(|r| self.away & Self::DIRECTIONS_MASK == 0 && within(r, Self::REACH))
        {
            return (Self::dpad_sector(&square, x, y), true);
        }
        if let Some((b, is_dir)) = self.hit_any_key(x, y, Self::REACH) {
            return (Some(b), is_dir);
        }
        (None, false)
    }

    /// A finger came down. True if it is on the pad (and so the pad's until it lifts: nothing else gets it).
    pub fn down(&mut self, finger: u64, x: f32, y: f32) -> bool {
        let Some((button, on_dpad)) = self.at_down(x, y) else { return false };
        self.fingers.retain(|f| f.id != finger);
        self.fingers.push(TouchFinger { id: finger, button, on_dpad });
        true
    }

    /// A finger moved. True if it is one of the pad's: it holds what is under it now, or nothing.
    pub fn moved(&mut self, finger: u64, x: f32, y: f32) -> bool {
        let Some(idx) = self.fingers.iter().position(|f| f.id == finger) else { return false };
        let on_dpad = self.fingers[idx].on_dpad;
        let (button, now_dpad) = self.at_moved(x, y, on_dpad);
        self.fingers[idx].button = button;
        self.fingers[idx].on_dpad = now_dpad;
        true
    }

    /// The button a finger holds: none where it is off the pad, between two, or not one of the pad's.
    pub fn under(&self, finger: u64) -> Option<u8> {
        self.fingers.iter().find(|f| f.id == finger).and_then(|f| f.button)
    }

    /// A finger lifted. True if it was one of the pad's.
    pub fn up(&mut self, finger: u64) -> bool {
        let before = self.fingers.len();
        self.fingers.retain(|f| f.id != finger);
        self.fingers.len() != before
    }

    /// The mouse on a button, or off it (the UI's own word for it: one pointer).
    pub fn press(&mut self, button: Option<u8>) {
        self.fingers.retain(|f| f.id != TouchPad::MOUSE);
        if button.is_some() {
            let on_dpad = button.is_some_and(|b| Self::DIRECTIONS.contains(&b));
            self.fingers.push(TouchFinger { id: TouchPad::MOUSE, button, on_dpad });
        }
    }

    /// Every finger off (the battle no longer has the buttons: its menu opened, the window lost them).
    pub fn clear(&mut self) {
        self.fingers.clear();
    }

    /// Every button's place forgotten, and every finger off: the pad is laid out anew (the phone turned, from the
    /// pad under the picture to the one over it), each button saying its place again.
    pub fn forget(&mut self) {
        self.keys.clear();
        self.fingers.clear();
    }

    /// The buttons held, as the game's bits (party switches share DS Y/X: [`SWITCHES`]).
    pub fn held(&self) -> u16 {
        self.fingers.iter().filter_map(|f| f.button).filter(|b| *b < 16).fold(0, |held, b| held | 1 << b)
    }
}

/// Single-finger horizontal swipe on screens that allow game switching (main menu, build list, replays) to switch games.
/// Multi-touch or cancelled touches (e.g. Android edge-back gesture) are ignored cleanly.
#[derive(Default)]
pub struct MenuSwipe {
    active: Vec<u64>,
    tracked: Option<(u64, f32, f32)>,
}

impl MenuSwipe {
    /// Minimum horizontal travel in logical UI units to trigger a game switch.
    const MIN_DX: f32 = 48.0;
    /// Require horizontal motion to dominate vertical drift (`|dx| > |dy| * 1.5`).
    const MAX_SLOPE: f32 = 1.5;

    pub fn event(&mut self, finger: u64, phase: TouchPhase, x: f32, y: f32) -> Option<i32> {
        match phase {
            TouchPhase::Started => {
                self.tracked = if self.active.is_empty() { Some((finger, x, y)) } else { None };
                if !self.active.contains(&finger) {
                    self.active.push(finger);
                }
                None
            }
            TouchPhase::Moved => None,
            TouchPhase::Cancelled => {
                self.active.retain(|&f| f != finger);
                self.tracked = None;
                None
            }
            TouchPhase::Ended => {
                self.active.retain(|&f| f != finger);
                let (tracked_finger, sx, sy) = self.tracked.take()?;
                if tracked_finger != finger {
                    return None;
                }
                let (dx, dy) = (x - sx, y - sy);
                (dx.abs() >= Self::MIN_DX && dx.abs() > dy.abs() * Self::MAX_SLOPE).then_some(if dx < 0.0 { 1 } else { -1 })
            }
        }
    }

    pub fn clear(&mut self) {
        self.active.clear();
        self.tracked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// The pad as the UI lays it out on a phone 390 by 800 (battle.slint's `TouchPad`, at its full size): the
    /// directions in a plus at the left (their square 16 to 226 across, 518 to 728 down), A and B at the right, A
    /// over and right of B, L and R over them, SELECT and START at the foot.
    fn pad() -> TouchPad {
        let mut pad = TouchPad::default();
        let at = |x: f32, y: f32, w: f32, h: f32| Rect { x, y, w, h };
        pad.place(6, at(86.0, 518.0, 70.0, 70.0));
        pad.place(5, at(16.0, 588.0, 70.0, 70.0));
        pad.place(4, at(156.0, 588.0, 70.0, 70.0));
        pad.place(7, at(86.0, 658.0, 70.0, 70.0));
        pad.place(0, at(279.0, 530.0, 95.0, 95.0));
        pad.place(1, at(238.0, 621.0, 95.0, 95.0));
        pad.place(9, at(16.0, 450.0, 132.0, 56.0));
        pad.place(8, at(242.0, 450.0, 132.0, 56.0));
        pad.place(2, at(91.0, 740.0, 96.0, 44.0));
        pad.place(3, at(203.0, 740.0, 96.0, 44.0));
        pad
    }

    #[test]
    fn hiding_back_special_releases_it_and_removes_its_touch_target() {
        let mut pad = pad();
        let bit = BACK_SPECIAL.trailing_zeros() as u8;
        pad.place(bit, Rect { x: 16.0, y: 370.0, w: 80.0, h: 36.0 });
        assert!(pad.down(1, 50.0, 380.0));
        assert_eq!(pad.held(), BACK_SPECIAL);
        pad.place(bit, Rect::default());
        assert_eq!(pad.held(), 0);
        assert!(!pad.down(2, 50.0, 380.0));
        assert!(!pad.down(3, 1.0, 1.0));
    }

    /// While the custom screen is open on a phone held sideways, the keys over its window give way: a finger there
    /// is not the pad's (it goes on to the picture), one already on a direction lets it go, and A, B and START are
    /// the pad's still; after, the pad is whole again.
    #[test]
    fn the_keys_over_the_window_give_way() {
        let mut pad = pad();
        assert!(pad.down(1, 196.0, 623.0));
        assert_eq!(pad.held(), 1 << 4);
        pad.give_way(crate::battle::PAD_OVER_WINDOW);
        assert_eq!(pad.held(), 0, "the held direction is let go");
        assert!(!pad.down(2, 121.0, 553.0), "up's place is the picture's");
        assert!(!pad.down(3, 80.0, 470.0), "L's place is the picture's");
        assert!(!pad.down(4, 130.0, 760.0), "SELECT's place is the picture's");
        assert!(pad.down(5, 320.0, 570.0) && pad.down(6, 250.0, 760.0));
        assert_eq!(pad.held(), 1 << 0 | 1 << 3);
        pad.clear();
        pad.give_way(0);
        assert!(pad.down(2, 121.0, 553.0));
        assert_eq!(pad.held(), 1 << 6);
    }

    /// A key held repeats as the game's menus do, 16 frames after the press, then every 5th, on a 60 Hz display's
    /// frames too (which don't divide the beat); after a stall it starts again rather than catching up, and another
    /// key let go leaves it held.
    #[test]
    fn a_held_move_repeats_at_the_games_rate() {
        let start = Instant::now();
        let at = |ms: f64| start + Duration::from_secs_f64(ms / 1000.0);
        let mut held = Held::default();
        held.start(KeyCode::ArrowDown, start);
        let frames = (0..120).map(|f| f as f64 * 1000.0 / 60.0);
        let repeats: Vec<f64> = frames.filter(|&ms| held.due(at(ms)).is_some()).collect();
        // (16 frames: 267.9 ms; then every 83.7 ms, 21 of them inside two seconds.)
        assert_eq!(repeats.len(), 21);
        assert!((266.0..285.0).contains(&repeats[0]), "{repeats:?}");
        assert_eq!(held.due(at(2600.0)), Some(KeyCode::ArrowDown));
        assert_eq!(held.due(at(2610.0)), None);
        held.let_go(KeyCode::ArrowUp);
        assert_eq!(held.due(at(2700.0)), Some(KeyCode::ArrowDown));
        held.let_go(KeyCode::ArrowDown);
        assert_eq!(held.due(at(2800.0)), None);
    }

    /// Two fingers hold two buttons, and one lifting leaves the other's held: a direction and A together.
    #[test]
    fn ds_face_buttons_share_the_party_slots_and_work_with_another_finger() {
        let mut pad = pad();
        pad.place(14, Rect { x: 16.0, y: 370.0, w: 170.0, h: 64.0 });
        pad.place(15, Rect { x: 204.0, y: 370.0, w: 170.0, h: 64.0 });
        assert!(pad.down(8, 300.0, 400.0));
        assert!(pad.down(9, 315.0, 580.0));
        assert_eq!(pad.held(), keys::X | keys::A);
        assert!(pad.moved(8, 80.0, 400.0));
        assert_eq!(pad.held(), keys::Y | keys::A);
        assert!(pad.up(9));
        assert_eq!(pad.held(), keys::Y);
        pad.forget();
        assert_eq!(pad.held(), 0);
        assert!(!pad.down(10, 80.0, 400.0));
    }

    #[test]
    fn two_fingers_hold_two_buttons() {
        let mut pad = pad();
        assert!(pad.down(1, 40.0, 640.0));
        assert_eq!(pad.held(), keys::LEFT);
        assert!(pad.down(2, 330.0, 590.0));
        assert_eq!(pad.held(), keys::LEFT | keys::A);
        assert!(pad.down(3, 250.0, 660.0));
        assert_eq!(pad.held(), keys::LEFT | keys::A | keys::B);
        assert!(pad.up(2));
        assert_eq!(pad.held(), keys::LEFT | keys::B);
        assert!(pad.up(1));
        assert!(pad.up(3));
        assert_eq!(pad.held(), 0);
        assert!(!pad.up(3));
    }

    /// A thumb rolls from one direction to the next without lifting; in the square's very middle it holds none;
    /// just off a key's edge it still holds it; and it stays the pad's when it slides off every button.
    #[test]
    fn a_thumb_slides_across_the_directions() {
        let mut pad = pad();
        assert!(pad.down(1, 40.0, 640.0));
        assert_eq!(pad.held(), keys::LEFT);
        assert!(pad.moved(1, 120.0, 700.0));
        assert_eq!(pad.held(), keys::DOWN);
        assert!(pad.moved(1, 120.0, 625.0));
        assert_eq!(pad.held(), 0);
        assert!(pad.moved(1, 190.0, 625.0));
        assert_eq!(pad.held(), keys::RIGHT);
        // (The corner between Up and Right, on neither key: the direction it is farther toward.)
        assert!(pad.moved(1, 185.0, 570.0));
        assert_eq!(pad.held(), keys::RIGHT);
        assert!(pad.moved(1, 120.0, 514.0));
        assert_eq!(pad.held(), keys::UP);
        assert!(pad.moved(1, 200.0, 400.0));
        assert_eq!(pad.held(), 0);
        assert!(pad.moved(1, 330.0, 590.0));
        assert_eq!(pad.held(), keys::A);
    }

    /// What each finger holds, which the app taps the phone for as it changes to a button (`App::touched`): one
    /// finger's slide, another's press, a lift.
    #[test]
    fn each_finger_holds_its_own_button() {
        let mut pad = pad();
        assert_eq!(pad.under(1), None);
        assert!(pad.down(1, 40.0, 640.0));
        assert_eq!(pad.under(1), Some(5));
        assert!(pad.moved(1, 120.0, 700.0));
        assert_eq!(pad.under(1), Some(7));
        assert!(pad.moved(1, 120.0, 625.0));
        assert_eq!(pad.under(1), None);
        assert!(pad.down(2, 330.0, 590.0));
        assert_eq!((pad.under(1), pad.under(2)), (None, Some(0)));
        assert!(pad.up(2));
        assert_eq!(pad.under(2), None);
    }

    /// A finger that comes down off the pad isn't the pad's (the picture, MENU): it goes on to the UI, and
    /// moving it over a button later presses nothing.
    #[test]
    fn a_finger_elsewhere_is_the_uis() {
        let mut pad = pad();
        assert!(!pad.down(1, 200.0, 100.0));
        assert!(!pad.moved(1, 330.0, 590.0));
        assert_eq!(pad.held(), 0);
        assert!(!pad.up(1));
        // (The mouse is one more finger: a pad clicked on a desktop, beside a finger's.)
        pad.press(Some(3));
        assert!(pad.down(1, 40.0, 640.0));
        assert_eq!(pad.held(), keys::START | keys::LEFT);
        pad.press(None);
        assert_eq!(pad.held(), keys::LEFT);
        pad.clear();
        assert_eq!(pad.held(), 0);
    }

    /// Tapping the four empty diagonal corners around the D-pad cross, the corners outside circular A/B,
    /// or sliding off L into blank space must not trigger phantom directional inputs (`S-174`).
    #[test]
    fn tapping_blank_dpad_corners_does_not_trigger_directions() {
        let mut pad = pad();
        // Four empty 70x70 diagonal corners outside the `+` cross.
        for (x, y) in [(45.0, 550.0), (190.0, 550.0), (45.0, 695.0), (190.0, 695.0)] {
            assert!(!pad.down(1, x, y), "empty corner ({x}, {y}) should be ignored");
            assert_eq!(pad.held(), 0);
        }
        // Tapping slightly below L (over the empty top-left D-pad corner) hits L, not UP/LEFT.
        assert!(pad.down(2, 50.0, 509.0));
        assert_eq!(pad.held(), keys::L);
        // Sliding downward off L into the empty top-left corner releases L cleanly.
        assert!(pad.moved(2, 50.0, 550.0));
        assert_eq!(pad.held(), 0);
        assert!(pad.up(2));
        // Tapping the neutral center of the `+` cross triggers no direction, then sliding rolls into LEFT.
        assert!(pad.down(3, 121.0, 623.0));
        assert_eq!(pad.held(), 0);
        assert!(pad.moved(3, 50.0, 623.0));
        assert_eq!(pad.held(), keys::LEFT);
        assert!(pad.up(3));
        // Outer bounding-box corner of circular A button (279, 530, 95x95) is outside its circle.
        assert!(!pad.down(4, 281.0, 532.0));
        assert_eq!(pad.held(), 0);
    }

    /// The menus' keys are fixed: Enter, Num Enter and Space confirm and Esc goes back whatever is bound; the
    /// keys bound to A and B (Z and X at first) do nothing there; the keys bound to L and R are previous and
    /// next.
    #[test]
    fn the_menus_keys_are_fixed() {
        let at = |b: &Bindings, code| menu_action(code, false, b);
        let b = Bindings::default();
        for confirm in [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space] {
            assert_eq!(at(&b, confirm), Some(Action::Confirm));
        }
        assert_eq!(at(&b, KeyCode::Escape), Some(Action::Back));
        assert_eq!(at(&b, KeyCode::BrowserBack), Some(Action::Back));
        assert_eq!((at(&b, KeyCode::KeyZ), at(&b, KeyCode::KeyX)), (None, None));
        assert_eq!((at(&b, KeyCode::KeyA), at(&b, KeyCode::KeyS)), (Some(Action::Previous), Some(Action::Next)));
        assert_eq!(at(&b, KeyCode::ArrowUp), Some(Action::Up));
        assert_eq!(at(&b, KeyCode::Backspace), Some(Action::Delete));
        // A bound to Enter (START takes Z): Enter still confirms, and Z is nothing to the menus.
        let mut enter = Bindings::default();
        enter.bind_key(button_index(keys::A), KeyCode::Enter);
        assert_eq!((at(&enter, KeyCode::Enter), at(&enter, KeyCode::KeyZ)), (Some(Action::Confirm), None));
        // L on an arrow: the arrow moves.
        let mut up = Bindings::default();
        up.bind_key(button_index(keys::L), KeyCode::ArrowUp);
        assert_eq!(at(&up, KeyCode::ArrowUp), Some(Action::Up));
    }

    /// The pad's buttons follow the bindings too: A's confirms (east at first), B's goes back (south), the face
    /// button left of those two deletes (west), north is a screen's second action, the shoulders and Start are
    /// previous, next and the menu.
    #[test]
    fn the_pads_buttons_follow_the_bindings() {
        let b = Bindings::default();
        let at = |b: &Bindings, button| b.pad_action(button);
        assert_eq!(at(&b, Button::East), Some(Action::Confirm));
        assert_eq!(at(&b, Button::South), Some(Action::Back));
        assert_eq!(at(&b, Button::West), Some(Action::Delete));
        assert_eq!(at(&b, Button::North), Some(Action::Alternate));
        assert_eq!((at(&b, Button::LeftShoulder), at(&b, Button::RightShoulder)), (Some(Action::Previous), Some(Action::Next)));
        assert_eq!(at(&b, Button::Start), Some(Action::Menu));
        assert_eq!(at(&b, Button::DPadUp), Some(Action::Up));
        // A and B traded (A south, B east): south confirms, east goes back, west still deletes.
        let mut south = Bindings::default();
        south.bind_pad(button_index(keys::A), Button::South);
        assert_eq!((at(&south, Button::South), at(&south, Button::East), at(&south, Button::West)), (Some(Action::Confirm), Some(Action::Back), Some(Action::Delete)));
        // A on the D-pad: it moves, and east confirms.
        let mut pad = Bindings::default();
        pad.bind_pad(button_index(keys::A), Button::DPadUp);
        assert_eq!((at(&pad, Button::DPadUp), pad.confirm_button()), (Some(Action::Up), Button::East));
    }

    /// A key bound to another button's key swaps the two, so every button keeps a key of its own.
    #[test]
    fn binding_a_taken_key_swaps() {
        let mut b = Bindings::default();
        b.bind_key(button_index(keys::A), KeyCode::KeyX);
        assert_eq!(b.key(keys::A), KeyBind::Key(KeyCode::KeyX));
        assert_eq!(b.key(keys::B), KeyBind::Key(KeyCode::KeyZ));
        assert_eq!(b.of_key(KeyCode::KeyX), Some(keys::A));
        b.bind_key(button_index(keys::A), MouseButton::Left);
        b.bind_key(button_index(keys::B), MouseButton::Right);
        assert_eq!(b.of_mouse(MouseButton::Left), Some(keys::A));
        assert_eq!(b.of_mouse(MouseButton::Right), Some(keys::B));
        assert_eq!(b.of_key(KeyCode::KeyX), None);
        // Swapping a mouse button back to another slot preserves uniqueness.
        b.bind_key(button_index(keys::B), MouseButton::Left);
        assert_eq!(b.key(keys::B), KeyBind::Mouse(MouseButton::Left));
        assert_eq!(b.key(keys::A), KeyBind::Mouse(MouseButton::Right));
        b.bind_pad(button_index(keys::B), Button::East);
        assert_eq!((b.pad[button_index(keys::B)], b.pad[button_index(keys::A)]), (Button::East, Button::South));
    }

    /// Mouse battle bindings stay independent from keyboard bindings and release cleanly when custom screen opens.
    #[test]
    fn mouse_battle_bindings_track_independently() {
        let mut b = Bindings::default();
        b.bind_key(button_index(keys::UP), KeyCode::KeyW);
        b.bind_key(button_index(keys::A), MouseButton::Left);
        b.bind_key(button_index(keys::B), MouseButton::Right);
        let mut k = Keys::default();
        let now = Instant::now();
        assert_eq!(k.key(&b, KeyCode::KeyW, true, false, now), Some(keys::UP));
        assert_eq!(k.mouse(&b, MouseButton::Left, true, now), Some(keys::A));
        assert_eq!(k.mouse(&b, MouseButton::Left, true, now), None, "already held");
        assert_eq!(k.held | k.mouse_held, keys::UP | keys::A);
        assert_eq!(k.pressed.len(), 2);
        k.release_mouse();
        assert_eq!(k.held, keys::UP, "releasing mouse keeps keyboard movement held");
        assert_eq!(k.mouse_held, 0);
        assert_eq!(k.mouse(&b, MouseButton::Right, true, now), Some(keys::B));
        assert_eq!(k.mouse(&b, MouseButton::Right, false, now), None);
        assert_eq!(k.mouse_held, 0);
    }

    /// Every bindable key, mouse button and pad button reads back from its name in the settings' file.
    #[test]
    fn names_read_back() {
        for (key, name, _) in KEYS {
            assert_eq!(key_named(name), Some(*key));
            assert_eq!(bind_named(name), Some(KeyBind::Key(*key)));
        }
        for (button, name, _) in MOUSE_BUTTONS {
            assert_eq!(mouse_named(name), Some(*button));
            assert_eq!(bind_named(name), Some(KeyBind::Mouse(*button)));
        }
        for (button, name, _) in PAD_BUTTONS {
            assert_eq!(pad_named(name), Some(*button));
        }
        let b = Bindings::default();
        assert!(b.keys.iter().all(|k| bind_name(*k).is_some()) && b.pad.iter().all(|p| pad_name(*p).is_some()));
        // Quick-Shout, Modern command, and B+← have unique conflict-free default bindings on keyboard and gamepad.
        assert_eq!(b.key(SHOUT), KeyBind::Key(KeyCode::KeyB));
        assert_eq!(b.pad_button(SHOUT), Button::RightStick);
        assert_eq!(b.of_key(KeyCode::KeyB), Some(SHOUT));
        assert_eq!(b.of_pad(Button::RightStick), SHOUT);
        assert_eq!(b.key(MODERN), KeyBind::Key(KeyCode::KeyD));
        assert_eq!(b.pad_button(MODERN), Button::LeftStick);
        assert_eq!(b.of_key(KeyCode::KeyD), Some(MODERN));
        assert_eq!(b.of_pad(Button::LeftStick), MODERN);
        assert_eq!(b.key(BACK_SPECIAL), KeyBind::Key(KeyCode::KeyF));
        assert_eq!(b.pad_button(BACK_SPECIAL), Button::LeftPaddle1);
        assert_eq!(b.of_key(KeyCode::KeyF), Some(BACK_SPECIAL));
        assert_eq!(b.of_pad(Button::LeftPaddle1), BACK_SPECIAL);
        assert_eq!(button_index(MODERN), 13);
        assert_eq!(button_index(BACK_SPECIAL), 14);
        let unique_keys: std::collections::HashSet<_> = b.keys.iter().copied().collect();
        let unique_pads: std::collections::HashSet<_> = b.pad.iter().copied().collect();
        assert_eq!(unique_keys.len(), BUTTONS.len());
        assert_eq!(unique_pads.len(), BUTTONS.len());
        // Rebinding MODERN / BACK_SPECIAL swaps cleanly with existing slots without collisions.
        let mut rebound = b.clone();
        rebound.bind_key(button_index(MODERN), KeyCode::KeyQ);
        rebound.bind_pad(button_index(BACK_SPECIAL), Button::RightPaddle1);
        assert_eq!(rebound.key(MODERN), KeyBind::Key(KeyCode::KeyQ));
        assert_eq!(rebound.pad_button(BACK_SPECIAL), Button::RightPaddle1);
    }

    /// Shift with Page Up, Page Down, Home or End scrolls; without Shift they are the menus' moves. A page is the
    /// view less a step (a step at least), and every scroll stops at the ends.
    #[test]
    fn scrolls_go_by_pages_and_stop_at_the_ends() {
        assert_eq!(scroll_key(KeyCode::PageDown, true), Some(Scroll::Page(1)));
        assert_eq!(scroll_key(KeyCode::Home, true), Some(Scroll::Top));
        assert_eq!(scroll_key(KeyCode::PageDown, false), None);
        assert_eq!(scroll_key(KeyCode::ArrowDown, true), None);
        assert_eq!(Scroll::Page(1).to(0.0, 1000.0, 400.0), 400.0 - Scroll::STEP);
        assert_eq!(Scroll::Page(-1).to(500.0, 1000.0, 400.0), 500.0 - (400.0 - Scroll::STEP));
        assert_eq!(Scroll::Page(1).to(0.0, 1000.0, 40.0), Scroll::STEP, "a short view: a step");
        assert_eq!(Scroll::Page(1).to(900.0, 1000.0, 400.0), 1000.0);
        assert_eq!(Scroll::By(-30.0).to(10.0, 1000.0, 400.0), 0.0);
        assert_eq!(Scroll::Bottom.to(10.0, 1000.0, 400.0), 1000.0);
        assert_eq!(Scroll::Top.to(10.0, 1000.0, 400.0), 0.0);
        assert_eq!(Scroll::Bottom.to(0.0, -5.0, 400.0), 0.0, "nothing to scroll");
    }

    /// The right stick scrolls past its dead zone, up negative, faster the further it is tilted; the dummy's pad's
    /// doesn't.
    #[test]
    fn the_right_stick_scrolls_past_its_dead_zone() {
        let mut pad = Pad::default();
        assert_eq!(pad.scroll_speed(), None);
        let (first, second) = (Id(1), Id(2));
        pad.pads = vec![first, second];
        pad.tilts = vec![(first, 0.1)];
        assert_eq!(pad.scroll_speed(), None, "inside the dead zone");
        pad.tilts = vec![(first, -1.0)];
        assert_eq!(pad.scroll_speed(), Some(-TILT_SPEED));
        pad.tilts = vec![(first, 0.6)];
        let half = pad.scroll_speed().unwrap();
        assert!(half > 0.0 && half < TILT_SPEED / 2.0, "{half}");
        pad.tilts = vec![(first, 0.0), (second, 1.0)];
        assert_eq!(pad.scroll_speed(), Some(TILT_SPEED));
        pad.apart = true;
        assert_eq!(pad.scroll_speed(), None, "the dummy's");
    }

    #[test]
    fn triggers_bind_and_fire_once_per_squeeze() {
        let mut pad = Pad::default();
        let mut bindings = Bindings::default();
        let now = Instant::now();
        let event = |axis, value| saito_gamepad::Event { id: Id(1), kind: EventKind::AxisMotion { axis, value } };
        let right = |value| event(Axis::TriggerRight, value);
        let capture = pad.poll_events(&bindings, now, [right(0.49), right(0.5), right(0.9), right(0.0)]);
        assert_eq!(capture.buttons, [Button::RightTrigger]);
        assert_eq!(capture.pressed, 0);
        assert!(capture.actions.is_empty());
        bindings.bind_pad(button_index(BACK_SPECIAL), capture.buttons[0]);
        bindings.bind_pad(button_index(keys::A), Button::LeftTrigger);
        assert_eq!(pad_cap(bindings.pad_button(BACK_SPECIAL)), "R2");
        assert_eq!(pad_cap(bindings.pad_button(keys::A)), "L2");
        assert_eq!(bindings.of_pad(Button::RightShoulder), keys::R);

        let press = pad.poll_events(&bindings, now, [right(1.0), event(Axis::TriggerLeft, 1.0)]);
        assert_eq!(press.pressed, BACK_SPECIAL | keys::A);
        assert_eq!(press.actions, [Action::Confirm]);
        let jitter = pad.poll_events(&bindings, now, [right(0.4), right(0.6), right(0.31)]);
        assert!(jitter.buttons.is_empty());
        assert_eq!(pad.held(&bindings), BACK_SPECIAL | keys::A);
        pad.poll_events(&bindings, now, [right(0.3)]);
        assert_eq!(pad.held(&bindings), keys::A);
        assert_eq!(pad.poll_events(&bindings, now, [right(0.5)]).pressed, BACK_SPECIAL);
        pad.poll_events(&bindings, now, [saito_gamepad::Event { id: Id(1), kind: EventKind::Disconnected }]);
        assert_eq!(pad.held(&bindings), 0);
        assert!(!pad.active());
    }

    #[test]
    fn trigger_holds_are_separate_for_each_pad() {
        let mut pad = Pad { apart: true, ..Default::default() };
        let mut bindings = Bindings::default();
        bindings.bind_pad(button_index(BACK_SPECIAL), Button::LeftTrigger);
        let trigger = |id, value| saito_gamepad::Event { id: Id(id), kind: EventKind::AxisMotion { axis: Axis::TriggerLeft, value } };
        let now = Instant::now();
        let press = pad.poll_events(&bindings, now, [trigger(1, 1.0), trigger(2, 1.0)]);
        assert_eq!(press.buttons, [Button::LeftTrigger]);
        pad.poll_events(&bindings, now, [trigger(1, 0.0)]);
        assert_eq!(pad.held(&bindings), 0);
        assert_eq!(pad.second(&bindings), Some(BACK_SPECIAL));
        pad.poll_events(&bindings, now, [trigger(2, 0.0)]);
        assert_eq!(pad.second(&bindings), Some(0));
    }

    #[test]
    fn pad_active_tracks_usage_and_deactivates() {
        let mut pad = Pad::default();
        assert!(!pad.active());
        pad.active = true;
        assert!(pad.active());
        pad.deactivate();
        assert!(!pad.active());
    }

    #[test]
    fn menu_swipe_switches_games_on_horizontal_swipe_only() {
        let mut swipe = MenuSwipe::default();
        // Swipe left -> next game (+1)
        assert_eq!(swipe.event(1, TouchPhase::Started, 220.0, 300.0), None);
        assert_eq!(swipe.event(1, TouchPhase::Moved, 140.0, 306.0), None);
        assert_eq!(swipe.event(1, TouchPhase::Ended, 120.0, 310.0), Some(1));
        // Swipe right -> previous game (-1)
        assert_eq!(swipe.event(2, TouchPhase::Started, 100.0, 300.0), None);
        assert_eq!(swipe.event(2, TouchPhase::Ended, 200.0, 315.0), Some(-1));
        // Short tap does not switch
        assert_eq!(swipe.event(3, TouchPhase::Started, 100.0, 300.0), None);
        assert_eq!(swipe.event(3, TouchPhase::Ended, 125.0, 302.0), None);
        // Steep vertical/diagonal gesture does not switch
        assert_eq!(swipe.event(4, TouchPhase::Started, 100.0, 300.0), None);
        assert_eq!(swipe.event(4, TouchPhase::Ended, 170.0, 420.0), None);
        // Cancelled touch (e.g. OS edge-back gesture) does not switch
        assert_eq!(swipe.event(5, TouchPhase::Started, 10.0, 300.0), None);
        assert_eq!(swipe.event(5, TouchPhase::Cancelled, 90.0, 300.0), None);
        assert_eq!(swipe.event(5, TouchPhase::Ended, 110.0, 300.0), None);
        // Multi-touch cancels swipe
        assert_eq!(swipe.event(6, TouchPhase::Started, 100.0, 300.0), None);
        assert_eq!(swipe.event(7, TouchPhase::Started, 120.0, 320.0), None);
        assert_eq!(swipe.event(6, TouchPhase::Ended, 240.0, 300.0), None);
        assert_eq!(swipe.event(7, TouchPhase::Ended, 250.0, 320.0), None);
    }
}
