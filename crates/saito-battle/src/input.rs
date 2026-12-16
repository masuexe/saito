//! Player input as the engine consumes it.


/// GBA buttons in KEYINPUT order, plus the two DS face buttons.
pub mod keys {
    pub const A: u16 = 1 << 0;
    pub const B: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const RIGHT: u16 = 1 << 4;
    pub const LEFT: u16 = 1 << 5;
    pub const UP: u16 = 1 << 6;
    pub const DOWN: u16 = 1 << 7;
    pub const R: u16 = 1 << 8;
    pub const L: u16 = 1 << 9;
    pub const GBA: u16 = 0x03FF;
    // The same physical controls as the app's party switches. The two
    // uses are exclusive, and a party switch travels as its own request.
    pub const Y: u16 = 1 << 14;
    pub const X: u16 = 1 << 15;
    pub const EXTRA: u16 = Y | X;
    /// Bits outside the live buttons are set in a packet (to tell
    /// a real packet from an empty one).
    pub const PRESENT: u16 = 0xFC00;
}

/// A key's bit by its name ("a", "b", "select", "start", "right", "left",
/// "up", "down", "r", "l", "x", "y"): what a script names keys by.
pub fn key_named(name: &str) -> Option<u16> {
    Some(match name {
        "a" => keys::A,
        "b" => keys::B,
        "select" => keys::SELECT,
        "start" => keys::START,
        "right" => keys::RIGHT,
        "left" => keys::LEFT,
        "up" => keys::UP,
        "down" => keys::DOWN,
        "r" => keys::R,
        "l" => keys::L,
        "x" => keys::X,
        "y" => keys::Y,
        _ => return None,
    })
}

/// Held/pressed/released for one player, updated from each tick's input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputRecord {
    pub held: u16,
    pub pressed: u16,
    pub released: u16,
}

impl InputRecord {
    /// Apply this tick's held buttons.
    pub fn update(&mut self, held: u16) {
        let old = self.held;
        self.held = held;
        self.pressed = !old & held;
        self.released = old & !held;
    }
}

/// A player's joypad as menus read it (the game's `eJoypad`, updated once
/// per frame by `main_static_80003E4`): held and newly pressed buttons, and
/// the held buttons that auto-repeat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Joypad {
    pub held: u16,
    /// Buttons down this frame and not the last.
    pub pressed: u16,
    /// Held buttons that repeat this frame: on the second frame of a hold,
    /// then, from the 17th frame on, every fifth frame.
    pub repeat: u16,
    /// Frames each button has been held, capped at `REPEAT_DELAY`.
    hold_frames: [u8; 10],
    /// The repeat beat: counts 0..=4, one step per frame (a console-wide
    /// counter; a held button repeats on the frames it reads 0).
    phase: u8,
}

impl Joypad {
    /// Frames of holding before a button starts repeating.
    pub const REPEAT_DELAY: u8 = 16;
    /// Frames between repeats.
    pub const REPEAT_PERIOD: u8 = 5;

    /// A joypad with nothing held whose first update runs at repeat beat
    /// `phase` (0..=4).
    pub fn new(phase: u8) -> Joypad {
        Joypad { phase: (phase + Self::REPEAT_PERIOD - 1) % Self::REPEAT_PERIOD, ..Joypad::default() }
    }

    /// The repeat beat of the latest update.
    pub fn phase(&self) -> u8 {
        self.phase
    }

    /// One frame with these buttons held (GBA bits, 0..=0x3FF).
    pub fn update(&mut self, keys: u16) {
        let keys = keys & 0x3FF;
        self.phase = (self.phase + 1) % Self::REPEAT_PERIOD;
        let old = self.held;
        let mut repeat = keys & old;
        for (bit, frames) in self.hold_frames.iter_mut().enumerate() {
            let mask = 1 << bit;
            if repeat & mask == 0 {
                *frames = 0;
            } else if *frames >= Self::REPEAT_DELAY {
                if self.phase != 0 {
                    repeat &= !mask;
                }
            } else {
                *frames += 1;
                if *frames != 1 {
                    repeat &= !mask;
                }
            }
        }
        self.held = keys;
        self.pressed = keys & !old;
        self.repeat = repeat;
    }
}

/// A decision a player takes on their custom screen, which the screen takes
/// on the tick it comes in while it chooses (docs/design/custom-screen-actions.md
/// §2). Where the cursor is, what it hovers and what only shows (R's
/// description, L's message, SELECT's hiding, the form list's own cursor) are
/// the player's own screen layer's (`custom::layer`), outside the
/// simulation: the screen takes these alone. Each is checked as A on its slot
/// was: one that can't be taken now plays the refusal, or (a slot of another
/// kind) does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreenChoice {
    /// The chip in a slot (0-11: a dealt chip, a link navi's own, one the
    /// rules offer) picked.
    Pick(u8),
    /// The rules' button on a slot (0-11, either cell of a button two wide)
    /// pressed: its `pressed` runs.
    Press(u8),
    /// OK, with what is picked (nothing picked too).
    Ok,
    /// B: the last pick taken back, or what the rules take back with none
    /// (`custom.unchoose_form`), in the screen's order.
    TakeBack,
    /// An entry (0-4) of the rules' form list chosen (their
    /// `custom.choose_form`: EXE6's Cross).
    ChooseForm(u8),
    /// The pick in this place (0-4) taken back, the picks after it moving
    /// up a place, and what it carries with it (a button attached to it, a
    /// chip a button was traded for: back in its place where it goes with
    /// the picks left, else back to the hand); B on the last pick.
    Unpick(u8),
    /// The form the rules' list chose un-chosen (`custom.unchoose_form`),
    /// the picks kept: B with nothing picked, with picks too.
    Unchoose,
    /// The chip the rules' button on a slot (0-11, either cell) holds
    /// (`custom.hold_last_pick`) released: back as a pick in the place it
    /// left where it goes with the picks, else back to the hand.
    Release(u8),
}

impl ScreenChoice {
    /// How many numbers the choices take, none's 0 with them.
    pub const CODES: u32 = 55;

    /// The choice's number (none is 0), below [`ScreenChoice::CODES`].
    pub const fn code(self) -> u32 {
        match self {
            ScreenChoice::Pick(s) if s < 12 => 1 + s as u32,
            ScreenChoice::Pick(s) => 50 + (s as u32 - 12) % 5,
            ScreenChoice::Press(s) => 13 + (s as u32 % 12),
            ScreenChoice::Ok => 25,
            ScreenChoice::TakeBack => 26,
            ScreenChoice::ChooseForm(e) => 27 + (e as u32 % 5),
            ScreenChoice::Unpick(k) => 32 + (k as u32 % 5),
            ScreenChoice::Unchoose => 37,
            ScreenChoice::Release(s) => 38 + (s as u32 % 12),
        }
    }

    /// The choice a number names; none for 0 and the numbers no choice has.
    pub const fn from_code(code: u32) -> Option<ScreenChoice> {
        Some(match code {
            1..=12 => ScreenChoice::Pick(code as u8 - 1),
            13..=24 => ScreenChoice::Press(code as u8 - 13),
            25 => ScreenChoice::Ok,
            26 => ScreenChoice::TakeBack,
            27..=31 => ScreenChoice::ChooseForm(code as u8 - 27),
            32..=36 => ScreenChoice::Unpick(code as u8 - 32),
            37 => ScreenChoice::Unchoose,
            38..=49 => ScreenChoice::Release(code as u8 - 38),
            50..=54 => ScreenChoice::Pick(12 + (code as u8 - 50)),
            _ => return None,
        })
    }

    /// A choice by its name, as a script names it (saito-tool's `--keys`):
    /// `pick3`, `press11`, `ok`, `take_back`, `form2`, `unpick1`,
    /// `unchoose`, `release8`.
    pub fn named(name: &str) -> Option<ScreenChoice> {
        let number = |prefix: &str, max: u8| name.strip_prefix(prefix).and_then(|n| n.parse::<u8>().ok()).filter(|&n| n <= max);
        match name {
            "ok" => Some(ScreenChoice::Ok),
            "take_back" => Some(ScreenChoice::TakeBack),
            "unchoose" => Some(ScreenChoice::Unchoose),
            _ => number("pick", 16)
                .map(ScreenChoice::Pick)
                .or_else(|| number("press", 11).map(ScreenChoice::Press))
                .or_else(|| number("form", 4).map(ScreenChoice::ChooseForm))
                .or_else(|| number("unpick", 4).map(ScreenChoice::Unpick))
                .or_else(|| number("release", 11).map(ScreenChoice::Release)),
        }
    }
}

const _: () = assert!(ScreenChoice::CODES <= 1 << 6);

/// What one player contributes to a tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PlayerTick {
    /// The buttons the player holds on this tick ([`keys::GBA`] and optionally [`keys::EXTRA`]),
    /// which the fight reads. Their custom screen takes their choices
    /// instead (`choice`); the fight's record still takes the buttons
    /// through it, so a button held across the screen's close isn't a new
    /// press.
    pub held: u16,
    /// The member of their side's party the player asks to switch to on
    /// this tick, if any (0 is the side's own navi, 1 and 2 its partners:
    /// `Battle::party`). A request is input, as the buttons are: the DS's
    /// battle packet carries it beside the keys (its +7, the member + 1,
    /// 0x020370C8), and the side's input record keeps it (+8). A side
    /// without partners has nothing to switch to, and a request of it does
    /// nothing.
    pub switch_to: Option<u8>,
    /// The player's microphone tier on this tick: `0` = silent, `1` = low
    /// (`0x1E`), `2` = medium (`0x29`), `3` = high (`0xFF`, Full Synchro).
    /// Encoded in 2 bits (bits 12..=13) of [`PlayerTick::word`]. A game's
    /// rules may hear it (`mic_heard`).
    pub mic_tier: u8,
    /// What the player chose on their custom screen this tick, if anything
    /// ([`ScreenChoice`]): taken if the screen chooses as it comes in,
    /// else nothing.
    pub choice: Option<ScreenChoice>,
    /// One-shot disconnect/forfeit escape signal: forces this side to execute
    /// the Escape sequence and end the set. Not carried on by prediction.
    pub escape: bool,
}

impl PlayerTick {
    /// A tick of these buttons alone.
    pub const fn buttons(held: u16) -> PlayerTick {
        PlayerTick { held, switch_to: None, mic_tier: 0, choice: None, escape: false }
    }

    /// A one-shot disconnect/forfeit escape tick.
    pub const fn escape_forfeit() -> PlayerTick {
        PlayerTick { held: 0, switch_to: None, mic_tier: 0, choice: None, escape: true }
    }

    /// Map a 2-bit microphone tier (`0..=3`) to the DS microphone input level.
    ///
    /// Thresholds in EXE5DS (`rules/shout.luau`):
    /// - `0` -> `0x00` (silent)
    /// - `1` -> `0x1E` (low volume: `0x1E..=0x28`, strength 0)
    /// - `2` -> `0x29` (medium volume: `0x29..=0x4B`, strength 1)
    /// - `3` -> `0xFF` (high volume: `> 0x4B`, strength 2 + Full Synchro)
    pub const fn mic_level(tier: u8) -> u8 {
        match tier & 3 {
            0 => 0,
            1 => 0x1E,
            2 => 0x29,
            _ => u8::MAX,
        }
    }

    /// The tick with this choice besides.
    pub const fn with_choice(self, choice: Option<ScreenChoice>) -> PlayerTick {
        PlayerTick { choice, ..self }
    }

    /// The tick as one word, for the hosts that carry a tick as a number
    /// (netplay's wire, replays, a frontend's input): the buttons in the
    /// low ten bits, the switch request in bits 10 and 11 (the member plus
    /// one, 0 none), the microphone tier (`0..=3`) in bits 12 and 13, the
    /// screen's choice's number ([`ScreenChoice::code`], 0 none) in bits 14
    /// to 19, Y and X in bits 20 and 21, and the disconnect/forfeit escape
    /// signal in bit 22. Without the extra buttons or escape bit the word
    /// remains byte-for-byte compatible with prior replays.
    pub const fn word(self) -> u32 {
        let switch = match self.switch_to {
            Some(m) => (m as u32 & 3) + 1,
            None => 0,
        };
        let choice = match self.choice {
            Some(c) => c.code(),
            None => 0,
        };
        (self.held & keys::GBA) as u32
            | (switch & 3) << 10
            | ((self.mic_tier as u32) & 3) << 12
            | (choice & 0x3F) << 14
            | ((self.held & keys::EXTRA) as u32) << 6
            | (self.escape as u32) << 22
    }

    /// The bits a word ([`PlayerTick::word`]) uses, from its lowest.
    pub const WORD_BITS: u32 = 23;

    /// The tick a word ([`PlayerTick::word`]) holds; a choice's number
    /// none has, and the bits past its 23, are ignored. (A word's switch
    /// field of 3 names member 2.)
    pub const fn from_word(word: u32) -> PlayerTick {
        let switch = (word >> 10) & 3;
        PlayerTick {
            held: (word as u16 & keys::GBA) | ((word >> 6) as u16 & keys::EXTRA),
            switch_to: if switch == 0 { None } else { Some(switch as u8 - 1) },
            mic_tier: ((word >> 12) & 3) as u8,
            choice: ScreenChoice::from_code((word >> 14) & 0x3F),
            escape: (word >> 22) & 1 != 0,
        }
    }

    /// The tick as a missing word of the player's is guessed from their
    /// last (netplay's prediction): its buttons carry on; a switch request,
    /// microphone trigger, custom-screen choice and escape signal are a
    /// tick's own and happen once.
    pub const fn carried_on(self) -> PlayerTick {
        PlayerTick { switch_to: None, mic_tier: 0, choice: None, escape: false, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joypad_repeats_on_the_second_frame_then_every_fifth() {
        // Hold A from the first frame, which runs at beat 3.
        let mut j = Joypad::new(3);
        let mut pressed = Vec::new();
        let mut repeats = Vec::new();
        for frame in 0..40 {
            j.update(keys::A);
            if j.pressed & keys::A != 0 {
                pressed.push(frame);
            }
            if j.repeat & keys::A != 0 {
                repeats.push(frame);
            }
        }
        assert_eq!(pressed, [0]);
        // Frame 1, then from frame 16 on the frames at beat 0 (frame f is
        // at beat (3 + f) % 5).
        assert_eq!(repeats, [1, 17, 22, 27, 32, 37]);
        j.update(0);
        assert_eq!((j.held, j.pressed, j.repeat), (0, 0, 0));
    }

    #[test]
    fn a_tick_word_holds_the_buttons_the_switch_the_microphone_and_the_choice() {
        let t = |held, switch_to, mic_tier, choice| PlayerTick { held, switch_to, mic_tier, choice, escape: false };
        for t in [
            PlayerTick::buttons(0),
            PlayerTick::buttons(0x3FF),
            PlayerTick::escape_forfeit(),
            t(keys::A, Some(0), 0, None),
            t(keys::X | keys::L, Some(1), 3, Some(ScreenChoice::Ok)),
            t(keys::Y | keys::B, None, 0, Some(ScreenChoice::Release(11))),
            t(keys::L, Some(2), 1, Some(ScreenChoice::Ok)),
            t(0, None, 2, Some(ScreenChoice::ChooseForm(4))),
            t(keys::A, None, 0, Some(ScreenChoice::Pick(11))),
            t(0, Some(1), 0, Some(ScreenChoice::Press(8))),
            t(0, None, 0, Some(ScreenChoice::TakeBack)),
            t(0, None, 0, Some(ScreenChoice::Unpick(4))),
            t(keys::B, None, 0, Some(ScreenChoice::Unchoose)),
            t(0x3FF, Some(2), 3, Some(ScreenChoice::Release(11))),
            t(0x3FF, Some(2), 3, None),
        ] {
            assert_eq!(PlayerTick::from_word(t.word()), t);
        }
        // A tick of buttons alone is its buttons: what every match and
        // replay before the party battle held.
        assert_eq!(PlayerTick::buttons(keys::A | keys::B).word(), (keys::A | keys::B) as u32);
        assert_eq!(PlayerTick::buttons(keys::Y).word(), 1 << 20);
        assert_eq!(PlayerTick::buttons(keys::X).word(), 1 << 21);
        assert_eq!(PlayerTick::escape_forfeit().word(), 1 << 22);
        assert!(!PlayerTick::escape_forfeit().carried_on().escape);
        // Every field at its most fills the word's 23 bits.
        let most = PlayerTick {
            held: keys::GBA | keys::EXTRA,
            switch_to: Some(2),
            mic_tier: 3,
            choice: ScreenChoice::from_code(ScreenChoice::CODES - 1),
            escape: true,
        };
        assert_eq!(most.word() >> PlayerTick::WORD_BITS, 0);
        assert!(most.word() >= 1 << (PlayerTick::WORD_BITS - 1));
        assert_eq!(PlayerTick::mic_level(0), 0);
        assert_eq!(PlayerTick::mic_level(1), 0x1E);
        assert_eq!(PlayerTick::mic_level(2), 0x29);
        assert_eq!(PlayerTick::mic_level(3), u8::MAX);
    }

    #[test]
    fn a_word_holds_every_choice() {
        for choice in (0..ScreenChoice::CODES).map(ScreenChoice::from_code) {
            let t = PlayerTick { held: 0x3FF, switch_to: Some(2), mic_tier: 3, choice, escape: false };
            assert_eq!(PlayerTick::from_word(t.word()), t);
        }
    }

    #[test]
    fn every_choice_has_its_own_number_and_name() {
        let all: Vec<ScreenChoice> = (0..12)
            .map(ScreenChoice::Pick)
            .chain((0..12).map(ScreenChoice::Press))
            .chain([ScreenChoice::Ok, ScreenChoice::TakeBack])
            .chain((0..5).map(ScreenChoice::ChooseForm))
            .chain((0..5).map(ScreenChoice::Unpick))
            .chain([ScreenChoice::Unchoose])
            .chain((0..12).map(ScreenChoice::Release))
            .chain((12..17).map(ScreenChoice::Pick))
            .collect();
        for (i, c) in all.iter().enumerate() {
            assert_eq!(ScreenChoice::from_code(c.code()), Some(*c));
            assert!(all[..i].iter().all(|d| d.code() != c.code()), "{c:?}");
            assert!((1..ScreenChoice::CODES).contains(&c.code()), "{c:?}");
        }
        assert_eq!(all.len() as u32 + 1, ScreenChoice::CODES);
        assert_eq!(ScreenChoice::from_code(0), None);
        assert_eq!(ScreenChoice::from_code(ScreenChoice::CODES), None);
        assert_eq!(ScreenChoice::named("unpick4"), Some(ScreenChoice::Unpick(4)));
        assert_eq!(ScreenChoice::named("unpick5"), None);
        assert_eq!(ScreenChoice::named("unchoose"), Some(ScreenChoice::Unchoose));
        assert_eq!(ScreenChoice::named("release9"), Some(ScreenChoice::Release(9)));
        assert_eq!(ScreenChoice::named("pick3"), Some(ScreenChoice::Pick(3)));
        assert_eq!(ScreenChoice::named("pick16"), Some(ScreenChoice::Pick(16)));
        assert_eq!(ScreenChoice::named("pick17"), None);
        assert_eq!(ScreenChoice::named("press11"), Some(ScreenChoice::Press(11)));
        assert_eq!(ScreenChoice::named("form2"), Some(ScreenChoice::ChooseForm(2)));
        assert_eq!(ScreenChoice::named("form5"), None);
        assert_eq!(ScreenChoice::named("take_back"), Some(ScreenChoice::TakeBack));
    }
}
