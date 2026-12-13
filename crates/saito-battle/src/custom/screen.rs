//! One player's custom screen: the slots, the selection and the rules'
//! windows (Beast Out, a Cross chosen), driven by that player's choices
//! (`ScreenChoice`). The original runs this on each console for its own
//! player only (`sub_8026A88` and its states); here both players' screens
//! run in the simulation. Where the cursor is and what only shows (R's
//! description, L's message, SELECT's hiding, the form list's browsing) are
//! the player's own screen layer's (`super::layer`), outside it. See
//! docs/engine/custom-screen.md §2-§4 and
//! docs/design/custom-screen-actions.md.

use super::folder::{BattleFolder, FOLDER_SIZE, FolderChip, shuffle};
use super::builder::{ClassCounts, FormedAdvance};
use super::library::Library;
use super::look::{ChipWindow, Draw, ScreenLook, ScreenSound};
use crate::console::Console;
use crate::battle::{Fade, FadeMode};
use crate::content::{ButtonHandle, WindowHandle};
use saito_content_api::ChipHandle;
use crate::content::{ChipClass, ChipCode, CustomScreenLayout, HoverRuns, InvalidPicks, ScreenKey, SlotMoves, SpecialCodes, TemplateSlot};
use crate::hud::{Banner, BannerStatus};
use crate::input::ScreenChoice;
use crate::kinds::player::Emotion;
use crate::content::FormTraits;
use crate::setup::NaviStats;

/// Standard 2-row slot count (`0..=4` top row, `5..=9` bottom row, `10` OK, `11` Special).
pub const SLOTS: usize = 12;
/// Maximum slot count including EXE1's third chip row (`12..=16`).
pub const MAX_SLOTS: usize = crate::content::MAX_CUSTOM_SLOTS;
/// The OK button, at the right end of the top row.
pub const OK_SLOT: u8 = 10;
/// The button under OK (Beast Out / ADD).
pub const SPECIAL_SLOT: u8 = 11;
/// Chips (and Beast Out) a player can pick per screen.
pub const MAX_SELECTIONS: usize = 5;
/// Maximum hand size reachable through EXE3's ADD mode expansion.
pub const MAX_ADD_HAND_SIZE: u8 = 10;

/// Map a dealt hand index (`0..15`) to its slot index (`0..=9` rows 0-1, `12..=16` row 2).
#[inline]
pub const fn chip_slot(index: u8) -> u8 {
    if index < 10 { index } else { index + 2 }
}
/// The entries a form list's window shows at most (EXE6's Cross window:
/// a version's five Crosses).
pub const FORM_LIST_ENTRIES: usize = 5;

/// The code a selection that isn't allowed takes, with the invalid chip
/// (the "error" chip, `Library::invalid_chip`).
pub const INVALID_CODE: ChipCode = ChipCode(0x1B);
/// Codes outside the alphabet that the selection rules treat apart:
/// the invalid chip's, and one no chip has.
const SPECIAL_CODES: [ChipCode; 2] = [ChipCode(0x1B), ChipCode(0x1C)];

/// What a slot holds.
/// A chip the side's rules offer in a slot (`custom.offer`): the chip, the
/// marks its pick carries into the hand, whether the hand's picks list it,
/// and whether the cursor on it shades the screen (the dark chips' hover).
/// EXE4's two kinds, by the slot's flags: a dark chip offered to a dark
/// MegaMan (0x20: no marks, listed, shading, 0x0801E4DE) and JunkSoul's chip
/// offered again (0x10: marked 0x02, not listed, not shading though it be
/// a dark chip).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Offer {
    pub chip: FolderChip,
    pub marks: u8,
    pub listed: bool,
    pub shades: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlotKind {
    /// A dealt chip: entry `index` of the battle folder. `regular`: it is
    /// the folder's Regular chip.
    Chip { index: u8, regular: bool },
    /// A chip the screen offers from outside the folder: a link navi's own
    /// chip (`sub_80280A2`), once a round; one the side's rules offer
    /// (`custom.offer`: EXE4's dark chips, 0x0801DF38).
    Offered(FolderChip),
    /// The OK button.
    Ok,
    /// A cell of a button of the rules (docs/design/rules-in-luau.md §4.4:
    /// EXE6's ChpShufl re-deal and DustCross scrap, two cells wide on slots
    /// 8 and 9).
    Button { button: ButtonHandle, cell: ButtonCell },
    /// A chip position with no chip dealt.
    Empty,
    /// Not on this screen.
    Hidden,
}

impl SlotKind {
    /// The cursor never goes to these.
    pub fn is_absent(self) -> bool {
        matches!(self, SlotKind::Empty | SlotKind::Hidden)
    }
}

/// Which cell of a button a slot is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonCell {
    /// A button one cell wide.
    Only,
    /// The left and right cells of a button two wide.
    Left,
    Right,
}

/// Where a button of the rules sits on a screen, as the screen's extras say
/// when it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ButtonPlace {
    pub button: ButtonHandle,
    /// Its first slot, and how many it takes (1 or 2).
    pub slot: u8,
    pub cells: u8,
    /// Its uses on the screen.
    pub uses: u8,
    /// Its first cell's right neighbor and its last cell's left one, over
    /// the layout's.
    pub right: Option<u8>,
    pub left: Option<u8>,
    /// The chip it shows (its `chip`: EXE5's capsules), if it has one.
    pub chip: Option<ChipHandle>,
}

/// Whether a slot can be picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SlotState {
    #[default]
    Selectable,
    /// Grayed out: it doesn't go with the selection, or it can't be used
    /// now.
    Unavailable,
    /// Picked (a chip or Beast Out), or used up (a button).
    Selected,
}

/// A slot and its neighbors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    pub kind: SlotKind,
    /// UP and DOWN both move here.
    pub vertical: Option<u8>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub state: SlotState,
    /// Buttons: uses left this screen.
    pub uses_left: u8,
    /// A picked chip: the hand's modifier bits a button mixed into it
    /// (`custom.attach_to_last_pick`: EXE5's capsules, the slot's +4's bits
    /// 0x3E), and that button's slot (its +5). B on the chip clears them and
    /// frees the button.
    pub marks: u8,
    pub attached: Option<u8>,
    /// A button: the chip it shows (EXE5's capsules, the chip its slot's +8
    /// points at), which the chip window shows and R describes.
    pub face: Option<ChipHandle>,
}

/// Where a player's screen is. Tick counts start at 1 on the tick after
/// the one that entered the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// The window slides in (`sub_8026B04`, 10 ticks).
    Opening { tick: u8 },
    /// The window is in, and the screen sets its cursor's state up before
    /// it takes a choice (EXE4's selection state 0, 0x08020340: a tick, where
    /// the layout's `first_choosing_tick_reads_keys` says so). Drawn as
    /// choosing, but for the cursor.
    Settling,
    /// Picking chips (`sub_8026CCC`): the one state that takes the player's
    /// choices. (SELECT's hiding, R's description, L's message and the form
    /// list's browsing, states of the original's own, are the player's
    /// layer's: the screen chooses through them.)
    Choosing,
    /// A window of the rules is up (docs/design/rules-in-luau.md §4.4: EXE6's
    /// Beast Out, `sub_802770C`, and a Cross chosen, `sub_8027A58`): its
    /// `update` runs each tick, `tick` from 1, until it says it is done.
    Window { window: WindowHandle, tick: u16 },
    /// The selected chips are scrapped (DustCross's, `sub_8027406`), for
    /// the button in slot `button`. `done`: the last scrap is over; the
    /// next tick returns to choosing.
    Scrapping { button: u8, tick: u16, done: bool, scrapped: [Option<FolderChip>; MAX_SELECTIONS], count: u8 },
    /// ChpShufl re-deals (`sub_80271F8`, state 0x28): `deal` is the new
    /// order, drawn on the first tick; every 4 ticks the chips are shown
    /// shuffled again, and on the 32nd the deal lands. `started`: the first
    /// tick has run; `elapsed`: ticks since (`+0x40`).
    Redealing { button: u8, started: bool, elapsed: u8, deal: Deal },
    /// OK was pressed; the window slides out (`sub_8026BF4`, 10 ticks).
    Closing { tick: u8 },
    /// The Program Advance animation (`sub_8026DB0`).
    ProgramAdvance { anim: ProgramAdvanceAnimation },
    /// The result is on its way to the other player (`sub_8026DC4`);
    /// `started`: its first tick, which sends it, has run.
    Sending { started: bool },
    /// The player switched to `member` of their party (EXE5 DS's state 0x40,
    /// 0x020638F0: the GBA's gate's state, with the party's member): the
    /// screen fades to white, takes the member's navi and lays its slots out
    /// again, and fades back.
    Switching { stage: SwitchStage, member: u8 },
    /// ADD mode (EXE3): the player may freely pick up to 5 chips regardless of
    /// code or name; confirming discards those chips, closes with an empty
    /// turn hand, and expands future custom-screen hand capacity for the round.
    Adding { button: Option<u8> },
}

/// A switch's steps on the custom screen (EXE5 DS's state 0x40's sub-states).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SwitchStage {
    /// 0x0206390C: the fade to white starts.
    Out,
    /// 0x0206391C: once the fade is done, the switch is taken.
    Taken,
    /// 0x02063A24: the fade back runs; then the screen chooses again.
    In,
}

impl Phase {
    /// The screen counts toward the round's time limit (saito's own,
    /// `RoundSetup::custom_screen_limit`): from the tick its window is in
    /// until OK (hidden by its player's SELECT or not: the layer's).
    pub fn counts_time(&self) -> bool {
        self.chooses()
    }

    /// The screen chooses: the window is in and its own (EXE4's running
    /// state 4, 0x0801E3D8, whatever its selection's state), not sliding,
    /// playing the Program Advance or sending.
    pub fn chooses(&self) -> bool {
        matches!(
            self,
            Phase::Settling
                | Phase::Choosing
                | Phase::Adding { .. }
                | Phase::Window { .. }
                | Phase::Scrapping { .. }
                | Phase::Redealing { .. }
        )
    }

    /// The screen is actively accepting chip picks (normal choosing or ADD mode).
    pub fn is_picking(&self) -> bool {
        matches!(self, Phase::Choosing | Phase::Adding { .. })
    }
}

/// The chips a re-deal shuffles, in the order it walks the folder (the
/// buffer at `word_2036660`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Deal {
    pub chips: [Option<FolderChip>; FOLDER_SIZE],
    pub count: u8,
}

/// The Program Advance animation (`sub_802B734`, its state at
/// `word_2036660`): the screen fades, the Program Advance banner comes up
/// and holds while the picked chips' names and then the Program Advance's
/// are shown, then the banner goes and the screen comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ProgramAdvanceAnimation {
    /// +0: 0 before its first call (`sub_802B75C`), 4 running, 8 done.
    pub state: AnimationState,
    /// +1.
    pub step: ProgramAdvanceStep,
    /// +2: the step's entry ran.
    pub started: bool,
    /// +0x10.
    pub timer: u16,
    /// The console's screen fade: frames left (`SetScreenFade`, whose
    /// engine runs after the frame's logic).
    pub fade: u8,
}

/// `word_2036660`+0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AnimationState {
    #[default]
    Starting,
    Running,
    Done,
}

/// `sub_802B76C`'s steps (`off_802B784`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ProgramAdvanceStep {
    /// `sub_802B7A0`: fade the screen out, then put up the banner.
    #[default]
    FadeOut,
    /// `sub_802B7E0`: once the banner holds, 20 ticks.
    BannerIn,
    /// `sub_802B80C`: a picked chip's name every 8 ticks.
    Names,
    /// `sub_802B8E0`: 24 ticks.
    Pause,
    /// `sub_802B920`: the Program Advance's name; 96 ticks, then the
    /// banner is let go.
    Result,
    /// `sub_802B9B8`: once the banner is gone, fade the screen back in.
    BannerOut,
    /// `sub_802B9D4`: once it is back, done.
    FadeIn,
}

/// The Program Advance banner (`sub_802B7A0`): 0x24, or 0x34 for a recipe
/// of no chips.

/// Frames the animation's screen fades take (`SetScreenFade(0x14, 8)` out
/// to level 0x40, `SetScreenFade(0x10, 8)` back in to 0; the level starts
/// at 0, where every fade before the custom screen left it; a fade in
/// holds its first frame).
const FADE_OUT_FRAMES: u8 = 0x40 / 8;
/// The fades' speed of a switch on the screen (EXE5 DS's state 0x40:
/// `SetScreenFade(4, 0x20)` and `(0, 0x20)`).
const SWITCH_FADE_SPEED: u8 = 0x20;

/// The Program Advance's fade's speed (`SetScreenFade(0x14, 8)`).
const PROGRAM_ADVANCE_FADE_SPEED: u8 = 8;
const FADE_IN_FRAMES: u8 = 1 + 0x40 / 8;

/// What a tick of the screen asks the battle to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Request {
    /// OK: build the hand and the transform request, and close.
    Confirm,
    /// ADD confirm: discard picked chips, close with an empty turn hand, and
    /// increment the round's ADD hand-size bonus.
    ConfirmAdd,
    /// Send the result (the first tick of `Sending`).
    Send,
    /// The screen took a switch to this member of the party (EXE5 DS's
    /// 0x0206391C): it counts, and the navi's HP is kept in its blocks.
    Switched(u8),
}

/// A player's custom screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Screen {
    pub phase: Phase,
    pub slots: [Slot; MAX_SLOTS],
    /// The slot of the rules' button whose `pressed` runs (the choice's
    /// slot: what `custom.cursor_state`, `custom.pick`, `custom.sacrifice`
    /// and `custom.redeal` mean), while it runs.
    pub pressed: Option<u8>,
    /// Picked slots, in order.
    pub selection: [u8; MAX_SELECTIONS],
    pub selected: u8,
    /// Chips left in the folder when the screen opened.
    pub chips_left: u8,
    /// Chips dealt at most.
    pub hand_size: u8,
    /// The navi changes form (MegaMan: the dark chips' cursor and the
    /// window's colors are his).
    pub megaman: bool,
    /// The form a pick puts the navi in at the turn's start (EXE6's Beast
    /// Out, `+0x17`), and which of the rules' buttons or windows made it (a
    /// button's place, 0x100 past a window's).
    pub form: Option<saito_content_api::FormHandle>,
    pub form_owner: Option<u16>,
    /// The transform record's turns and alternate flag beside the form
    /// (EXE5's Soul Unison: +3 and +1, Chaos Unison), as the rules that set
    /// the form say.
    pub form_turns: u8,
    pub form_alternate: bool,
    /// A button of the rules picked in the place of the chip given up for it
    /// (EXE5's soul button, 0x080233E0): B on it puts the chip back, and at
    /// OK the chip leaves the folder where the button stands.
    pub trade: Option<Trade>,
    /// A button of the rules holding a chip taken out of the picks
    /// (`custom.hold_last_pick`: EXE5's Arm Change, 0x080236C0): B, with the
    /// picks as they were, puts it back; at OK the chip leaves the folder.
    pub hold: Option<Hold>,
    /// A Program Advance formed at OK: its animation runs after the
    /// window slides out.
    pub program_advance: Option<FormedAdvance>,
    /// The console's HUD banner as the screen uses it (the Program
    /// Advance's), stepped after the screen's logic each tick as the HUD
    /// task is.
    pub hud: Banner,
    /// The screen fade the screen runs on its console (Beast Out's, the
    /// Program Advance's, a Cross's white, a soul's flashes, a switch's),
    /// which its windows and a switch wait on (`custom.fading`): the
    /// console's first fade record, as the screen's decisions run it. (The
    /// dark chips' hover runs the same record in the original; it is the
    /// layer's here, `look::Hover`, and the record shown is the one started
    /// last.)
    pub fade: Fade,
    /// What the screen shows (presentation).
    pub look: ScreenLook,
    /// The chips the side's rules offer as the screen deals (`custom.offer`),
    /// by slot: the slots show them once laid out.
    pub offers: [Option<Offer>; MAX_SLOTS],
    /// The member of the party the screen is for, where the player switched
    /// to another than the one on the field (EXE5 DS's screen +0x10, the
    /// screen's navi): OK asks the turn's switch to it.
    pub member: Option<u8>,
}

/// A button picked in a chip's place (`custom.trade_last_pick`): the
/// button's slot, and the slot of the chip given up for it (EXE5's soul
/// button: slot 11's +4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Trade {
    pub button: u8,
    pub chip: u8,
}

/// A chip a button holds (`custom.hold_last_pick`): the button's slot, the
/// chip's slot (which stays picked), and how many picks there were without
/// it (EXE5's Arm Change: slot 8's +4 and +5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hold {
    pub button: u8,
    pub chip: u8,
    pub at: u8,
}

/// The last pick, as `custom.last_pick` gives it: its slot, its chip as the
/// screen checked it, whether it is the folder's Regular chip or a link
/// navi's own chip, and whether a button is attached to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LastPick {
    pub slot: u8,
    pub chip: FolderChip,
    pub regular: bool,
    pub navi_chip: bool,
    pub attached: bool,
}

/// What the screen reads of its player when it opens and while it runs.
#[derive(Clone, Copy)]
pub struct PlayerView<'a> {
    pub library: &'a dyn Library,
    pub stats: &'a NaviStats,
    pub emotion: Emotion,
    /// Chips sent this round, by class (`dword_20367E0`).
    pub class_uses: &'a ClassCounts,
    /// The round's Beast Out and Crosses so far.
    pub round: &'a RoundMemory,
    /// The screen's number in the round (1 = first).
    pub turn: u8,
    /// The folder's Regular chip hasn't been used yet.
    pub regular_pending: bool,
    /// Battle flag 0x40 (the own-gauges mode; never in a netbattle without chip gates).
    pub own_gauges: bool,
    /// Battle effects 0x200000 (random battles).
    pub random_battle: bool,
    /// The battle mode (the stage's).
    pub battle_mode: u8,
    /// The side's party, and the member its player asks to switch to this
    /// tick (its input record's: `Battle::switch_inputs`).
    pub party: &'a crate::party::Party,
    pub switch_request: Option<u8>,
    /// A netbattle's last turns (presentation: the window's block).
    pub late_turns: bool,
    /// L is the screen's run key (not in a round whose host took it).
    pub run_key: bool,
    /// Practice-only all-chips (`*`) sandbox flag.
    pub unrestricted_chips: bool,
}

/// What a player's screens remember through a round (`dword_20349A0`,
/// cleared on the round's first screen).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoundMemory {
    /// The link navis whose own chips were put in a hand this round (a bit
    /// each: the original's by the chip's place among them).
    pub navi_chips_used: u32,
    /// Persistent custom-screen hand-size bonus accumulated via ADD mode this
    /// round (capped at [`MAX_ADD_HAND_SIZE`]).
    pub add_bonus: u8,
}

impl std::hash::Hash for RoundMemory {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.navi_chips_used.hash(state);
        // Preserve exact EXE4–6 battle digests when ADD mode is unused.
        if self.add_bonus != 0 {
            1u8.hash(state);
            self.add_bonus.hash(state);
        }
    }
}

impl Screen {
    /// The screen a player gets when the custom screen opens (`sub_8026840`):
    /// compact the folder, deal, and lay out the slots. `turn`: the
    /// screen's number in the round (1 = first).
    pub fn open(
        folder: &mut BattleFolder,
        view: &PlayerView,
        turn: u8,
        console: &mut crate::console::Console,
        extras: &mut dyn super::Extras,
    ) -> Screen {
        let megaman = view.megaman();
        let mut screen = Screen {
            phase: Phase::Opening { tick: 0 },
            slots: [Slot {
                kind: SlotKind::Hidden,
                vertical: None,
                left: None,
                right: None,
                state: SlotState::Selectable,
                uses_left: 0,
                marks: 0,
                attached: None,
                face: None,
            }; MAX_SLOTS],
            pressed: None,
            selection: [0; MAX_SELECTIONS],
            selected: 0,
            chips_left: 0,
            hand_size: hand_size(view, turn),
            megaman,
            form: None,
            form_owner: None,
            form_turns: 0,
            form_alternate: false,
            trade: None,
            hold: None,
            program_advance: None,
            hud: Banner::default(),
            fade: super::look::CLEAR_FADE,
            look: ScreenLook::new(view.late_turns, false),
            offers: [None; MAX_SLOTS],
            member: None,
        };
        // The side's rules as the screen deals, on the folder as the last
        // screen left it and the framework's hand size (EXE5's opening,
        // 0x08022C5C: its dark chip offered, 0x08025114, after the hand
        // size, 0x08025BE4, before the folder closes up, 0x080250E6; the
        // hand size its rules give, NumberSoul's ten, comes after here,
        // which no deal sees: a MegaMan in a soul is dealt no dark chip).
        if !view.unrestricted_chips {
            extras.dealing(&mut screen, folder, console);
        }
        folder.compact();
        screen.chips_left = folder.count() as u8;
        // The side's rules as the screen opens (EXE6's: the round's
        // Beast Out and Crosses forgotten on its first screen, ChargeCross's
        // screens, the Crosses offered and the window's Cross tab).
        extras.opened(&mut screen);
        // sub_802A40C: the side's rules' hand size (EXE6's rules/cross's,
        // with ChargeCross's chips), else the framework's.
        screen.hand_size = if view.unrestricted_chips {
            view.library.layout().chip_slot_capacity()
        } else {
            extras.hand_size(&screen).unwrap_or_else(|| hand_size(view, turn))
        };
        screen.lay_out(view, extras);
        // EXE5's offer of a team navi's own chip (0x08023EFE) picks between
        // its table's two entries for the navi, the same chip, with a draw
        // of the console's RNG.
        if matches!(screen.slots[9].kind, SlotKind::Offered(_)) && view.library.navi_chip_draws(view.stats.navi) {
            console.rng.next();
        }
        // sub_8028476: the chip window shows the slot the cursor starts on
        // (the layer's: `Screen::first_cursor`).
        screen.show_chip_window();
        screen.draw_slots(folder, view);
        screen
    }

    /// The slot the cursor starts on as the screen opens (`sub_8027E2C`'s
    /// first slot there, then `sub_802806C`: a cursor on the first slot goes
    /// to the first dark chip dealt, as the class limits count it), or as a
    /// switch lays the slots out again (the first slot there): the player's
    /// layer's, which reads it of the screen.
    pub fn first_cursor(&self, folder: &BattleFolder, view: &PlayerView, opening: bool) -> u8 {
        let first = (0..MAX_SLOTS as u8).find(|&s| !self.slots[s as usize].kind.is_absent()).unwrap_or(OK_SLOT);
        if opening && first == 0 && !view.unrestricted_chips {
            if let Some(s) = (0..10u8).chain(12..MAX_SLOTS as u8).find(|&s| self.chip_in(s, folder).is_some_and(|c| is_dark(within_limit(c, view), view))) {
                return s;
            }
        }
        first
    }

    /// `sub_8027E2C`: the slots, the dealt chips and the cursor.
    fn lay_out(&mut self, view: &PlayerView, extras: &mut dyn super::Extras) {
        let layout = view.library.layout();
        for (slot, t) in self.slots.iter_mut().zip(layout.slots.iter()) {
            // (A slot that lists its moves has no neighbors of its own: its
            // keys look its lists up as they are read.)
            let (vertical, left, right) = match t.moves.neighbors() {
                Some((v, l, r)) => (Some(v), Some(l), Some(r)),
                None => (None, None, None),
            };
            *slot = Slot {
                kind: match t.kind {
                    TemplateSlot::ChipPosition => SlotKind::Empty,
                    TemplateSlot::Ok => SlotKind::Ok,
                    TemplateSlot::Hidden => SlotKind::Hidden,
                },
                vertical,
                left,
                right,
                state: SlotState::Selectable,
                uses_left: 0,
                marks: 0,
                attached: None,
                face: None,
            };
        }
        let dealt = self.chips_left.min(self.hand_size).min(layout.chip_slot_capacity());
        for i in 0..dealt {
            self.slots[chip_slot(i) as usize].kind = SlotKind::Chip { index: i, regular: i == 0 && view.regular_pending };
        }
        // The side's rules' buttons (EXE6's: DustCross's scrap,
        // `sub_8027F10`, else ChpShufl's re-deal, `sub_80280E0`), over the
        // chips dealt; the first to claim a slot keeps it.
        let mut taken = [false; MAX_SLOTS];
        for place in extras.buttons(self) {
            let cells = place.slot as usize..(place.slot + place.cells) as usize;
            if cells.end > MAX_SLOTS || taken[cells.clone()].iter().any(|&t| t) {
                continue;
            }
            taken[cells].fill(true);
            let state = extras.button_state(self, place.button).unwrap_or(SlotState::Selectable);
            let first = place.slot as usize;
            if place.cells == 1 {
                let d = self.slots[first];
                self.slots[first] = Slot {
                    kind: SlotKind::Button { button: place.button, cell: ButtonCell::Only },
                    right: place.right.or(d.right),
                    left: place.left.or(d.left),
                    state,
                    uses_left: place.uses,
                    face: place.chip,
                    ..d
                };
            } else {
                let d = self.slots[first];
                self.slots[first] = Slot {
                    kind: SlotKind::Button { button: place.button, cell: ButtonCell::Left },
                    right: place.right.or(d.right),
                    state,
                    uses_left: place.uses,
                    face: place.chip,
                    ..d
                };
                let d = self.slots[first + 1];
                self.slots[first + 1] =
                    Slot { kind: SlotKind::Button { button: place.button, cell: ButtonCell::Right }, left: place.left.or(d.left), ..d };
            }
        }
        if !view.unrestricted_chips
            && let Some(chip) = navi_chip(view)
        {
            // sub_80280A2: a link navi's own chip, once a round.
            self.slots[9].kind = SlotKind::Offered(chip);
        }
        // The chips the side's rules offer (EXE4's dark chips, 0x0801DF38:
        // slots 8 and 9), over what the screen dealt there.
        for (slot, offer) in self.offers.iter().enumerate().filter_map(|(s, o)| o.map(|o| (s, o))) {
            self.slots[slot].kind = SlotKind::Offered(offer.chip);
        }
        if layout.slots.iter().all(|s| s.moves.neighbors().is_some()) {
            self.fix_neighbors(layout);
        }
    }

    /// Where a direction key takes the cursor from slot `at` (none:
    /// nowhere): its neighbor (the neighbors model, fixed up as the screen
    /// opened; a button's own), else the first slot of its list that is
    /// there. (A button two cells wide is left by its ends: LEFT from its
    /// right cell reads its left cell's list, RIGHT from its left cell its
    /// right cell's. EXE4's SHUFFLE: LEFT from either cell is slot 8's,
    /// 0x0802044E, RIGHT goes on to OK, 0x0802041C.) The player's layer's
    /// cursor goes by it.
    pub fn target_from(&self, at: u8, key: ScreenKey, layout: &CustomScreenLayout) -> Option<u8> {
        if at == OK_SLOT && key == ScreenKey::Down && layout.ok_down_requires_empty_selection() && !self.selection().is_empty() {
            return None;
        }
        let here = &self.slots[at as usize];
        let own = match key {
            ScreenKey::Up | ScreenKey::Down => here.vertical,
            ScreenKey::Left => here.left,
            ScreenKey::Right => here.right,
            _ => None,
        };
        if own.is_some() || matches!(layout.slots[at as usize].moves, SlotMoves::Neighbors { .. }) {
            return own;
        }
        let end = match (here.kind, key) {
            (SlotKind::Button { cell: ButtonCell::Right, .. }, ScreenKey::Left) => at - 1,
            (SlotKind::Button { cell: ButtonCell::Left, .. }, ScreenKey::Right) => at + 1,
            _ => at,
        };
        let SlotMoves::Candidates { up, down, left, right, .. } = &layout.slots[end as usize].moves else { return None };
        let list = match key {
            ScreenKey::Up => up,
            ScreenKey::Down => down,
            ScreenKey::Left => left,
            _ => right,
        };
        list.iter().copied().find(|&s| !self.slots[s as usize].kind.is_absent())
    }

    /// `sub_8027F42`: point neighbors that are absent at the next slot
    /// present along the row's scan list.
    fn fix_neighbors(&mut self, layout: &CustomScreenLayout) {
        let absent = |slots: &[Slot; MAX_SLOTS], s: u8| slots[s as usize].kind.is_absent();
        for s in (0..SLOTS as u8).rev() {
            let d = self.slots[s as usize];
            if d.kind.is_absent() {
                continue;
            }
            let bottom = s != OK_SLOT && s >= 5;
            let mut fixed = d;
            if d.vertical.is_some_and(|v| absent(&self.slots, v)) {
                fixed.vertical = None;
            }
            if d.left.is_some_and(|l| absent(&self.slots, l)) {
                let from = if bottom && matches!(d.kind, SlotKind::Button { cell: ButtonCell::Right, .. }) { s - 1 } else { s };
                let list: &[u8] = if bottom { &layout.left_scan_bottom } else { &layout.left_scan_top };
                let n = scan(list, layout.left_scan_start[from as usize], |x| absent(&self.slots, x));
                fixed.left = (n != from).then_some(n);
            }
            if d.right.is_some_and(|r| absent(&self.slots, r)) {
                let from = if bottom && matches!(d.kind, SlotKind::Button { cell: ButtonCell::Left, .. }) { s + 1 } else { s };
                let list: &[u8] = if bottom { &layout.right_scan_bottom } else { &layout.right_scan_top };
                let n = scan(list, layout.right_scan_start[from as usize], |x| absent(&self.slots, x));
                fixed.right = (n != from).then_some(n);
            }
            self.slots[s as usize] = fixed;
        }
    }

    /// The chips dealt, by slot.
    pub fn dealt<'a>(&'a self, folder: &'a BattleFolder) -> impl Iterator<Item = (u8, FolderChip)> + 'a {
        (0..MAX_SLOTS as u8).filter_map(move |s| self.chip_in(s, folder).map(|c| (s, c)))
    }

    /// EXE5 DS's 0x0200C82C (state 4's check each tick): the member of the
    /// party the player's switch request names (its input record's,
    /// 0x0201352C: busy, refused with its sound by the side's rules), unless
    /// the battle mode is another than 0 and 8 or it is the screen's own
    /// navi. (It refuses a navi number past 12 too, which no member is, and
    /// offline a switch to MegaMan in some story states, which no battle of
    /// the engine's is in.)
    fn switch_asked(&self, view: &PlayerView, extras: &mut dyn super::Extras) -> Option<u8> {
        if !matches!(view.battle_mode, 0 | 8) {
            return None;
        }
        let member = view.switch_request?;
        let asked = view.party.member(member)?;
        if extras.member_busy(member) {
            return None;
        }
        let own = self.member.and_then(|m| view.party.member(m)).map_or(view.stats.navi, |s| s.navi);
        (asked.navi != own).then_some(member)
    }

    /// A tick of EXE5 DS's state 0x40 (0x020638F0): the fade to white
    /// (0x0206390C, speed 0x20); once it is done, the switch taken
    /// (0x0206391C): the screen's navi the member's, the picks dropped and
    /// the slots laid out again for it (`sub_8027E2C`), the chip window, its
    /// emblem (`sub_802812C`), the fade back and the switch's sound; then,
    /// the fade done, the choosing again (0x02063A24).
    fn switch_step(&mut self, stage: SwitchStage, member: u8, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) -> Option<Request> {
        match stage {
            SwitchStage::Out => {
                self.start_fade(FadeMode::EndToWhite, SWITCH_FADE_SPEED);
                self.phase = Phase::Switching { stage: SwitchStage::Taken, member };
                None
            }
            SwitchStage::Taken => {
                if self.fade.active() {
                    return None;
                }
                self.member = (member != view.party.active).then_some(member);
                let stats = view.party.member(member).unwrap_or(view.stats);
                let navi_view = PlayerView { stats, ..*view };
                self.megaman = navi_view.megaman();
                self.hand_size = if navi_view.unrestricted_chips {
                    navi_view.library.layout().chip_slot_capacity()
                } else {
                    extras.hand_size(self).unwrap_or_else(|| hand_size(&navi_view, view.turn))
                };
                self.selection = [0; MAX_SELECTIONS];
                self.selected = 0;
                self.trade = None;
                self.hold = None;
                self.form = None;
                self.form_owner = None;
                self.form_turns = 0;
                self.form_alternate = false;
                self.look.column = [None; MAX_SELECTIONS];
                self.look.column_kept = None;
                self.look.face = None;
                self.look.draw(Draw::Held(false));
                self.lay_out(&navi_view, extras);
                self.look.draw(Draw::LaidOut);
                self.show_chip_window();
                self.draw_slots(folder, &navi_view);
                self.start_fade(FadeMode::IntroFromWhite, SWITCH_FADE_SPEED);
                self.look.play(ScreenSound::NaviSwitch);
                self.phase = Phase::Switching { stage: SwitchStage::In, member };
                Some(Request::Switched(member))
            }
            SwitchStage::In => {
                if !self.fade.active() {
                    self.phase = Phase::Choosing;
                }
                None
            }
        }
    }

    /// The chip a slot shows, if it is a chip slot.
    pub fn chip_in(&self, slot: u8, folder: &BattleFolder) -> Option<FolderChip> {
        match self.slots[slot as usize].kind {
            SlotKind::Chip { index, .. } => folder.chips[index as usize],
            SlotKind::Offered(c) => Some(c),
            _ => None,
        }
    }

    /// The picked slots, in order.
    pub fn selection(&self) -> &[u8] {
        &self.selection[..self.selected as usize]
    }

    /// Whether the window is on screen (for the HUD), as far as the screen
    /// says: its player's SELECT may hide it too (the layer's).
    pub fn window_shown(&self) -> bool {
        !matches!(self.phase, Phase::Closing { .. } | Phase::ProgramAdvance { .. } | Phase::Sending { .. })
    }

    /// The screen's fade starts (`SetScreenFade` on its console's first
    /// record): from the level where the record is.
    pub(crate) fn start_fade(&mut self, mode: FadeMode, speed: u8) {
        self.fade.start(mode, speed);
        self.look.draw(Draw::FadeStarted);
    }

    /// `sub_80062D0`, `sub_80062D6`: both fade records cleared at once, the
    /// hover's (the layer's) too.
    fn clear_fades(&mut self) {
        self.fade = super::look::CLEAR_FADE;
        self.look.draw(Draw::FadesCleared);
    }

    /// One tick of the screen with the player's choice of the tick, if any,
    /// on the player's console (its RNG, for ChpShufl's re-deal, and its
    /// camera), then the console's HUD banner.
    pub fn tick(
        &mut self,
        choice: Option<ScreenChoice>,
        view: &PlayerView,
        folder: &mut BattleFolder,
        console: &mut Console,
        extras: &mut dyn super::Extras,
    ) -> Option<Request> {
        self.run(choice, false, view, folder, console, extras)
    }

    /// A tick of the screen whose time is up (the round's time limit,
    /// saito's own: `RoundSetup::custom_screen_limit`), as [`Screen::tick`]
    /// but taking no choice: it ends as if OK were pressed, with the chips
    /// picked so far. A window of the rules goes first, silently (as if it
    /// were cancelled: what its rules noted stays, what they hadn't yet
    /// doesn't count, and its fades and the dark chip's hover are cleared).
    /// A scrap or a re-deal runs to its end first (it takes no choice), and
    /// the tick after it OK is pressed. (What the player's layer has up over
    /// the chips, SELECT's hiding, a description, the run message or the form
    /// list, goes as silently: the layer's.)
    pub fn tick_time_up(&mut self, view: &PlayerView, folder: &mut BattleFolder, console: &mut Console, extras: &mut dyn super::Extras) -> Option<Request> {
        self.run(None, true, view, folder, console, extras)
    }

    /// A tick: `choice` the player's, `time_up` the time limit's last.
    fn run(
        &mut self,
        choice: Option<ScreenChoice>,
        time_up: bool,
        view: &PlayerView,
        folder: &mut BattleFolder,
        console: &mut Console,
        extras: &mut dyn super::Extras,
    ) -> Option<Request> {
        self.look.drawn = Default::default();
        if time_up {
            self.leave_for_ok(view);
        }
        let request = self.step(choice, time_up, view, folder, console, extras);
        // (The dark chip's hover runs here, after the tick's state: the
        // layer's, as it reads where the cursor is.)
        self.hud.tick();
        if let Phase::ProgramAdvance { anim } = &mut self.phase {
            anim.fade = anim.fade.saturating_sub(1);
        }
        // (SetScreenFade's records, the console's: a fade toward clear ends
        // as the rules' do.)
        self.fade.step(view.library.fade_clear());
        request
    }

    /// `sub_80279C8`: the emblem, the Regular chip's frame and the last
    /// turns' block, drawn by the window's frame counter.
    pub(crate) fn draw_window(&mut self, folder: &BattleFolder) {
        self.look.draw_emblem(0);
        self.look.draw_regular(folder.regular_pending, false);
        self.look.draw_turn_limit();
    }

    /// EXE4's choosing tick's start (0x0801E3DA, 0x0801E3DE), whatever its
    /// selection's state: the last turns' block by the frame so far, then
    /// the frame counts on.
    fn count_choosing_frame(&mut self) {
        self.look.draw_turn_limit();
        self.look.count_frame();
    }

    /// EXE4's 0x08020A0A: a state of the choosing (a window of the rules)
    /// gives way to the one it came from, which the choosing's tick then
    /// draws (0x0801E3F2, 0x0801E412): the Regular chip's frame and the
    /// cursor, by the frame counted.
    fn draw_choosing_return(&mut self, folder: &BattleFolder) {
        self.look.draw_regular(folder.regular_pending, true);
        self.draw_cursor();
    }

    /// The cursor as the choosing's state draws it: on a chip, with the chip
    /// window's element icon (EXE4's chips' state, 0x08020D8C: the cursor
    /// then 0x0801EECC, unless the slot is a button's, its flag 8; OK's and
    /// the button's states draw the cursor alone, 0x08020DBC, 0x08020DD0).
    fn draw_cursor(&mut self) {
        self.look.draw(Draw::Cursor);
        self.look.draw(Draw::ElementOnChip);
    }

    /// `sub_802A394`'s part of the slot: a chip that, as it counts in a
    /// selection, is dark; on a chip the rules offered, what the offer says
    /// (EXE4's 0x0801E4CC reads its slot's flag). The player's layer asks it
    /// of the slot under its cursor (the dark chip's hover).
    pub fn shades_at(&self, slot: u8, view: &PlayerView, folder: &BattleFolder) -> bool {
        let at = slot as usize;
        let offered = self.offers[at].filter(|_| matches!(self.slots[at].kind, SlotKind::Offered(_)));
        match offered {
            Some(offer) => offer.shades,
            None => self.chip_in(slot, folder).is_some_and(|c| is_dark(checked(c, view), view)),
        }
    }

    /// `time_up`: choosing, OK is pressed whatever the choice (the round's
    /// time limit).
    fn step(
        &mut self,
        choice: Option<ScreenChoice>,
        time_up: bool,
        view: &PlayerView,
        folder: &mut BattleFolder,
        console: &mut Console,
        extras: &mut dyn super::Extras,
    ) -> Option<Request> {
        match self.phase {
            Phase::Opening { tick } => {
                // sub_8026B04: the window moves in 12 pixels a tick.
                let tick = tick + 1;
                if tick == 1 {
                    self.look.play(ScreenSound::Open);
                }
                self.phase = if tick < 10 {
                    Phase::Opening { tick }
                } else if view.library.layout().first_choosing_tick_reads_keys {
                    Phase::Choosing
                } else {
                    Phase::Settling
                };
                self.look.set_frame(SLIDE - SLIDE_STEP * tick as u32);
                self.look.draw_emblem(self.look.frame);
                // (EXE4's slide in draws the chip window's element icon each
                // tick of a screen that dealt from a folder with chips,
                // 0x0801E306: the screen's +0x15 and +0x11.)
                if self.chips_left != 0 && self.hand_size != 0 {
                    self.look.draw(Draw::Element);
                }
                None
            }
            Phase::Settling => {
                // EXE4's 0x08020340: the cursor's state put back, no choice
                // taken. (What its tick draws, the choosing's, is the
                // layer's.)
                self.phase = Phase::Choosing;
                None
            }
            // EXE5 DS's 0x02063038: a switch the screen takes leaves the rest
            // of the choosing's tick undone.
            Phase::Choosing if !time_up && self.switch_asked(view, extras).is_some() => {
                let member = self.switch_asked(view, extras).expect("asked");
                self.phase = Phase::Switching { stage: SwitchStage::Out, member };
                None
            }
            Phase::Switching { stage, member } => self.switch_step(stage, member, view, folder, extras),
            Phase::Choosing => {
                // sub_8026CCC: the player's choice (what its tick draws, the
                // cursor, the emblem, the Regular chip's frame, the last
                // turns' block and the frame's count, is the layer's).
                if time_up {
                    self.press_ok(view)
                } else {
                    choice.and_then(|c| self.choose(c, view, folder, console, extras))
                }
            }
            Phase::Adding { .. } => {
                if time_up {
                    if self.selected > 0 {
                        self.press_ok_add(view)
                    } else {
                        self.cancel_add();
                        self.press_ok(view)
                    }
                } else {
                    choice.and_then(|c| self.choose_adding(c, view, folder, console, extras))
                }
            }
            Phase::Window { window, tick } => {
                // The rules' window (EXE6's Beast Out, `sub_802770C`): its
                // update, then back to choosing when it is done (unless it
                // moved the screen on itself). (A window that is a state of
                // the choosing, EXE4's Double Soul's choice, runs the
                // choosing's tick around it: the last turns' block and the
                // frame first, then the emblem and the Regular chip's frame,
                // and the tick it gives way the cursor of the choosing:
                // 0x0801E3D8, 0x0802095E. Its view's sprites are the
                // frontend's, from its state.)
                let in_choosing = view.library.layout().states_in_choosing;
                if in_choosing {
                    self.count_choosing_frame();
                }
                let tick = tick.saturating_add(1);
                self.phase = Phase::Window { window, tick };
                let stays = extras.window_update(self, folder, console, window);
                if !stays && self.phase == (Phase::Window { window, tick }) {
                    self.phase = Phase::Choosing;
                }
                if in_choosing {
                    self.look.draw_emblem(0);
                    if self.phase == Phase::Choosing {
                        self.draw_choosing_return(folder);
                    } else {
                        self.look.draw_regular(folder.regular_pending, true);
                    }
                }
                None
            }
            Phase::Scrapping { .. } => {
                // sub_8027406: every tick also draws the emblem and the
                // Regular chip's frame.
                self.scrap(view, folder, extras);
                self.look.draw_emblem(0);
                self.look.draw_regular(folder.regular_pending, false);
                None
            }
            Phase::Redealing { .. } => {
                // sub_80271F8: every tick also draws the emblem and the
                // Regular chip's frame.
                self.redeal(view, folder, console, extras);
                self.look.draw_emblem(0);
                self.look.draw_regular(folder.regular_pending, false);
                None
            }
            Phase::Closing { tick } => {
                // sub_8026BF4: the window moves out 12 pixels a tick; its
                // first tick takes the last turns' block off.
                let tick = tick + 1;
                if tick == 1 {
                    self.look.draw(Draw::TurnLimitOff);
                }
                self.look.set_frame(SLIDE_STEP * tick as u32);
                self.look.draw_emblem(self.look.frame);
                self.phase = match tick {
                    // (The animation's first tick only starts it, or, as the
                    // screen's own state, runs its first step: the rules'
                    // `in_screen_state`.)
                    10 if self.program_advance.is_some() => {
                        let own = view.library.layout().program_advances.in_screen_state;
                        let state = if own { AnimationState::Running } else { AnimationState::Starting };
                        Phase::ProgramAdvance { anim: ProgramAdvanceAnimation { state, ..Default::default() } }
                    }
                    10 => Phase::Sending { started: false },
                    _ => Phase::Closing { tick },
                };
                None
            }
            Phase::ProgramAdvance { mut anim } => {
                let pa = self.program_advance.expect("a Program Advance formed");
                // sub_802B734: the animation's own counter, every tick.
                self.look.pa_ticks = self.look.pa_ticks.wrapping_add(1);
                self.phase = match anim.state {
                    // sub_802B75C
                    AnimationState::Starting => {
                        anim.state = AnimationState::Running;
                        Phase::ProgramAdvance { anim }
                    }
                    AnimationState::Running => {
                        self.animate_program_advance(&mut anim, pa, view);
                        // (As the screen's own state, its last step goes on
                        // to the send at once: EXE4's 0x0801E8AC.)
                        let own = view.library.layout().program_advances.in_screen_state;
                        if own && anim.state == AnimationState::Done {
                            Phase::Sending { started: false }
                        } else {
                            Phase::ProgramAdvance { anim }
                        }
                    }
                    // sub_802B766: done; on to sending (state 0x14).
                    AnimationState::Done => Phase::Sending { started: false },
                };
                None
            }
            Phase::Sending { started: false } => {
                self.phase = Phase::Sending { started: true };
                Some(Request::Send)
            }
            Phase::Sending { started: true } => None,
        }
    }

    /// `sub_802B76C`: one step of the Program Advance animation.
    fn animate_program_advance(&mut self, anim: &mut ProgramAdvanceAnimation, pa: FormedAdvance, view: &PlayerView) {
        use ProgramAdvanceStep as S;
        let next = |anim: &mut ProgramAdvanceAnimation, step| {
            anim.step = step;
            anim.started = false;
            anim.timer = 0;
        };
        if matches!(anim.step, S::Names | S::Pause | S::Result) {
            self.look.blink_program_advance();
        }
        match anim.step {
            S::FadeOut => {
                if !anim.started {
                    anim.started = true;
                    anim.fade = FADE_OUT_FRAMES;
                    // sub_802B9FE(0); the screen fades a quarter of the way.
                    self.look.pa_palette = 0;
                    self.start_fade(FadeMode::ProgramAdvance, PROGRAM_ADVANCE_FADE_SPEED);
                    return;
                }
                if anim.fade != 0 {
                    return;
                }
                let id = view.library.program_advance_banner(pa.len != 0);
                self.hud.start(id, view.library.banner_holds(id), view.library.banner_steps());
                next(anim, S::BannerIn);
            }
            S::BannerIn => {
                if !anim.started {
                    if self.hud.status() != BannerStatus::Holding {
                        return;
                    }
                    anim.started = true;
                }
                anim.timer += 1;
                if anim.timer >= 0x14 {
                    next(anim, S::Names);
                    self.look.pa_ticks = 0;
                }
            }
            S::Names => {
                // A name every 8 ticks (drawn only), the recipe's with a
                // sound.
                let old = anim.timer;
                anim.timer = old + 1;
                if old & 7 != 0 {
                    return;
                }
                let k = old >> 3;
                if (pa.start as u16..(pa.start + pa.len) as u16).contains(&k) {
                    self.look.play(ScreenSound::ProgramAdvancePart);
                }
                if (anim.timer >> 3) + 1 >= pa.picks as u16 {
                    next(anim, S::Pause);
                }
            }
            S::Pause => {
                anim.timer += 1;
                if anim.timer >= 0x18 {
                    next(anim, S::Result);
                }
            }
            S::Result => {
                // The Program Advance's name shows at 16 ticks.
                anim.timer += 1;
                if anim.timer == 0x10 {
                    self.look.play(ScreenSound::ProgramAdvance);
                }
                if anim.timer >= 0x60 {
                    next(anim, S::BannerOut);
                    // sub_801E780
                    self.hud.release();
                }
            }
            S::BannerOut => {
                if self.hud.status() == BannerStatus::Done {
                    next(anim, S::FadeIn);
                    // (A fade toward clear that ends past its target takes a
                    // step more: the rules' `effects.fade_clear`, EXE4's.)
                    let past = view.library.fade_clear() == crate::content::FadeClear::PastTarget;
                    anim.fade = FADE_IN_FRAMES + past as u8;
                    self.start_fade(FadeMode::ProgramAdvanceBack, PROGRAM_ADVANCE_FADE_SPEED);
                }
            }
            S::FadeIn => {
                if anim.fade == 0 {
                    anim.state = AnimationState::Done;
                }
            }
        }
    }

    /// State 4 (`sub_8028B74`): the player's choice of the tick, as the key
    /// that made it was (one a tick): A on a chip, OK or a button, B, or the
    /// rules' form list's entry chosen.
    fn choose(
        &mut self,
        choice: ScreenChoice,
        view: &PlayerView,
        folder: &mut BattleFolder,
        console: &mut Console,
        extras: &mut dyn super::Extras,
    ) -> Option<Request> {
        match choice {
            ScreenChoice::Pick(slot) => self.pick(slot, view, folder, extras),
            ScreenChoice::Press(slot) => return self.press(slot, folder, console, extras),
            ScreenChoice::Ok => return self.press_ok(view),
            ScreenChoice::TakeBack => self.deselect(view, folder, extras),
            // (A list whose rules take no choice of it: nothing.)
            ScreenChoice::ChooseForm(entry) => extras.choose_form(self, folder, entry),
            ScreenChoice::Unpick(place) => self.unpick(place, view, folder, extras),
            ScreenChoice::Unchoose => self.unchoose(view, folder, extras),
            ScreenChoice::Release(slot) => self.release(slot, view, folder, extras),
        }
        None
    }

    /// ADD mode choices: free-pick up to 5 chips regardless of code/name,
    /// take back picks (or exit ADD mode when 0 picks remain), or confirm ADD
    /// to discard picks and expand future hand capacity.
    fn choose_adding(
        &mut self,
        choice: ScreenChoice,
        view: &PlayerView,
        folder: &mut BattleFolder,
        console: &mut Console,
        extras: &mut dyn super::Extras,
    ) -> Option<Request> {
        match choice {
            ScreenChoice::Pick(slot) => self.pick(slot, view, folder, extras),
            ScreenChoice::Press(slot) => return self.press(slot, folder, console, extras),
            ScreenChoice::Ok => return self.press_ok_add(view),
            ScreenChoice::TakeBack => {
                if self.selected == 0 {
                    self.cancel_add();
                    self.after_taking_back(view, folder, extras);
                } else {
                    self.deselect(view, folder, extras);
                }
            }
            ScreenChoice::Unpick(place) => self.unpick(place, view, folder, extras),
            _ => self.look.play(ScreenSound::Refused),
        }
        None
    }

    /// A on a chip slot (`sub_8028CCC`; EXE4's 0x0801F73C refuses a chip that
    /// counts as the invalid chip too). A slot of another kind (the choice
    /// came for a slot laid out since) does nothing, as A on an empty slot.
    fn pick(&mut self, slot: u8, view: &PlayerView, folder: &mut BattleFolder, extras: &mut dyn super::Extras) {
        let Some(&here) = self.slots.get(slot as usize) else { return };
        if !matches!(here.kind, SlotKind::Chip { .. } | SlotKind::Offered(_)) {
            return;
        }
        let invalid = view.library.layout().invalid_picks == InvalidPicks::Refused && self.chip_in(slot, folder).is_some_and(|c| is_invalid(c, view));
        if here.state != SlotState::Selectable || self.selected as usize >= MAX_SELECTIONS || invalid {
            self.look.play(ScreenSound::Refused);
            return;
        }
        self.push_selection(slot);
        self.slots[slot as usize].state = SlotState::Selected;
        self.look.play(ScreenSound::Pick);
        self.update_availability(view, folder, extras);
        // The pick's icon in the column, and the emblem spins.
        self.look.column[self.selected as usize - 1] = self.chip_in(slot, folder).map(|c| checked(c, view));
        self.look.draw(Draw::Spin);
        // sub_802A00C: the side's rules (EXE6's BeastOut chip starts
        // its animation).
        if let Some(c) = self.chip_in(slot, folder) {
            extras.chip_picked(self, folder, c.id);
        }
    }

    /// A on a button of the rules (EXE6's: the scrap, `sub_8028E04`; the
    /// re-deal, `sub_8028DD6`; Beast Out, `sub_8028D6C`): its `pressed`,
    /// which may start the shared machinery (`custom.sacrifice`,
    /// `custom.redeal`), on the side's console (EXE4's SHUFFLE makes its deal
    /// with the press, 0x0802037E: its RNG1's draws). A slot that isn't a
    /// button's does nothing.
    fn press(&mut self, slot: u8, folder: &mut BattleFolder, console: &mut Console, extras: &mut dyn super::Extras) -> Option<Request> {
        let Some(SlotKind::Button { button, .. }) = self.slots.get(slot as usize).map(|s| s.kind) else { return None };
        let was_closing = matches!(self.phase, Phase::Closing { .. });
        self.pressed = Some(slot);
        extras.button_pressed(self, folder, console, button);
        self.pressed = None;
        if !was_closing && matches!(self.phase, Phase::Closing { tick: 0 }) {
            Some(Request::ConfirmAdd)
        } else {
            None
        }
    }

    /// Time is up: a window of the rules goes, silently, for OK to be
    /// pressed this tick (a scrap or a re-deal stays to its end), as if
    /// cancelled, its fades and the dark chip's hover cleared; a hover that
    /// runs only while choosing ends too, as it would not run again.
    fn leave_for_ok(&mut self, view: &PlayerView) {
        let hover = &view.library.layout().hover;
        if matches!(self.phase, Phase::Window { .. }) {
            self.clear_fades();
            self.look.draw(Draw::HoverCleared);
        }
        if matches!(self.phase, Phase::Settling | Phase::Window { .. }) {
            self.phase = Phase::Choosing;
        }
        if self.phase.is_picking() && hover.runs == HoverRuns::WhileChoosing {
            self.look.draw(Draw::HoverCleared);
        }
    }

    /// OK (`sub_8028D3A`): the battle builds the hand and the transform
    /// request, then the window slides out.
    fn press_ok(&mut self, view: &PlayerView) -> Option<Request> {
        self.phase = Phase::Closing { tick: 0 };
        self.look.play(ScreenSound::Ok);
        if view.library.layout().fades_clear_at_ok {
            self.clear_fades();
        }
        Some(Request::Confirm)
    }

    /// Confirm ADD mode: discard picked chips, close with an empty turn hand,
    /// and expand the side's ADD hand capacity for the rest of the round.
    pub fn confirm_add(&mut self, view: &PlayerView) {
        self.press_ok_add(view);
    }

    fn press_ok_add(&mut self, view: &PlayerView) -> Option<Request> {
        self.phase = Phase::Closing { tick: 0 };
        self.look.play(ScreenSound::Ok);
        if view.library.layout().fades_clear_at_ok {
            self.clear_fades();
        }
        Some(Request::ConfirmAdd)
    }

    /// `custom.start_add`: enter ADD mode (EXE3), optionally highlighting the
    /// ADD button slot `button` as selected and unlocking unpicked chip slots.
    pub fn start_add(&mut self, button: Option<u8>) {
        if let Some(slot) = button {
            self.slots[slot as usize].state = SlotState::Selected;
        }
        self.phase = Phase::Adding { button };
        self.look.play(ScreenSound::Pick);
        let full = self.selected as usize >= MAX_SELECTIONS;
        if !full {
            for s in (0..10usize).chain(12..MAX_SLOTS) {
                if matches!(self.slots[s].kind, SlotKind::Chip { .. } | SlotKind::Offered(_))
                    && self.slots[s].state == SlotState::Unavailable
                {
                    self.slots[s].state = SlotState::Selectable;
                }
            }
        }
    }

    /// `custom.cancel_add`: exit ADD mode back to normal choosing. Returns
    /// true when the screen was in ADD mode.
    pub fn cancel_add(&mut self) -> bool {
        let Phase::Adding { button } = self.phase else { return false };
        self.phase = Phase::Choosing;
        if let Some(slot) = button {
            self.slots[slot as usize].state = SlotState::Selectable;
        }
        true
    }

    /// Whether the screen is currently in ADD mode.
    pub fn is_adding(&self) -> bool {
        matches!(self.phase, Phase::Adding { .. })
    }

    /// The rules' buttons that say (EXE6's Beast Out, `sub_8028F48`; its
    /// scrap, `sub_8028F84`), unless used up or picked.
    pub(crate) fn refresh_buttons(&mut self, extras: &mut dyn super::Extras) {
        for s in 0..MAX_SLOTS {
            if let SlotKind::Button { button, cell: ButtonCell::Only | ButtonCell::Left } = self.slots[s].kind
                && self.slots[s].state != SlotState::Selected
                && let Some(state) = extras.button_state(self, button)
            {
                self.slots[s].state = state;
            }
        }
    }

    /// `custom.pick`: the slot of the button pressed is picked. False when
    /// no button's `pressed` runs.
    pub fn pick_pressed(&mut self) -> bool {
        let Some(slot) = self.pressed else { return false };
        self.push_selection(slot);
        true
    }

    /// `custom.play`: a screen sound by its name.
    pub fn play_named(&mut self, name: &str) -> bool {
        let sound = match name {
            "pick" => ScreenSound::Pick,
            "refused" => ScreenSound::Refused,
            "back" => ScreenSound::Back,
            "cancel" => ScreenSound::Cancel,
            "cursor" => ScreenSound::Cursor,
            "description" => ScreenSound::Description,
            "program_advance_part" => ScreenSound::ProgramAdvancePart,
            "program_advance" => ScreenSound::ProgramAdvance,
            "redeal" => ScreenSound::Redeal,
            _ => return false,
        };
        self.look.play(sound);
        true
    }

    /// `custom.set_column_icon`: the last pick's cell of the column shows
    /// `chip` (EXE6's Beast Out: the BeastOut chip, `sub_802A034`).
    pub fn set_column_icon(&mut self, chip: Option<ChipHandle>) {
        if self.selected > 0 {
            self.look.column[self.selected as usize - 1] = chip.map(|id| FolderChip { id, code: ChipCode(0) });
        }
    }

    /// `custom.open_window`: `ticks` the ticks it has had already.
    pub fn open_window(&mut self, window: WindowHandle, ticks: u16) {
        self.phase = Phase::Window { window, tick: ticks };
    }

    /// The window's ticks so far (from 1), if one is up.
    pub fn window_tick(&self) -> Option<u16> {
        match self.phase {
            Phase::Window { tick, .. } => Some(tick),
            _ => None,
        }
    }

    /// `custom.pick_first` (`sub_8027796`, `sub_8027672`): the last pick
    /// goes first in the selection, so B takes it back last, and the
    /// column follows, `icon` first (else the first pick's chip).
    pub fn pick_first(&mut self, folder: &BattleFolder, icon: Option<ChipHandle>) {
        let n = self.selected as usize;
        self.selection[..n].rotate_right(1);
        let first = match icon {
            Some(id) => Some(FolderChip { id, code: ChipCode(0) }),
            None => self.chip_in(self.selection[0], folder),
        };
        self.reorder_column(folder, first);
    }

    /// The slot of the button pressed (its first cell), while its
    /// `pressed` runs.
    pub fn pressed_button_slot(&self) -> Option<u8> {
        self.pressed.and_then(|slot| self.button_slot(slot))
    }

    /// The first cell of the button on slot `slot`, if a button is there.
    pub fn button_slot(&self, slot: u8) -> Option<u8> {
        match self.slots.get(slot as usize)?.kind {
            SlotKind::Button { cell: ButtonCell::Right, .. } => Some(slot - 1),
            SlotKind::Button { .. } => Some(slot),
            _ => None,
        }
    }

    /// `custom.refuse`: the refusal sound.
    pub fn refuse(&mut self) {
        self.look.play(ScreenSound::Refused);
    }

    /// `custom.sacrifice` (EXE6's scrap, `sub_8028E04`): the pick's sound,
    /// and the picked chips are scrapped for the button `button`.
    pub fn start_sacrifice(&mut self, button: u8) {
        self.look.play(ScreenSound::Pick);
        self.phase = Phase::Scrapping { button, tick: 0, done: false, scrapped: [None; MAX_SELECTIONS], count: 0 };
    }

    /// `custom.redeal` (EXE6's ChpShufl, `sub_8028DD6`; EXE5's SearchSoul's
    /// Shuffle, 0x080249B0): the chips not picked are dealt again, for the
    /// button `button`. (EXE6's plays a sound as it starts, which its
    /// button's content plays: EXE5's plays none.)
    pub fn start_redeal(&mut self, button: u8) {
        let deal = Deal { chips: [None; FOLDER_SIZE], count: 0 };
        self.phase = Phase::Redealing { button, started: false, elapsed: 0, deal };
    }

    /// Whether the last pick is a chip (`sub_8028F84`'s test).
    pub fn last_pick_is_chip(&self) -> bool {
        self.selected > 0 && matches!(self.slots[self.selection[self.selected as usize - 1] as usize].kind, SlotKind::Chip { .. })
    }

    /// `custom.last_pick`: the last pick, if it is a chip (one dealt from
    /// the folder or a link navi's own), as the screen checked it.
    pub fn last_pick(&self, folder: &BattleFolder, view: &PlayerView) -> Option<LastPick> {
        let slot = *self.selection().last()?;
        let (regular, navi_chip) = match self.slots[slot as usize].kind {
            SlotKind::Chip { regular, .. } => (regular, false),
            SlotKind::Offered(_) => (false, true),
            _ => return None,
        };
        let chip = checked(self.chip_in(slot, folder)?, view);
        Some(LastPick { slot, chip, regular, navi_chip, attached: self.slots[slot as usize].attached.is_some() })
    }

    /// `custom.attach_to_last_pick` (EXE5's capsules, 0x080237B4): the button
    /// in slot `button` is used on the last pick, a chip with no button
    /// attached yet: the chip's pick carries `modifiers` (the hand's
    /// modifier bits, past the Regular chip's) into the hand, and the button
    /// is picked until B takes the chip back. False when the last pick
    /// isn't such a chip.
    pub fn attach_to_last_pick(&mut self, button: u8, modifiers: u8, folder: &BattleFolder, view: &PlayerView) -> bool {
        let Some(last) = self.last_pick(folder, view).filter(|l| !l.attached) else { return false };
        let slot = &mut self.slots[last.slot as usize];
        slot.marks |= modifiers & !super::builder::modifier_bits::REGULAR;
        slot.attached = Some(button);
        self.slots[button as usize].state = SlotState::Selected;
        true
    }

    /// `custom.hold_last_pick` (EXE5's Arm Change, 0x080236C0): the last
    /// pick, a chip dealt from the folder, leaves the picks for the button
    /// in slot `button`, which is picked; its slot stays picked. False when
    /// the last pick isn't such a chip, or the button holds one already.
    pub fn hold_last_pick(&mut self, button: u8, folder: &BattleFolder, view: &PlayerView) -> bool {
        if self.hold.is_some() {
            return false;
        }
        let Some(last) = self.last_pick(folder, view).filter(|l| !l.navi_chip) else { return false };
        self.selected -= 1;
        self.hold = Some(Hold { button, chip: last.slot, at: self.selected });
        self.look.column_kept = Some(self.selected);
        self.slots[button as usize].state = SlotState::Selected;
        true
    }

    /// The chip the button in slot `button` holds, as the screen checked it.
    pub fn held_pick(&self, button: u8, folder: &BattleFolder, view: &PlayerView) -> Option<FolderChip> {
        let h = self.hold.filter(|h| h.button == button)?;
        self.chip_in(h.chip, folder).map(|c| checked(c, view))
    }

    /// `custom.set_held_icon` (EXE5's Arm Change's blink, 0x080236EC): the
    /// held chip's icon in the column cell it left, shown or not.
    pub fn set_held_icon(&mut self, button: u8, shown: bool, folder: &BattleFolder, view: &PlayerView) -> bool {
        let Some(h) = self.hold.filter(|h| h.button == button) else { return false };
        self.look.column[h.at as usize] = if shown { self.chip_in(h.chip, folder).map(|c| checked(c, view)) } else { None };
        // (0x08023712: the cell's frame drawn empty.)
        self.look.column_kept = None;
        true
    }

    /// `custom.trade_last_pick` (EXE5's soul, 0x080233E0): the button in slot
    /// `button` takes the last pick's place, first in the selection (the
    /// chip's slot stays picked); the column follows, the button's cell
    /// first (drawn by the button's own look). False when the last pick
    /// isn't a chip.
    pub fn trade_last_pick(&mut self, button: u8, folder: &BattleFolder, view: &PlayerView) -> bool {
        let Some(last) = self.last_pick(folder, view) else { return false };
        let n = self.selected as usize;
        self.selection[..n].rotate_right(1);
        self.selection[0] = button;
        for j in 1..n {
            self.look.column[j] = self.chip_in(self.selection[j], folder).map(|c| checked(c, view));
        }
        self.look.column[0] = None;
        self.trade = Some(Trade { button, chip: last.slot });
        true
    }

    /// `sub_8027796`, `sub_8027672`: the column's icons in the picks' new
    /// order, `first` first (the picks' chips as dealt, unchecked).
    fn reorder_column(&mut self, folder: &BattleFolder, first: Option<FolderChip>) {
        for j in 1..self.selected as usize {
            self.look.column[j] = self.chip_in(self.selection[j], folder);
        }
        self.look.column[0] = first;
    }

    /// `sub_8028250`: the slots' tiles show the chips dealt now: a chip
    /// that counts as the invalid chip as that chip, or, where such a chip
    /// is never picked, as it is (EXE4's 0x0801F6D6 reads the slot's own
    /// entry, 0x0801EF4C: the chip's icon and code, selectable to look at).
    fn draw_slots(&mut self, folder: &BattleFolder, view: &PlayerView) {
        let as_it_is = view.library.layout().invalid_picks == InvalidPicks::Refused;
        for s in 0..MAX_SLOTS as u8 {
            self.look.slot_chips[s as usize] = self.chip_in(s, folder).map(|c| if as_it_is { c } else { checked(c, view) });
            self.look.slot_picked[s as usize] = self.slots[s as usize].state == SlotState::Selected;
        }
    }

    /// `sub_8028476`: the chip window shows the slot under the cursor
    /// (the layer's, which draws it again by [`Screen::chip_window_at`]).
    pub(crate) fn show_chip_window(&mut self) {
        self.look.draw(Draw::ChipWindow);
    }

    /// `sub_8028476`: the chip window as it is drawn for slot `slot` over
    /// what it showed before (`window`): the slot, the picks there are,
    /// a button's uses, the last chip it showed and the frame's colors.
    pub fn chip_window_at(&self, slot: u8, window: &mut ChipWindow, folder: &BattleFolder, view: &PlayerView) {
        let chip = self.chip_in(slot, folder).map(|c| checked(c, view));
        let here = self.slots[slot as usize];
        let uses = self.button_slot(slot).map_or(0, |s| self.slots[s as usize].uses_left);
        let w = window;
        w.slot = slot;
        w.picks = self.selected;
        w.uses = uses;
        if chip.is_some() {
            w.last_chip = chip;
        }
        // The frame's colors: a chip's by its class (`sub_80284E2`), the
        // standard ones for OK and a button's picture (`sub_80287D2`); a
        // button that shows a chip sets none (EXE5's 0x08024422), and an
        // empty or hidden slot draws nothing.
        match here.kind {
            SlotKind::Chip { .. } | SlotKind::Offered(_) if chip.is_some() => w.framed = chip,
            SlotKind::Ok => w.framed = None,
            SlotKind::Button { .. } if here.face.is_none() => w.framed = None,
            _ => {}
        }
    }

    fn push_selection(&mut self, slot: u8) {
        self.selection[self.selected as usize] = slot;
        self.selected += 1;
    }

    /// B (`sub_8029032`): take back the last pick; with none, what the
    /// rules take back (EXE6's Cross).
    fn deselect(&mut self, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        if let Some(h) = self.hold.filter(|h| h.at == self.selected) {
            // A button's held chip, with the picks as they were when it
            // took it (EXE5's Arm Change, 0x08024CFC: before anything else,
            // with no picks too): the chip is the last pick again, and the
            // button selectable.
            self.put_held_back(h, view, folder, extras);
        } else if self.selected == 0 {
            if !extras.unchoose_form(self, folder) {
                self.look.play(ScreenSound::Refused);
                return;
            }
        } else {
            self.take_back(self.selected - 1, view, folder, extras);
        }
        self.after_taking_back(view, folder, extras);
    }

    /// The player's `Unpick`: the pick in place `place` taken back as B
    /// takes the last back, the picks after it moving up a place with what
    /// they carry (a place past the picks is refused). It never puts a
    /// button's held chip back, as B on the last pick may first.
    fn unpick(&mut self, place: u8, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        if place >= self.selected {
            self.look.play(ScreenSound::Refused);
            return;
        }
        self.take_back(place, view, folder, extras);
        self.after_taking_back(view, folder, extras);
    }

    /// The player's `Unchoose`: what B with nothing picked takes back (the
    /// rules' form chosen, `custom.unchoose_form`), the picks kept; refused
    /// where the rules take nothing back.
    fn unchoose(&mut self, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        if !extras.unchoose_form(self, folder) {
            self.look.play(ScreenSound::Refused);
            return;
        }
        self.after_taking_back(view, folder, extras);
    }

    /// The player's `Release` of the chip the button on slot `slot` holds:
    /// with the picks as they were when it took it, as B puts it back; else
    /// back as a pick in the place it left, the picks from there moving
    /// down one, where there is room and it goes with them; else back to
    /// the hand, as B would put it back and take it back. Refused where the
    /// button holds none.
    fn release(&mut self, slot: u8, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        let button = self.button_slot(slot);
        let Some(h) = self.hold.filter(|h| Some(h.button) == button) else {
            self.look.play(ScreenSound::Refused);
            return;
        };
        let room = (self.selected as usize) < MAX_SELECTIONS;
        if h.at == self.selected || (room && self.fits(h.chip, None, view, folder)) {
            self.put_held_back(h, view, folder, extras);
        } else {
            self.hold = None;
            self.look.column_kept = None;
            self.slots[h.button as usize].state = SlotState::Selectable;
            if let SlotKind::Button { button, .. } = self.slots[h.button as usize].kind {
                extras.button_taken_back(self, button, h.at);
            }
            self.free(h.chip, h.at, folder, extras);
        }
        self.after_taking_back(view, folder, extras);
    }

    /// A button's held chip back in the picks, in the place it left (the
    /// picks from there moving down one), and the button selectable.
    fn put_held_back(&mut self, h: Hold, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        let (at, n) = (h.at as usize, self.selected as usize);
        self.selection[at..=n].rotate_right(1);
        self.selection[at] = h.chip;
        self.look.column[at..=n].rotate_right(1);
        self.look.column[at] = self.chip_in(h.chip, folder).map(|c| checked(c, view));
        self.selected += 1;
        self.look.column_kept = None;
        self.slots[h.button as usize].state = SlotState::Selectable;
        self.hold = None;
        if let SlotKind::Button { button, .. } = self.slots[h.button as usize].kind {
            extras.button_taken_back(self, button, h.at);
        }
    }

    /// The pick in place `place` taken back with what it carries: a button
    /// picked in a chip's place (EXE5's soul, 0x08024D44) gives the chip
    /// back in its place (as B on the last pick; before, where the chip
    /// goes with the picks left, else the chip goes back to the hand with
    /// the button); a chip, or a button picked alone, leaves the picks,
    /// those after it moving up a place.
    fn take_back(&mut self, place: u8, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        let k = place as usize;
        let slot = self.selection[k];
        if let Some(t) = self.trade.filter(|t| t.button == slot) {
            let last = place + 1 == self.selected;
            self.slots[t.button as usize].state = SlotState::Selectable;
            self.trade = None;
            if last || self.fits(t.chip, Some(place), view, folder) {
                // The chip given up for the button goes back in its place,
                // and the button is selectable again.
                self.selection[k] = t.chip;
                self.look.column[k] = self.chip_in(t.chip, folder).map(|c| checked(c, view));
                if let SlotKind::Button { button, .. } = self.slots[t.button as usize].kind {
                    extras.button_taken_back(self, button, place);
                }
            } else {
                self.leave_picks(place);
                if let SlotKind::Button { button, .. } = self.slots[t.button as usize].kind {
                    extras.button_taken_back(self, button, place);
                }
                self.free(t.chip, place, folder, extras);
            }
            return;
        }
        self.leave_picks(place);
        self.slots[slot as usize].state = SlotState::Selectable;
        // A button attached to the chip (EXE5's capsule, 0x08024D78): the
        // chip's marks go, and the button is selectable again.
        self.detach(slot);
        // sub_802A0EC: the side's rules (taking Beast Out, or the
        // BeastOut chip, back takes its face back).
        if let SlotKind::Button { button, .. } = self.slots[slot as usize].kind {
            extras.button_taken_back(self, button, place);
        } else if let Some(c) = self.chip_in(slot, folder) {
            extras.chip_taken_back(self, c.id, place);
        }
    }

    /// The pick in place `place` leaves the picks, those after it moving up
    /// a place with their column icons (the last cell empty), and a held
    /// chip's place with them.
    fn leave_picks(&mut self, place: u8) {
        let (k, n) = (place as usize, self.selected as usize);
        self.selection[k..n].rotate_left(1);
        self.look.column[k..n].rotate_left(1);
        self.selected -= 1;
        self.look.column[self.selected as usize] = None;
        if let Some(h) = self.hold.as_mut().filter(|h| place < h.at) {
            h.at -= 1;
        }
    }

    /// A chip that has left the picks (a chip given up for a button, or a
    /// button's held chip) back in the hand: selectable, unattached, its
    /// pick taken back from place `place` as the rules hear it.
    fn free(&mut self, slot: u8, place: u8, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        self.slots[slot as usize].state = SlotState::Selectable;
        self.detach(slot);
        if let Some(c) = self.chip_in(slot, folder) {
            extras.chip_taken_back(self, c.id, place);
        }
    }

    /// A button attached to the chip in slot `slot` (`attach_to_last_pick`)
    /// comes off: the chip's marks go, and the button is selectable again.
    fn detach(&mut self, slot: u8) {
        if let Some(button) = self.slots[slot as usize].attached.take() {
            self.slots[slot as usize].marks = 0;
            self.slots[button as usize].state = SlotState::Selectable;
        }
    }

    /// What follows a take-back (`sub_8029032`): the availability redone,
    /// the chip window drawn again, and B's sound.
    fn after_taking_back(&mut self, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        self.update_availability(view, folder, extras);
        self.show_chip_window();
        self.look.play(ScreenSound::Back);
    }

    /// DustCross's scrap (`sub_8027406`): every 25 ticks the last picked
    /// chip leaves the folder; then the folder closes up, the scrapped
    /// chips go to its end, and the hand is dealt again.
    fn scrap(&mut self, view: &PlayerView, folder: &mut BattleFolder, extras: &mut dyn super::Extras) {
        let Phase::Scrapping { button, tick, done, mut scrapped, mut count } = self.phase else { unreachable!() };
        if done {
            // sub_802750C
            self.look.play(ScreenSound::ScrapDone);
            let button = &mut self.slots[button as usize];
            button.uses_left = button.uses_left.saturating_sub(1);
            button.state = if button.uses_left == 0 { SlotState::Selected } else { SlotState::Selectable };
            self.phase = Phase::Choosing;
            self.update_availability(view, folder, extras);
            return;
        }
        let tick = tick + 1;
        // The window's frame counter is the scrap's timer, from 24
        // (`sub_8027434`).
        if tick == 1 {
            self.look.set_frame(SCRAP_TIMER_START);
        } else {
            self.look.count_frame();
        }
        if tick >= 2 && (tick - 2) % 25 == 0 {
            let last = self.selected.checked_sub(1).map(|i| self.selection[i as usize]);
            match last.map(|s| self.slots[s as usize].kind) {
                Some(SlotKind::Chip { index, regular }) => {
                    // sub_8027458: scrapping the Regular chip ends it
                    // (BattleState+0x17 = 0), as taking it at OK does.
                    if regular {
                        folder.regular_pending = false;
                    }
                    scrapped[count as usize] = folder.take(index as usize);
                    count += 1;
                    self.selected -= 1;
                    // sub_80281D4, sub_8029CD4: the pick's icon and cell
                    // go; the chip window is drawn again.
                    self.look.column[self.selected as usize] = None;
                    self.show_chip_window();
                    self.look.play(ScreenSound::Scrap);
                }
                _ => {
                    // sub_802945A, sub_80294E0, sub_802A61A: close up, put
                    // the scrapped chips back at the end (in pick order),
                    // deal again.
                    folder.compact();
                    for c in scrapped[..count as usize].iter().rev().flatten() {
                        folder.put_in_first_gap(*c);
                    }
                    let dealt = folder.count().min(self.hand_size as usize);
                    for i in 0..dealt {
                        let s = chip_slot(i as u8) as usize;
                        if s < MAX_SLOTS && self.slots[s].state == SlotState::Selected {
                            self.slots[s].state = SlotState::Selectable;
                        }
                    }
                    self.phase = Phase::Scrapping { button, tick, done: true, scrapped, count };
                    return;
                }
            }
        }
        self.phase = Phase::Scrapping { button, tick, done: false, scrapped, count };
    }

    /// ChpShufl's re-deal (`sub_80271F8`, state 0x28), drawing from the
    /// console's RNG. The first tick (`sub_802721C`) shuffles the chips it
    /// deals again into a new order (`sub_8029788`) and marks the button
    /// in use. Then every 4 ticks (`sub_802723A`) the chips are shown
    /// shuffled once more (`sub_8029688`: shuffled in the folder itself),
    /// until on the 32nd the new order lands (`sub_802983C`), the button
    /// has a use fewer, and the grid takes keys again. The availability is
    /// redone each time.
    fn redeal(&mut self, view: &PlayerView, folder: &mut BattleFolder, console: &mut Console, extras: &mut dyn super::Extras) {
        let Phase::Redealing { button, started, elapsed, mut deal } = self.phase else { unreachable!() };
        let places = self.redeal_places(console.tag_pair);
        if !started {
            let n = places.len();
            for (d, &i) in deal.chips.iter_mut().zip(&places) {
                *d = folder.chips[i];
            }
            deal.count = n as u8;
            // How many of the hand's chips stay in the hand, by how many of
            // them are dealt again (`byte_80298C8`, the custom screen's
            // `redeal_kept`: EXE6's all zeros, EXE5's 0x080254C8): with some
            // kept, the hand's chips are shuffled first, and then all but
            // that many at the front; with none, one shuffle of them all.
            let hand = self.redeal_hand_places();
            let kept = view.library.layout().redeal_kept.get(hand).copied().unwrap_or(0) as usize;
            if n != 0 {
                if kept != 0 {
                    shuffle(&mut deal.chips[..hand], 2 * hand, || console.rng.next_positive().into());
                }
                shuffle(&mut deal.chips[kept..n], 2 * (n - kept), || console.rng.next_positive().into());
            }
            self.slots[button as usize].state = SlotState::Selected;
            self.update_availability(view, folder, extras);
            self.phase = Phase::Redealing { button, started: true, elapsed: 0, deal };
            // The window's frame counter is the re-deal's (`+0x40`).
            self.look.set_frame(0);
            return;
        }
        let elapsed = elapsed + 1;
        self.look.set_frame(elapsed as u32);
        self.phase = Phase::Redealing { button, started, elapsed, deal };
        if elapsed % REDEAL_STEP != 0 {
            return;
        }
        if elapsed / REDEAL_STEP >= REDEAL_STEPS {
            for (&i, &c) in places.iter().zip(&deal.chips[..deal.count as usize]) {
                folder.chips[i] = c;
            }
            let button = &mut self.slots[button as usize];
            button.uses_left = button.uses_left.wrapping_sub(1);
            button.state = if button.uses_left != 0 { SlotState::Selectable } else { SlotState::Unavailable };
            self.phase = Phase::Choosing;
            self.show_chip_window();
        } else {
            let mut shown: Vec<Option<FolderChip>> = places.iter().map(|&i| folder.chips[i]).collect();
            let n = shown.len();
            if n != 0 {
                shuffle(&mut shown, 2 * n, || console.rng.next_positive().into());
            }
            for (&i, c) in places.iter().zip(shown) {
                folder.chips[i] = c;
            }
        }
        self.update_availability(view, folder, extras);
        self.look.play(ScreenSound::RedealShuffle);
    }

    /// The folder entries a re-deal shuffles, as its routines walk them
    /// (`sub_8029788`, `sub_8029688`, `sub_802983C`): over the first
    /// hand-size slots, each chip slot is the next entry, taken unless it
    /// is picked or the Regular chip; then as many more entries as the
    /// folder had chips beyond the hand size, skipping the tag pair (two
    /// entries at `tag_pair`) when the walk reaches it. (With NumbrOpn's
    /// ten chips the re-deal button covers slots 8 and 9, so the walk
    /// counts eight dealt entries and leaves the folder's last two out.
    /// Where the tag pair straddles the end the original's walk runs on
    /// past the folder; this one stops at it.)
    /// How many of [`Screen::redeal_places`] are the hand's (its first
    /// walk's: the chip slots not picked, the Regular chip apart).
    fn redeal_hand_places(&self) -> usize {
        (0..self.hand_size)
            .map(chip_slot)
            .take_while(|&s| (s as usize) < MAX_SLOTS)
            .filter(|&s| {
                let slot = self.slots[s as usize];
                matches!(slot.kind, SlotKind::Chip { regular: false, .. }) && slot.state != SlotState::Selected
            })
            .count()
    }

    fn redeal_places(&self, tag_pair: Option<u8>) -> Vec<usize> {
        let mut places = Vec::new();
        let mut at = 0usize;
        for s in (0..self.hand_size).map(chip_slot).take_while(|&s| (s as usize) < MAX_SLOTS) {
            let slot = self.slots[s as usize];
            if let SlotKind::Chip { regular, .. } = slot.kind {
                if slot.state != SlotState::Selected && !regular {
                    places.push(at);
                }
                at += 1;
            }
        }
        let mut left = self.chips_left as i32 - self.hand_size as i32;
        while left > 0 && at < FOLDER_SIZE {
            if tag_pair.is_some_and(|t| t != 0 && t as usize == at) {
                at += 2;
                left -= 2;
            } else {
                places.push(at);
                at += 1;
                left -= 1;
            }
        }
        places
    }

    /// `sub_8028E32`: gray out what doesn't go with the selection.
    pub(crate) fn update_availability(&mut self, view: &PlayerView, folder: &BattleFolder, extras: &mut dyn super::Extras) {
        let adding = self.is_adding();
        let together = self.together(None, view, folder);
        // updateCustomScreen_WhenUnselectingChip_8028EC8
        let full = self.selected as usize >= MAX_SELECTIONS;
        for s in (0..10u8).chain(12..MAX_SLOTS as u8) {
            let Some(c) = self.chip_in(s, folder) else { continue };
            if self.slots[s as usize].state == SlotState::Selected {
                continue;
            }
            let ok = !full && (adding || together.goes_with(c, view));
            self.slots[s as usize].state = if ok { SlotState::Selectable } else { SlotState::Unavailable };
        }
        self.refresh_buttons(extras);
        // sub_8028250: the slots are drawn again.
        self.draw_slots(folder, view);
    }

    /// Whether the chip in slot `slot` goes with the picks (but the one in
    /// place `without`), as the availability counts them: a chip given up
    /// for a button, or a button's held chip, may go back among them.
    pub fn fits(&self, slot: u8, without: Option<u8>, view: &PlayerView, folder: &BattleFolder) -> bool {
        self.chip_in(slot, folder).is_some_and(|c| self.is_adding() || self.together(without, view, folder).goes_with(c, view))
    }

    /// `sub_8028E4C`: what the picked chips (but the one in place
    /// `without`) have in common.
    fn together(&self, without: Option<u8>, view: &PlayerView, folder: &BattleFolder) -> Together {
        let rules = PickRules::of(view);
        let mut t = Together { rules, same_chip: Common::Any, code: Common::Any, special: None };
        for (k, &s) in self.selection().iter().enumerate() {
            if without == Some(k as u8) {
                continue;
            }
            let Some(c) = self.chip_in(s, folder) else { continue };
            let c = rules.counted(c, view);
            // (A chip that goes with any selection constrains none: EXE6's
            // BeastOut chip.)
            if view.library.chip(c.id).traits.has(crate::content::ChipTraits::GOES_WITH_ANY) {
                continue;
            }
            if rules.apart.contains(&c.code) {
                t.special = Some(c.code);
                continue;
            }
            if c.code != ChipCode::ASTERISK {
                t.code = t.code.and(c.code);
            }
            t.same_chip = t.same_chip.and(c.id);
        }
        t
    }
}

/// How the screen's layout counts picks together (`sub_8028E32`).
#[derive(Clone, Copy)]
struct PickRules {
    /// A chip as the selection counts it: as checked, or as it is where an
    /// invalid chip is never picked (EXE4's 0x0801F9E0).
    invalid_picks: InvalidPicks,
    /// The codes that stand apart, and the one `*` doesn't stand for.
    apart: &'static [ChipCode],
    unstarred: Option<ChipCode>,
}

impl PickRules {
    fn of(view: &PlayerView) -> PickRules {
        let layout = view.library.layout();
        let (apart, unstarred): (&'static [ChipCode], Option<ChipCode>) = match layout.special_codes {
            SpecialCodes::Apart => (&SPECIAL_CODES, None),
            SpecialCodes::Unstarred => (&[], Some(INVALID_CODE)),
        };
        PickRules { invalid_picks: layout.invalid_picks, apart, unstarred }
    }

    fn counted(&self, c: FolderChip, view: &PlayerView) -> FolderChip {
        match self.invalid_picks {
            InvalidPicks::Picked => checked(c, view),
            InvalidPicks::Refused => c,
        }
    }
}

/// What picked chips have in common (`sub_8028E4C`), and whether another
/// goes with them.
#[derive(Clone, Copy)]
struct Together {
    rules: PickRules,
    same_chip: Common<ChipHandle>,
    code: Common<ChipCode>,
    special: Option<ChipCode>,
}

impl Together {
    /// Whether chip `c` goes with the picks (`sub_8028EC8`), room aside.
    fn goes_with(&self, c: FolderChip, view: &PlayerView) -> bool {
        let c = self.rules.counted(c, view);
        let (apart, unstarred) = (self.rules.apart, self.rules.unstarred);
        if view.library.chip(c.id).traits.has(crate::content::ChipTraits::GOES_WITH_ANY) {
            true
        } else if apart.contains(&c.code) {
            self.special.is_none_or(|s| s == c.code)
        } else if self.same_chip == Common::One(c.id) {
            true
        } else {
            match self.code {
                Common::Mixed => false,
                // (No code yet: no chip picked, or every pick a `*`,
                // which goes with any code but the one it doesn't stand
                // for.)
                Common::Any => unstarred.is_none_or(|u| c.code != u || self.same_chip == Common::Any),
                // The code `*` doesn't stand for goes with itself alone
                // (EXE4's 0x0801FA96).
                Common::One(k) if unstarred.is_some_and(|u| k == u || c.code == u) => c.code == k,
                Common::One(k) => c.code == ChipCode::ASTERISK || c.code == k,
            }
        }
    }
}

/// What picked chips share: nothing yet, one value, or differing values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Common<T> {
    Any,
    One(T),
    Mixed,
}

impl<T: PartialEq + Copy> Common<T> {
    fn and(self, v: T) -> Common<T> {
        match self {
            Common::Any => Common::One(v),
            Common::One(x) if x == v => self,
            _ => Common::Mixed,
        }
    }
}


/// The scrap's timer starts at 24, so that its first chip goes on its
/// second tick (`sub_8027434`).
const SCRAP_TIMER_START: u32 = 0x18;

/// The window's offset off the screen, and its slide a tick.
const SLIDE: u32 = 0x78;
const SLIDE_STEP: u32 = 12;

/// The re-deal's steps: every 4 ticks, the 8th lands.
const REDEAL_STEP: u8 = 4;
const REDEAL_STEPS: u8 = 8;

/// Scan `list` from `start` for the first slot present.
fn scan(list: &[u8], start: u8, absent: impl Fn(u8) -> bool) -> u8 {
    let mut i = start as usize;
    while absent(list[i]) {
        i += 1;
    }
    list[i]
}


/// `getChipID_802A54E`: a chip as it counts in a selection. It is the
/// invalid chip when it is a Mega or Giga chip past the navi's limit for
/// the battle, or its code isn't one the chip comes in.
pub fn checked(c: FolderChip, view: &PlayerView) -> FolderChip {
    if is_invalid(c, view) { FolderChip { id: view.library.invalid_chip(), code: INVALID_CODE } } else { c }
}

/// Whether a chip counts as the invalid chip ([`checked`]): past the
/// navi's limit, or in a code the chip doesn't come in.
pub(crate) fn is_invalid(c: FolderChip, view: &PlayerView) -> bool {
    if view.unrestricted_chips {
        return false;
    }
    // (The original also skips the check for chips past its chip table,
    // which no folder holds.)
    past_limit(c, view) || (c.code != INVALID_CODE && !view.library.chip(c.id).codes.contains(&c.code))
}

/// `sub_802A53C`: a chip as the class limits count it, the invalid chip
/// when it is a Mega or Giga chip past the navi's limit for the battle
/// (`checked` without the code).
fn within_limit(c: FolderChip, view: &PlayerView) -> FolderChip {
    if past_limit(c, view) { FolderChip { id: view.library.invalid_chip(), code: INVALID_CODE } } else { c }
}

/// Whether a Mega or Giga chip is past the navi's limit for the battle.
fn past_limit(c: FolderChip, view: &PlayerView) -> bool {
    if view.unrestricted_chips {
        return false;
    }
    let d = view.library.chip(c.id);
    if SPECIAL_CODES.contains(&c.code) {
        return false;
    }
    let limit = match d.class {
        ChipClass::Mega => Some((view.class_uses.mega, view.stats.mega_level)),
        ChipClass::Giga => Some((view.class_uses.giga, view.stats.giga_level)),
        _ => None,
    };
    limit.is_some_and(|(used, max)| used > max)
}

/// A chip with the dark flag (its record's `0x20`).
pub(crate) fn is_dark(c: FolderChip, view: &PlayerView) -> bool {
    view.library.chip(c.id).flags.has(crate::content::ChipFlags::DARK)
}

/// `sub_80280A2`: a link navi's own chip (`word_802A828`), unless it was
/// used this round.
fn navi_chip(view: &PlayerView) -> Option<FolderChip> {
    if view.round.navi_chips_used & (1 << view.stats.navi.0) != 0 {
        return None;
    }
    view.library.navi_chip(view.stats.navi)
}

/// `sub_802A40C`'s framework part, when the side's rules don't say (a
/// game's own, ChargeCross's chips and NumbrOpn's ten, is its rules'
/// `custom.hand_size`: EXE6's rules/cross): how many chips a screen deals
/// by the custom level and the hand-shrink bug.
fn hand_size(view: &PlayerView, turn: u8) -> u8 {
    let s = view.stats;
    let mut extra: i16 = 0;
    let mut n = s.custom_level as i16;
    if n > 8 {
        extra = n - 8;
        n = 8;
    }
    let bug = s.bugs.hand_shrink_turn;
    if bug != 0 && turn >= bug {
        extra -= (turn - bug + 1) as i16;
        if extra < 0 {
            n = (n + extra).max(2);
        }
    }
    let n = n as u8;
    if view.round.add_bonus > 0 {
        n.saturating_add(view.round.add_bonus).min(view.library.layout().max_hand_size())
    } else {
        n
    }
}

impl PlayerView<'_> {
    /// The navi changes form: where the original asks whether it is
    /// MegaMan.
    pub fn megaman(&self) -> bool {
        self.library.changes_form(self.stats.navi)
    }

    /// What the screen asks of the navi's form.
    pub fn form_traits(&self) -> FormTraits {
        self.library.form_traits(self.stats.form)
    }
}
