//! A battle being played, for a host to show and hear: [`Player`] owns the
//! session, the renderer, the text renderer (the sharp text's) and the
//! battle's audio, and the host drives it.
//!
//! The host gives it the GBA buttons held (its own keys' business) and
//! either the time that passed ([`Player::advance`]: the player keeps the
//! original's 59.7275 Hz clock and runs the ticks due) or asks for a tick
//! outright ([`Player::tick`]: a host that paces itself). It takes back
//! the picture ([`Player::frame`], or [`Player::present`] into a pixel
//! buffer of any size) and the sound as samples for its own output
//! ([`Player::take_samples`]). The player draws nothing over the battle's
//! picture and composes no text: where playback is, whether it is paused
//! and how fast, why it stopped, a set's result, a difference from a
//! recording and a netplay connection's figures are values
//! ([`Player::position`], [`Player::stopped`], [`Player::result`],
//! [`Player::diverged`], [`Player::net_status`]) for the host to show as it
//! likes. Pause, speed and starting over are methods, refused while the
//! battle runs in real time with another player.
//!
//! ```ignore
//! let game = saito_frontend::game::load("exe6", &Options::default())?;
//! let m = saito_match::pick::live(&game.game.content, "exe6", seed, None)?;
//! let driver = LivePlayer::new(saito_match::Set::of(&game.game.content, &m, seed));
//! let mut player = Player::new(&game, Box::new(driver));
//! let mut last = Instant::now();
//! while window.is_open() {
//!     let now = Instant::now();
//!     player.advance(now - last, window.gba_buttons());
//!     last = now;
//!     player.present(window.pixels(), window.width(), window.height());
//!     player.take_samples(&mut samples);
//!     speaker.queue(&samples);
//! }
//! ```

mod tactics;

use crate::driver::{ChipCatalog, Driver, LivePlayer, NetStatus, Opponent, StopReason, Training};
use crate::game::{Enhancements, Graphics, Loaded, VectorFont};
use crate::preload::Late;
use crate::session::Session;
use saito_audio::BattleAudio;
use saito_battle::{Battle, BattleResult, input::keys};
use saito_render::vfont::TextRenderer;
use saito_render::{Frame, Renderer};
use std::sync::Arc;
use std::time::Duration;

/// The original's frame rate: a tick is one frame of it.
pub const FRAME_RATE: f64 = 59.7275;

/// A tick's length in seconds, exactly, as a fraction (numerator,
/// denominator): 280,896 cycles of the GBA's 16,777,216 Hz clock, which is
/// 4389/262144 s. [`FRAME_RATE`] is its inverse to four places. The sound
/// is 4389/8 samples a tick at `saito_audio::SAMPLE_RATE` by the same
/// clock, so a video's frames and its sound keep step by these numbers.
pub const TICK_SECONDS: (u32, u32) = (4389, 262_144);

/// The time `ticks` ticks take (down to the nanosecond).
pub fn time_of(ticks: u64) -> Duration {
    let (n, d) = (TICK_SECONDS.0 as u128, TICK_SECONDS.1 as u128);
    let nanos = ticks as u128 * n * 1_000_000_000 / d;
    Duration::new((nanos / 1_000_000_000) as u64, (nanos % 1_000_000_000) as u32)
}

/// The tick nearest to `time` after a start: how many ticks it is in.
pub fn tick_at(time: Duration) -> u64 {
    let (n, d) = (TICK_SECONDS.0 as u128, TICK_SECONDS.1 as u128);
    let one = n * 1_000_000_000;
    ((time.as_nanos() * d + one / 2) / one) as u64
}

/// The speeds a player runs at, as multiples of [`FRAME_RATE`]:
/// [`Player::slower`] and [`Player::faster`] step through them.
pub const SPEEDS: [f64; 8] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

/// The original's own speed among [`SPEEDS`].
const NORMAL: usize = 3;

/// The most time one [`Player::advance`] runs ticks for: a host that
/// stalled (a dragged window) doesn't make the battle catch up.
const MOST_ELAPSED: Duration = Duration::from_millis(250);

/// A display with frames to spare: its frames come this many ticks apart
/// or less, on average. On one, a late frame's ticks are spread over the
/// frames after it ([`Player::advance`]).
const SPARE_FRAMES: f64 = 0.95;

/// The most sound kept for a host that hasn't taken it: about a second.
pub(crate) const MOST_SAMPLES: usize = saito_audio::SAMPLE_RATE as usize;

/// The clock a host's frames run ticks by: the ticks it owes for the time
/// that passed, at a rate, and the part of a tick left over
/// ([`Player::advance`], the replay viewer's).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    /// Ticks the clock owes: less than one, or less than two on a display
    /// with frames to spare after a late frame.
    owed: f64,
    /// The time between the host's frames, averaged (seconds).
    frame_time: f64,
}

impl Clock {
    pub(crate) fn new() -> Clock {
        Clock { owed: 0.0, frame_time: 1.0 / FRAME_RATE }
    }

    /// Nothing owed: the clock starts again from now (a pause, a stop, a
    /// start over).
    pub(crate) fn rest(&mut self) {
        self.owed = 0.0;
    }

    /// The ticks due after `elapsed` more time at `speed` times the
    /// original's rate: at most [`MOST_ELAPSED`]'s, the part of a tick left
    /// over kept; on a display with frames to spare, a late frame that owes
    /// two keeps one for the next frame.
    pub(crate) fn due(&mut self, elapsed: Duration, speed: f64) -> u32 {
        let elapsed = elapsed.min(MOST_ELAPSED).as_secs_f64();
        self.frame_time += (elapsed - self.frame_time) / 16.0;
        let rate = FRAME_RATE * speed;
        self.owed += elapsed * rate;
        let mut due = self.owed.floor() as u32;
        if due >= 2 && self.frame_time * rate <= SPARE_FRAMES {
            due -= 1;
        }
        self.owed -= due as f64;
        due
    }
}

/// A battle being played. It owns everything it needs (the graphics it
/// draws from are shared with whoever loaded them), so a host keeps it
/// wherever it keeps its state.
/// Client-local presentation chosen for a round (visual background override and
/// replacement battle audio parts). Leaving either field `None` keeps the
/// match/default value.
#[derive(Clone, Default)]
pub struct RoundLook {
    pub background: Option<saito_battle::content::BackgroundId>,
    pub sound: Option<crate::preload::SoundParts>,
}

/// Score and round context passed to a client-local [`RoundResolver`] whenever
/// a round begins or the score changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundContext {
    pub round: u8,
    pub wins: u8,
    pub losses: u8,
    pub max_rounds: u8,
    pub first_to: u8,
    pub default_background: saito_battle::content::BackgroundId,
}

/// Callback resolving client-local background and BGM overrides per round.
pub type RoundResolver = Box<dyn FnMut(RoundContext) -> RoundLook + Send>;

const CHIP_CONTROLS: u16 = keys::A | keys::B | keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN | keys::SELECT | keys::START;

/// How a host system-back action (such as Android's Back button or gesture)
/// should interact with an active EXE4.5 Tactics menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TacticsBack {
    /// The current Tactics sub-menu accepts `B` (cancel / go back).
    Back,
    /// The Tactics window is mid-open/close animation; absorb stray taps.
    Busy,
    /// Not in a back-able Tactics state; let the host handle Back (e.g. pause menu).
    Unhandled,
}

#[derive(Clone, Copy)]
enum ChipAction {
    Hover(u8),
    Click(u8),
}

pub struct Player {
    session: Session,
    renderer: Renderer,
    text: Option<TextRenderer>,
    present_scratch: saito_render::present::PresentScratch,
    audio: Option<BattleAudio>,
    /// Presentation-only EXE5DS battle voice observer (no-op unless EXE5 + DS voice bank + enabled).
    ds_voices: crate::ds_voices::DsVoiceObserver,
    /// Client-local per-round background/music resolver and the last key applied.
    presentation: Option<RoundResolver>,
    presentation_key: Option<(u8, u8, u8)>,
    /// The sound of the ticks run since the host last took it.
    samples: Vec<[f32; 2]>,
    paused: bool,
    /// Held where it stands, its sound and its scenery going on ([`Player::set_held`]).
    held: bool,
    /// The member of the local side's party the player asked to switch to ([`Player::ask_switch`]), until a tick
    /// carries it.
    switch: Option<u8>,
    /// The microphone shout tier the player asked to send ([`Player::ask_shout`]), `0` = none, `1..=3` = low/med/high,
    /// until a tick carries it.
    shout: u8,
    /// The custom screen choice the player made of their own ([`Player::choose`]), until a tick carries it.
    choice: Option<saito_battle::ScreenChoice>,
    /// The pointer on the local player's custom screen ([`Player::point`]).
    pointer: crate::pointer::ScreenPointer,
    /// Local Controller 3 gesture awaiting a fresh input tick.
    chip_action: Option<ChipAction>,
    tactics_input: tactics::Input,
    /// Wait for the displayed hand to reflect the last button pulse.
    /// A hover only moves the cursor, so keep accepting gestures during it.
    chip_delay: u32,
    chip_delay_from_hover: bool,
    /// Chip drag-and-drop toggle on the custom screen.
    drag_enabled: bool,
    /// Touch-screen ergonomics for chip drag-and-drop (wider threshold, lifted ghost icon).
    touch_drag: bool,
    /// Deterministic Modern Mode command synthesizer & standalone `B+←` charge bucket.
    assist: crate::modern::AssistState,
    /// Current Modern Mode button held state from the host.
    modern_down: bool,
    /// Current standalone `B+←` shortcut button held state from the host.
    back_special_down: bool,
    /// Latest 10-bit GBA button mask delivered to the simulation on a fresh tick.
    last_effective_buttons: u16,
    speed: usize,
    clock: Clock,
    /// What had been made before the player was: this thread's runtimes
    /// loaded and parts read, and its text renderers' strings and glyphs
    /// ([`Player::late`] counts from them).
    before: Late,
}

/// What this thread and these text renderers have made so far, as
/// [`Late`] counts it.
fn made_so_far(renderer: &Renderer, text: Option<&TextRenderer>) -> Late {
    let made = text.map(TextRenderer::made).unwrap_or_default();
    Late {
        runtimes: saito_battle::behavior::Behaviors::loads(),
        reads: saito_content::load::reads(),
        layouts: made.layouts + renderer.layouts_made(),
        glyphs: made.glyphs,
        rasters: made.rasters,
    }
}

// (A player borrows nothing: a host's state of any lifetime holds one.)
const _: () = {
    const fn owned<T: 'static>() {}
    owned::<Player>();
};

impl Player {
    /// A player of what `driver` plays, shown and heard from a loaded game
    /// (its sound, if it was loaded).
    pub fn new(game: &Loaded, driver: Box<dyn Driver>) -> Player {
        let audio = game.sound.as_ref().map(|s| {
            let mut audio = BattleAudio::new(s.bank.clone(), s.songs.clone());
            audio.set_voice_bank(s.ds_voices.clone());
            audio
        });
        Player::with(game.renderer(), game.font.clone().map(TextRenderer::new), audio, driver)
    }

    /// A player of what `driver` plays, from its parts: the renderer, the
    /// sharp text's text renderer (none: the frames carry their own text)
    /// and the audio (none: silent).
    pub fn with(renderer: Renderer, text: Option<TextRenderer>, audio: Option<BattleAudio>, driver: Box<dyn Driver>) -> Player {
        // (Counted from before the driver makes its first battle: a thread
        // without the content's runtime loads it there.)
        let before = made_so_far(&renderer, text.as_ref());
        let mut player = Player {
            session: Session::new(driver),
            renderer,
            text,
            present_scratch: saito_render::present::PresentScratch::default(),
            audio,
            ds_voices: crate::ds_voices::DsVoiceObserver::new(),
            presentation: None,
            presentation_key: None,
            samples: Vec::new(),
            paused: false,
            held: false,
            switch: None,
            shout: 0,
            choice: None,
            pointer: crate::pointer::ScreenPointer::default(),
            chip_action: None,
            tactics_input: tactics::Input::default(),
            chip_delay: 0,
            chip_delay_from_hover: false,
            drag_enabled: true,
            touch_drag: cfg!(any(target_os = "ios", target_os = "android")),
            assist: crate::modern::AssistState::default(),
            modern_down: false,
            back_special_down: false,
            last_effective_buttons: 0,
            speed: NORMAL,
            clock: Clock::new(),
            before,
        };
        player.start_over();
        player
    }

    /// What the player made on the way since it was made, because nothing
    /// had made it ready (`crate::preload`): content runtimes loaded on
    /// this thread, parts of a game's graphics read from disk on it, and its text's
    /// strings laid out and glyphs' fields made for the first time. A
    /// player a [`crate::preload::Preload`] made, on the thread that
    /// stepped it, has loaded no runtime and read nothing however long it
    /// plays; the text's counts go up as new strings show (a chip's name in
    /// a box, a number), each a part of a millisecond, and as a glyph the
    /// preload didn't make shows. For a host's debug line or its log,
    /// and for the tests that hold the preload to it.
    pub fn late(&self) -> Late {
        let now = made_so_far(&self.renderer, self.text.as_ref());
        Late {
            runtimes: now.runtimes - self.before.runtimes,
            reads: now.reads - self.before.reads,
            layouts: now.layouts.saturating_sub(self.before.layouts),
            glyphs: now.glyphs.saturating_sub(self.before.glyphs),
            rasters: now.rasters.saturating_sub(self.before.rasters),
        }
    }

    /// Record the set as a replay from here (`crate::replay`): refused
    /// once a tick has run, and for a battle that isn't a match's set
    /// played on buttons alone (a trace's, a replay's). Live play records
    /// each tick as it runs, netplay each as it settles (both players'
    /// replays the same but for their info). Starting over stops the
    /// recording.
    pub fn record(&mut self, recorder: crate::replay::Recorder) -> Result<(), String> {
        self.session.record(recorder)
    }

    /// Attach a secondary recorder for live spectator streaming.
    pub fn record_spectate(&mut self, recorder: crate::replay::Recorder) -> Result<(), String> {
        self.session.record_spectate(recorder)
    }

    /// Drain settled round >= 2 transition checkpoints for the live spectator host.
    pub fn take_spectate_round_starts(&mut self, out: &mut Vec<crate::replay::RecordedRoundStart>) {
        out.append(&mut self.session.spectate_round_starts);
    }

    /// Drain settled per-round ABD Mega/Giga/Dark/PA chip usage summaries.
    pub fn take_abd_rounds(&mut self) -> Vec<crate::driver::RoundAbdUsage> {
        std::mem::take(&mut self.session.abd_rounds)
    }

    /// Snapshot the active unfinished round's ABD usage (if any tracked chip was used),
    /// clearing it so subsequent calls do not double-record (used when leaving Practice early).
    pub fn flush_current_abd_round(&mut self) -> Option<crate::driver::RoundAbdUsage> {
        if self.session.finished {
            return None;
        }
        let abd = crate::driver::RoundAbdUsage::from_battle(&self.session.battle);
        if !abd.has_any() {
            return None;
        }
        self.session.battle.abd_chip_uses = [Vec::new(), Vec::new()];
        Some(abd)
    }

    /// Why the recording stopped being written, if it has (a full disk).
    pub fn recording_failed(&self) -> Option<&str> {
        self.session.recorder.as_ref().and_then(|r| r.failed())
    }

    /// Go on with another driver (a recording's next round), in the same
    /// picture and sound.
    pub fn play(&mut self, driver: Box<dyn Driver>) {
        self.session = Session::new(driver);
        self.start_over();
    }

    /// The presentation at a session's start: nothing remembered, the
    /// console the driver's.
    fn start_over(&mut self) {
        self.renderer.reset();
        self.reset_pointer();
        self.renderer.console_version = self.session.driver.console_version();
        self.ds_voices.reset();
        self.assist.reset_round();
        self.modern_down = false;
        self.back_special_down = false;
        self.last_effective_buttons = 0;
        if let Some(audio) = &mut self.audio {
            audio.stop_voices();
        }
        self.clock.rest();
    }

    // ---- Running ----------------------------------------------------------

    /// Run the ticks due after `elapsed` more time, with `buttons` held (the
    /// GBA's button mask, `saito_battle::input::keys`): `elapsed` at the
    /// original's rate times the speed, the part of a tick left over kept
    /// for the next call. None while paused or stopped. The ticks run.
    ///
    /// A host calls it once a display frame. A frame that comes late owes
    /// two ticks, of which only the second's picture would be shown: on a
    /// display with frames to spare (faster than the ticks, on average), it
    /// keeps one of what it owes for the next frame, so each tick has its
    /// picture (one tick later, until the frames to spare make it up).
    pub fn advance(&mut self, elapsed: Duration, buttons: u16) -> u32 {
        if self.paused || self.session.stopped.is_some() {
            self.clock.rest();
            return 0;
        }
        let due = self.clock.due(elapsed, SPEEDS[self.speed]);
        (0..due).take_while(|_| self.tick(buttons)).count() as u32
    }

    /// Ask to switch to member `member` of the local side's party (0 its own
    /// navi, 1 and 2 its partners: `saito_battle::party`): the next tick
    /// that runs carries it, once, as the tick's switch request
    /// (`PlayerTick::switch_to`, the DS's input packet +7), whichever the
    /// buttons; a later ask before it runs replaces it. Whether the switch
    /// is made is the battle's (its rules refuse one past the round's limit,
    /// or to a member at 0 HP). A host maps its own controls to a member
    /// (EXE5 DS's X and Y, its panel's two buttons: [`crate::party::Panel`]).
    pub fn ask_switch(&mut self, member: u8) {
        self.switch = Some(member);
    }

    /// Ask to send an EXE5DS microphone shout at `tier` (`1` = low, `2` = medium,
    /// `3` = high) on the next tick that runs. If multiple asks arrive before a
    /// tick runs, the highest tier wins.
    pub fn ask_shout(&mut self, tier: u8) {
        let clamped = tier.min(3);
        if clamped > self.shout {
            self.shout = clamped;
        }
    }

    /// Whether the local side's active navi is currently in EXE5DS Danger
    /// (Critical) state and eligible to trigger a microphone shout.
    pub fn can_shout(&self) -> bool {
        let side = self.session.battle.setup.local_side;
        self.session.battle.is_danger(side)
    }

    /// Choose on the local player's custom screen (`saito_battle::ScreenChoice`: a chip picked, a button pressed,
    /// OK, a take-back, an entry of the form list chosen), as a pointer does it (their keys choose through their
    /// layer, as the buttons given each tick): the next tick that runs carries it, once, whichever the buttons; a
    /// later choice before it runs replaces it. Whether the screen takes it is the battle's (it does while it
    /// chooses, and refuses what can't be picked).
    pub fn choose(&mut self, choice: saito_battle::ScreenChoice) {
        self.choice = Some(choice);
    }

    /// Lock (or clear) the Modern Mode preset for this session.
    pub fn set_modern_preset(&mut self, preset: Option<&'static crate::modern::Preset>) {
        self.assist.set_modern_preset(preset);
    }

    /// Update the live host state of the Modern Mode button and standalone `B+←` shortcut button.
    pub fn set_assist_buttons(&mut self, modern_down: bool, back_special_down: bool) {
        self.modern_down = modern_down;
        self.back_special_down = back_special_down;
    }

    /// Remaining stored charges (`0..=2`) for the standalone `B+←` shortcut.
    pub fn back_special_charges(&self) -> u8 {
        self.assist.back_special_charges()
    }

    /// Live fighting ticks remaining (`0..=60`) until the next `B+←` shortcut charge refills.
    pub fn back_special_recharge(&self) -> u16 {
        self.assist.back_special_recharge()
    }

    /// Whether a Modern Mode command sequence is currently playing out.
    pub fn modern_sequence_active(&self) -> bool {
        self.assist.modern_sequence_active()
    }

    /// Latest 10-bit GBA button mask sent to the simulation on the most recent fresh tick.
    pub fn last_effective_buttons(&self) -> u16 {
        self.last_effective_buttons
    }

    /// Enable or disable pointer drag-and-drop on the custom screen.
    pub fn set_drag_enabled(&mut self, enabled: bool) {
        self.drag_enabled = enabled;
        if !enabled {
            self.pointer.cancel_drag();
        }
    }

    /// Enable or disable touch-screen drag ergonomics (wider drag threshold and
    /// upward ghost offset so the fingertip doesn't obscure the dragged chip).
    pub fn set_touch_drag(&mut self, touch: bool) {
        self.touch_drag = touch;
    }

    fn drag_context(&self, side: u8) -> crate::pointer::DragContext {
        use saito_battle::custom::{SlotKind, SlotState, layer::{Sub, is_locked_first_pick}};

        let Some(p) = self.session.battle.presented(side) else {
            return crate::pointer::DragContext::default();
        };
        let Some(layer) = self.session.driver.layers()[side as usize & 1] else {
            return crate::pointer::DragContext::default();
        };
        let can_peek = p.screen.phase.is_picking()
            && layer.hidden().is_none()
            && matches!(layer.sub, Sub::None | Sub::Description { from_list: false, .. });
        if !self.drag_enabled || !can_peek {
            return crate::pointer::DragContext { can_peek, ..crate::pointer::DragContext::default() };
        }
        let mut draggable_slots: u16 = 0;
        let mut capsule_slots: u16 = 0;
        for s in 0..10u8 {
            let slot = p.screen.slots[s as usize];
            match slot.kind {
                SlotKind::Chip { .. } | SlotKind::Offered(_) if slot.state == SlotState::Selectable => {
                    draggable_slots |= 1 << s;
                }
                SlotKind::Button { .. } if slot.face.is_some() && slot.state != SlotState::Selected => {
                    draggable_slots |= 1 << s;
                    capsule_slots |= 1 << s;
                }
                SlotKind::Button { .. }
                    if p.arm_change_slot.is_some()
                        && p.arm_change_slot == p.screen.button_slot(s)
                        && p.screen.hold.is_some() =>
                {
                    draggable_slots |= 1 << s;
                }
                _ => {}
            }
        }
        let mut drop_buttons: u16 = 0;
        for s in 0..12u8 {
            if !matches!(p.screen.slots[s as usize].kind, SlotKind::Button { .. }) {
                continue;
            }
            let Some(btn) = p.screen.button_slot(s) else { continue };
            let btn_state = p.screen.slots[btn as usize].state;
            let is_offer = p.form_offer.button_slot == Some(btn) && btn_state != SlotState::Selected;
            let is_arm = p.arm_change_slot == Some(btn);
            let is_cap = p.screen.slots[btn as usize].face.is_some() && btn_state != SlotState::Selected;
            if is_offer || is_arm || is_cap {
                drop_buttons |= 1 << s;
            }
        }
        crate::pointer::DragContext {
            enabled: true,
            touch: self.touch_drag,
            can_peek: true,
            picks: p.screen.selection().len() as u8,
            locked_first: is_locked_first_pick(p.screen, p.folder, &p.view),
            draggable_slots,
            capsule_slots,
            drop_buttons,
            column_rect: self.renderer.column_rect(side),
        }
    }

    fn current_drag_overlay(&self) -> Option<saito_render::custom::DragOverlay> {
        use saito_battle::content::ChipFlags;
        use saito_battle::custom::{SlotKind, SlotState, layer::{DragSource, DropTarget, Target, is_locked_first_pick}, screen::checked};
        use saito_render::custom::{DragOverlay, DropVisual};
        use saito_render::textlayer::Rect;

        let side = self.session.battle.setup.local_side;
        let drag = self.pointer.active_drag()?;
        let p = self.session.battle.presented(side)?;
        if !p.screen.phase.is_picking() {
            return None;
        }
        let sel = p.screen.selection();
        let n = sel.len();
        let locked = is_locked_first_pick(p.screen, p.folder, &p.view);

        let held_arm = matches!(
            drag.from,
            DragSource::Slot(s) if p.arm_change_slot.is_some() && p.arm_change_slot == p.screen.button_slot(s) && p.screen.hold.is_some()
        );
        let is_capsule = matches!(
            drag.from,
            DragSource::Slot(s) if s < 12 && p.screen.slots[s as usize].face.is_some() && p.screen.slots[s as usize].state != SlotState::Selected
        );

        let chip = match drag.from {
            DragSource::Slot(s) => {
                if let Some(btn) = p.screen.button_slot(s)
                    && p.arm_change_slot == Some(btn)
                    && let Some(h) = p.screen.hold
                {
                    p.screen.chip_in(h.chip, p.folder).map(|c| checked(c, &p.view).id)
                } else if let Some(face) = p.screen.slots.get(s as usize).and_then(|sl| sl.face) {
                    Some(face)
                } else {
                    p.screen.chip_in(s, p.folder).map(|c| checked(c, &p.view).id)
                }
            }
            DragSource::Pick(k) => sel.get(k as usize).and_then(|&s| {
                p.screen
                    .chip_in(s, p.folder)
                    .map(|c| checked(c, &p.view).id)
                    .or_else(|| p.screen.slots[s as usize].face)
            }),
        };

        let target = match drag.to {
            DropTarget::InsertAt(pos) => {
                if is_capsule {
                    None
                } else if held_arm {
                    if p.screen.hold.is_some_and(|h| n < 5 && !(locked && pos == 0) && p.screen.fits(h.chip, None, &p.view, p.folder)) {
                        self.renderer.column_rect(side).map(|col| DropVisual::InsertLine {
                            x: col.x,
                            y: col.y + (pos.min(5) as i32) * 16,
                            w: col.w,
                        })
                    } else {
                        None
                    }
                } else if locked && (pos == 0 || matches!(drag.from, DragSource::Pick(0))) {
                    None
                } else if matches!(drag.from, DragSource::Slot(_)) && n >= 5 {
                    None
                } else if matches!(drag.from, DragSource::Pick(k) if pos == k || pos == k + 1) {
                    None
                } else {
                    self.renderer.column_rect(side).map(|col| DropVisual::InsertLine {
                        x: col.x,
                        y: col.y + (pos.min(5) as i32) * 16,
                        w: col.w,
                    })
                }
            }
            DropTarget::ReplaceOrSwap(k) => {
                if (k as usize) >= n {
                    None
                } else if matches!(drag.from, DragSource::Pick(src_k) if src_k == k) {
                    None
                } else if locked && (k == 0 || matches!(drag.from, DragSource::Pick(0))) {
                    None
                } else if held_arm {
                    if p.screen.hold.is_some_and(|h| p.screen.fits(h.chip, Some(k), &p.view, p.folder)) {
                        self.renderer
                            .target_rect(side, Target::Pick(k))
                            .or_else(|| self.renderer.column_rect(side).map(|col| Rect::new(col.x, col.y + k as i32 * 16, col.w, 16)))
                            .map(DropVisual::Highlight)
                    } else {
                        None
                    }
                } else if is_capsule {
                    let target_slot = sel[k as usize];
                    let ok = matches!(p.screen.slots[target_slot as usize].kind, SlotKind::Chip { .. } | SlotKind::Offered(_))
                        && p.screen.slots[target_slot as usize].attached.is_none()
                        && p.screen
                            .chip_in(target_slot, p.folder)
                            .is_some_and(|raw| p.view.library.chip(checked(raw, &p.view).id).flags.has(ChipFlags::HAS_DAMAGE));
                    if ok {
                        self.renderer
                            .target_rect(side, Target::Pick(k))
                            .or_else(|| self.renderer.column_rect(side).map(|col| Rect::new(col.x, col.y + k as i32 * 16, col.w, 16)))
                            .map(DropVisual::Highlight)
                    } else {
                        None
                    }
                } else {
                    self.renderer
                        .target_rect(side, Target::Pick(k))
                        .or_else(|| self.renderer.column_rect(side).map(|col| Rect::new(col.x, col.y + k as i32 * 16, col.w, 16)))
                        .map(DropVisual::Highlight)
                }
            }
            DropTarget::Button(raw_btn) => {
                let btn = p.screen.button_slot(raw_btn).unwrap_or(raw_btn);
                let ok = if held_arm || is_capsule {
                    false
                } else {
                    let chip_slot = match drag.from {
                        DragSource::Slot(s) => Some(s),
                        DragSource::Pick(k) => sel.get(k as usize).copied(),
                    };
                    if let Some(cs) = chip_slot {
                        if p.form_offer.button_slot == Some(btn) {
                            (matches!(drag.from, DragSource::Pick(_)) || n < 5) && (p.form_offer.eligible_slots & (1 << cs)) != 0
                        } else if p.arm_change_slot == Some(btn) {
                            (matches!(drag.from, DragSource::Pick(_)) || n < 5) && (p.arm_change_eligible & (1 << cs)) != 0
                        } else if p.screen.slots[btn as usize].face.is_some() {
                            p.screen.slots[btn as usize].state != SlotState::Selected
                                && matches!(p.screen.slots[cs as usize].kind, SlotKind::Chip { .. } | SlotKind::Offered(_))
                                && (matches!(drag.from, DragSource::Pick(_)) || n < 5)
                                && p.screen.slots[cs as usize].attached.is_none()
                                && p.screen
                                    .chip_in(cs, p.folder)
                                    .is_some_and(|raw| p.view.library.chip(checked(raw, &p.view).id).flags.has(ChipFlags::HAS_DAMAGE))
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if ok {
                    let rect = self.renderer.target_rect(side, Target::Slot(btn)).map(|r| {
                        if let Some(r2) = self.renderer.target_rect(side, Target::Slot(btn + 1))
                            && matches!(p.screen.slots.get(btn as usize + 1).map(|x| x.kind), Some(SlotKind::Button { .. }))
                            && p.screen.button_slot(btn + 1) == Some(btn)
                        {
                            let x0 = r.x.min(r2.x);
                            let y0 = r.y.min(r2.y);
                            let x1 = (r.x + r.w).max(r2.x + r2.w);
                            let y1 = (r.y + r.h).max(r2.y + r2.h);
                            Rect::new(x0, y0, x1 - x0, y1 - y0)
                        } else {
                            r
                        }
                    });
                    rect.map(DropVisual::Highlight)
                } else {
                    None
                }
            }
            DropTarget::Outside => (matches!(drag.from, DragSource::Pick(_)) || held_arm).then_some(DropVisual::Remove),
        };
        let overlay_y = if self.touch_drag {
            (drag.y - crate::pointer::TOUCH_DRAG_LIFT_Y).max(8)
        } else {
            drag.y
        };
        Some(DragOverlay { side, chip, x: drag.x, y: overlay_y, target })
    }

    fn chip_row(&self) -> Option<(saito_render::textlayer::Rect, saito_content_api::RealOpHud)> {
        use saito_battle::battle::{fight, mode};
        let rect = self.renderer.real_op_row()?;
        let b = &self.session.battle;
        let hand = b.real_op_hud[b.setup.local_side as usize & 1]?;
        if self.held || self.paused || (self.chip_delay != 0 && !self.chip_delay_from_hover) || hand.shuffling
            || b.paused || b.is_dimmed() || b.tactics.is_some() || b.is_battle_over()
            || b.round.mode != mode::FIGHTING || b.fight.state != fight::FIGHTING
        {
            return None;
        }
        Some((rect, hand))
    }

    fn chip_at(&self, x: i32, y: i32) -> Option<u8> {
        let (r, hand) = self.chip_row()?;
        if x < r.x || x >= r.x + r.w || y < r.y || y >= r.y + r.h {
            return None;
        }
        let slot = ((x - r.x) * 3 / r.w) as usize;
        hand.slots[slot].map(|_| slot as u8)
    }

    // Controller 3 moves before confirming. With three wrapping slots,
    // every occupied slot is at most one directional press away.
    fn chip_buttons(&self, held: u16) -> u16 {
        let (slot, confirm) = match self.chip_action {
            Some(ChipAction::Hover(slot)) => (slot, 0),
            Some(ChipAction::Click(slot)) => (slot, keys::A),
            None => return 0,
        };
        let Some((_, hand)) = self.chip_row() else { return 0 };
        if self.chip_delay != 0
            || hand.slots[slot as usize].is_none()
            || held & (CHIP_CONTROLS | keys::L | keys::R) != 0
        {
            return 0;
        }
        confirm | match (slot + 3 - hand.cursor) % 3 {
            0 => 0,
            1 => keys::RIGHT,
            _ => keys::LEFT,
        }
    }

    fn local_tactics(&self) -> Option<&saito_battle::tactics::TacticsSideState> {
        let b = &self.session.battle;
        Some(&b.tactics.as_ref()?.sides[b.setup.local_side as usize & 1])
    }

    fn assist_input_delay(&self, side: u8) -> u32 {
        self.session.driver.input_lead(side)
    }

    fn pointer_delay(&self, side: u8) -> u32 {
        self.session.driver.net_status().map_or_else(
            || u32::from(self.session.driver.delays()[side as usize & 1]),
            // NetPlayer presents the frame before the delayed input runs.
            |net| net.input_delay.saturating_add(1),
        ).max(1)
    }

    fn reset_pointer(&mut self) {
        self.tactics_input = tactics::Input::default();
        self.chip_action = None;
        self.chip_delay = 0;
        self.chip_delay_from_hover = false;
        self.pointer.clear();
    }

    /// Mouse or touch event in the last frame's pixels. A local player
    /// can point at the operation bar, Tactics menu or targets on the
    /// custom screen. Replays ignore pointer input.
    pub fn point(&mut self, e: crate::pointer::PointerEvent) {
        let side = self.session.battle.setup.local_side;
        if let Some(menu) = &self.session.battle.tactics {
            if !self.paused && !self.held && self.session.driver.layer_mut(side).is_some() {
                self.tactics_input.point(&mut self.pointer, e, &menu.sides[side as usize & 1], &self.renderer);
            }
            return;
        }
        if self.session.battle.real_op_hud[side as usize & 1].is_some() {
            use crate::pointer::PointerKind;
            use saito_battle::custom::layer::{Gesture, Target};
            if self.session.driver.layer_mut(side).is_none() {
                return;
            }
            let target = self.chip_at(e.x.floor() as i32, e.y.floor() as i32).map(Target::Slot);
            let gesture = self.pointer.event(e, |_, _| target);
            // A completed click wins over subsequent motion before the tick.
            // Down also emits Over for touch, where only release should act.
            self.chip_action = match (e.kind, gesture) {
                (_, Some(Gesture::Click(Some(Target::Slot(slot))))) => Some(ChipAction::Click(slot)),
                _ if matches!(self.chip_action, Some(ChipAction::Click(_))) => self.chip_action,
                (PointerKind::Moved, Some(Gesture::Over(Target::Slot(slot)))) => Some(ChipAction::Hover(slot)),
                (PointerKind::Cancel | PointerKind::Left, _) => None,
                _ => self.chip_action.filter(|action| matches!(action, ChipAction::Hover(slot) if target == Some(Target::Slot(*slot)))),
            };
            return;
        }
        let ctx = self.drag_context(side);
        let renderer = &self.renderer;
        let gesture = self.pointer.event_with_drag(e, |x, y| renderer.target_at(side, x.floor() as i32, y.floor() as i32), &ctx);
        if let (Some(g), Some(layer)) = (gesture, self.session.driver.layer_mut(side)) {
            layer.point(g);
        }
    }

    /// Mouse wheel or trackpad scroll in the last frame's pixels. Returns
    /// whether the battle consumed the scroll (for example, paging the EXE4.5
    /// Tactics target list).
    pub fn scroll(&mut self, x: f32, y: f32, delta_y: f32) -> bool {
        let side = self.session.battle.setup.local_side;
        if let Some(menu) = &self.session.battle.tactics {
            if !self.paused && !self.held && self.session.driver.layer_mut(side).is_some() {
                return self.tactics_input.scroll(&mut self.pointer, x, y, delta_y, &menu.sides[side as usize & 1], &self.renderer);
            }
        }
        false
    }

    /// How a host system-back action should interact with the local player's
    /// active EXE4.5 Tactics menu right now.
    pub fn tactics_back_state(&self) -> TacticsBack {
        let side = self.session.battle.setup.local_side;
        if self.paused || self.held || self.session.driver.layers()[side as usize & 1].is_none() {
            return TacticsBack::Unhandled;
        }
        let Some(st) = self.local_tactics() else {
            return TacticsBack::Unhandled;
        };
        if tactics::can_back(st) {
            TacticsBack::Back
        } else if matches!(
            st.phase,
            saito_battle::tactics::TacticsPhase::Opening { .. }
                | saito_battle::tactics::TacticsPhase::Closing { .. }
        ) {
            TacticsBack::Busy
        } else {
            TacticsBack::Unhandled
        }
    }

    /// Send a `B` (cancel / go back) press to the local player's active EXE4.5
    /// Tactics menu when its current sub-menu accepts it. Returns `true` if
    /// Tactics consumed the back action.
    pub fn press_tactics_back(&mut self) -> bool {
        if self.tactics_back_state() != TacticsBack::Back {
            return false;
        }
        let side = self.session.battle.setup.local_side;
        let Some(st) = self.session.battle.tactics.as_ref().map(|t| &t.sides[side as usize & 1]) else {
            return false;
        };
        self.tactics_input.back(st)
    }

    /// Whether the pointer is over a chip, Tactics or custom screen target in
    /// the last frame drawn, a host's cue for a hand cursor.
    pub fn pointer_on_target(&self) -> bool {
        let side = self.session.battle.setup.local_side;
        if let Some(st) = self.local_tactics() {
            return self.pointer.at().is_some_and(|(x, y)| tactics::at(&self.renderer, st, x, y).is_some());
        }
        self.pointer.at().is_some_and(|(x, y)| self.chip_at(x, y).is_some() || self.renderer.target_at(side, x, y).is_some())
    }

    /// Whether the last frame accepts local pointer input on the
    /// custom screen, Tactics menu or operation bar.
    pub fn takes_pointer(&mut self) -> bool {
        let side = self.session.battle.setup.local_side;
        if self.session.driver.layer_mut(side).is_none() {
            return false;
        }
        if let Some(st) = self.local_tactics() {
            return !self.paused && !self.held && tactics::active(&self.renderer, st);
        }
        self.chip_row().is_some() || self.renderer.targets(side).next().is_some() || self.pointer.is_peeking() || self.pointer.peek_scroll() > 0
    }

    /// Run one tick with `buttons` held, whatever the clock or the pause
    /// say: a host that paces itself, or a frame's step while paused. (A
    /// driver that runs the battle itself, netplay's, runs one wall-clock
    /// frame, which may wait.) False, with [`Player::stopped`] saying why,
    /// when the battle can't go on.
    pub fn tick(&mut self, buttons: u16) -> bool {
        if self.held && self.session.stopped.is_none() {
            // (Held: the sound of a tick and a frame of the stage's scenery, and nothing of the battle's.)
            self.renderer.scenery_frame(&self.session.battle);
            if let Some(audio) = &mut self.audio {
                audio.tick(&mut self.samples);
                if self.samples.len() > MOST_SAMPLES {
                    let over = self.samples.len() - MOST_SAMPLES;
                    self.samples.drain(..over);
                }
            }
            return true;
        }
        // (The tick's input: the buttons, and the switch asked for and the choice made until a tick that ran
        // carried them. A driver that runs the battle itself may wait this frame: they wait with it.)
        let local_side = self.session.battle.setup.local_side;
        let live_control = self.session.driver.layers()[local_side as usize & 1].is_some();
        let (eff_buttons, chip_buttons, next_assist) = if live_control {
            let (eff, next) = self.assist.plan_tick(
                &self.session.battle,
                local_side,
                buttons & keys::GBA,
                self.modern_down,
                self.back_special_down,
                self.assist_input_delay(local_side),
            );
            (eff, self.chip_buttons(eff), Some(next))
        } else {
            (buttons & keys::GBA, 0, None)
        };
        let mut tactics_input = self.tactics_input;
        let phase = self.local_tactics().map(|st| st.phase);
        let eff_buttons = if let Some(st) = self
            .local_tactics()
            .filter(|st| live_control && (tactics::active(&self.renderer, st) || tactics_input.has_back()))
        {
            tactics_input.buttons(st, eff_buttons, || self.pointer_delay(local_side))
        } else {
            eff_buttons
        };
        // Assist maps the ten common buttons. Pass any extra buttons
        // through untouched, only when the game uses them.
        let eff_buttons = eff_buttons | chip_buttons | (buttons & keys::EXTRA & self.session.battle.button_mask());
        let input = saito_battle::PlayerTick { held: eff_buttons, switch_to: self.switch, mic_tier: self.shout, choice: self.choice, escape: false };
        if !self.session.step(input) {
            return false;
        }
        if self.session.fresh {
            if let Some(next) = next_assist {
                self.assist = next;
            }
            self.last_effective_buttons = eff_buttons;
            self.switch = None;
            self.shout = 0;
            self.choice = None;
            let side = self.session.battle.setup.local_side;
            let layer_present = self.session.driver.layers()[side as usize & 1].is_some();
            if (self.chip_delay == 0 && eff_buttons & (keys::L | keys::R) == 0) || eff_buttons & CHIP_CONTROLS != 0 {
                self.chip_action = None;
            }
            let next_phase = self.local_tactics().map(|st| st.phase);
            let same_screen = phase == next_phase
                || matches!(
                    (phase, next_phase),
                    (
                        Some(saito_battle::tactics::TacticsPhase::OpponentPrompt { .. }),
                        Some(saito_battle::tactics::TacticsPhase::OpponentPrompt { .. }),
                    )
                );
            if !same_screen {
                use saito_battle::tactics::TacticsPhase;
                self.reset_pointer();
                if matches!(phase, Some(TacticsPhase::Target | TacticsPhase::Distance))
                    && let Some(TacticsPhase::ChipInfo { slot, .. }) = next_phase
                    && tactics_input.switching_chip(slot)
                {
                    self.tactics_input = tactics_input;
                }
            } else if phase.is_some() {
                self.tactics_input = tactics_input;
            } else if self.session.battle.real_op_hud[side as usize & 1].is_some() {
                // A second click must not act on an old cursor during input
                // delay. Also leave a release tick between button pulses.
                self.chip_delay = self.chip_delay.saturating_sub(1);
                if eff_buttons & CHIP_CONTROLS != 0 {
                    self.chip_delay_from_hover = chip_buttons != 0 && chip_buttons & keys::A == 0;
                    self.chip_delay = self.pointer_delay(side);
                }
                if self.chip_row().is_none() {
                    self.chip_action = None;
                    self.pointer.cancel_press();
                }
            } else if layer_present {
                // A held finger describes, and a stationary mouse picks
                // up newly opened targets like EXE6's Cross list.
                let renderer = &self.renderer;
                if let Some(g) = self.pointer.tick() {
                    if let Some(layer) = self.session.driver.layer_mut(side) {
                        layer.point(g);
                    }
                }
                if let Some(g) = self.pointer.sync_hover(|x, y| renderer.target_at(side, x.floor() as i32, y.floor() as i32)) {
                    if let Some(layer) = self.session.driver.layer_mut(side) {
                        layer.point(g);
                    }
                }
            }
        }
        if self.session.new_round {
            self.renderer.reset();
            self.reset_pointer();
            self.ds_voices.reset();
            self.assist.reset_round();
            self.last_effective_buttons = 0;
            if let Some(audio) = &mut self.audio {
                audio.stop_voices();
            }
        }
        {
            let side = self.session.battle.setup.local_side;
            let in_choosing = self
                .session
                .battle
                .presented(side)
                .is_some_and(|p| p.screen.phase.is_picking());
            let hidden = self.session.driver.layers()[side as usize & 1].is_some_and(|l| l.hidden().is_some());
            if !in_choosing {
                self.pointer.cancel_drag();
                self.pointer.cancel_peek();
            } else if hidden {
                self.pointer.cancel_peek();
            }
        }
        if self.session.fresh {
            self.renderer.observe(&self.session.battle);
        } else if self.real_time() {
            // (A real-time frame that ran no tick: the other player's input isn't in yet, or the clocks are being
            // evened. The stage's scenery moves on a frame as a held battle's does, so a stall doesn't stop the
            // background (the user: "does background etc continue animating? should it since it's presentation
            // only?"). Drawing alone: neither peer's battle sees it.)
            self.renderer.scenery_frame(&self.session.battle);
        }
        let real_time = self.real_time();
        let active_bg = if self.presentation.is_some() {
            self.renderer
                .background_override()
                .unwrap_or_else(|| self.session.ended.as_deref().unwrap_or(&self.session.battle).setup.settings.background)
        } else {
            self.session.ended.as_deref().unwrap_or(&self.session.battle).setup.settings.background
        };
        if let Some(audio) = &mut self.audio {
            // (The round whose cues these are: the one a step that ended a round ended, else the battle's.)
            audio.round(active_bg);
            match &self.session.sound {
                // What a driver that runs the battle itself made of the
                // frame (netplay: plays, and cancels of cues played on a
                // wrong prediction), or a round's last cues.
                Some(actions) => {
                    audio.handle_actions(actions.iter().copied());
                    // (Netplay's frame: the local player's layer's sounds of it, the cursor's, its sub-screens' and
                    // the dark chip hover's, at once: no tick of the battle's makes them, and none is taken back.)
                    let shown = self.session.battle.setup.local_side as usize & 1;
                    if let Some(layer) = self.session.driver.layers()[shown].filter(|_| self.session.fresh && real_time) {
                        audio.handle(&layer.cues(&self.session.battle));
                    }
                }
                None => audio.handle(&crate::session::heard(&self.session.battle, self.session.driver.layers())),
            }
            if self.session.fresh {
                let observed = self.session.ended.as_deref().unwrap_or(&self.session.battle);
                let side = observed.setup.local_side;
                self.ds_voices.observe(observed, side, audio);
            }
        }
        self.apply_round_presentation();
        if let Some(audio) = &mut self.audio {
            audio.tick(&mut self.samples);
            if self.samples.len() > MOST_SAMPLES {
                let over = self.samples.len() - MOST_SAMPLES;
                self.samples.drain(..over);
            }
        }
        true
    }

    /// Whether the battle runs in real time with another player (netplay):
    /// it can't be paused, run at another speed or started over.
    pub fn real_time(&self) -> bool {
        self.session.driver.real_time()
    }

    /// Pause or go on. False (and nothing changes) in real time.
    pub fn set_paused(&mut self, paused: bool) -> bool {
        if self.real_time() {
            return false;
        }
        if paused && (self.renderer.real_op_row().is_some() || self.local_tactics().is_some()) {
            self.tactics_input = tactics::Input::default();
            self.chip_action = None;
            self.pointer.clear();
        }
        self.paused = paused;
        true
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Hold the battle where it stands, or let it go on (a host's menu over a battle: saito's practice menu,
    /// wherever it opens). Held, a tick ([`Player::tick`], [`Player::advance`]) steps nothing of the battle (no
    /// state, no cue, no input reaches it: its ticks don't count), but it looks and sounds as the game's own
    /// pause does: its sound goes on (the music and what was sounding play on as the ticks due would have them,
    /// no cue new), and the stage's scenery moves on a frame a tick on a clock of the picture's own
    /// (`Renderer::scenery_frame`: the background's animation and scroll, the panels' own animations), from
    /// where it was and on from there after the hold, so nothing jumps back. Unlike a pause, the clock runs,
    /// for the sound's and the scenery's sake. The scenery's frames are the renderer's alone: nothing of them is
    /// in the battle, its snapshot or its digest, and a battle never held draws as it always has. False (and
    /// nothing changes) in real time.
    pub fn set_held(&mut self, held: bool) -> bool {
        if self.real_time() {
            return false;
        }
        if held && (self.renderer.real_op_row().is_some() || self.local_tactics().is_some()) {
            self.tactics_input = tactics::Input::default();
            self.chip_action = None;
            self.pointer.clear();
        }
        self.held = held;
        true
    }

    pub fn held(&self) -> bool {
        self.held
    }

    /// The next slower of [`SPEEDS`]. False in real time.
    pub fn slower(&mut self) -> bool {
        if self.real_time() {
            return false;
        }
        self.speed = self.speed.saturating_sub(1);
        true
    }

    /// The next faster of [`SPEEDS`]. False in real time.
    pub fn faster(&mut self) -> bool {
        if self.real_time() {
            return false;
        }
        self.speed = (self.speed + 1).min(SPEEDS.len() - 1);
        true
    }

    /// The speed, as a multiple of the original's.
    pub fn speed(&self) -> f64 {
        SPEEDS[self.speed]
    }

    /// The players who pressed START in the fight since the last call, by
    /// side, each where the game's own pause was: a match's pause is its
    /// host's (`saito_match::HOST_KEYS`), so the battle went on and this is
    /// the host's cue to open its own menu, holding the ticks meanwhile
    /// where it may ([`Player::set_paused`]: live play and replays, never in
    /// real time). START anywhere else (the custom screen, a window, a
    /// chatbox) is the game's and isn't said. In a netplay match only the
    /// local player's is said, on the tick as it was first simulated. None
    /// from a recording of the original, whose battle pauses itself.
    pub fn take_pause_requests(&mut self) -> [bool; 2] {
        std::mem::take(&mut self.session.pause_requests)
    }

    /// What the navi the local player fights does, in live play; none for a
    /// battle whose other navi is somebody's (netplay, a replay, a trace).
    pub fn opponent(&self) -> Option<Opponent> {
        self.session.driver.opponent()
    }

    /// Have it do `opponent` from the next tick on: either choice changed
    /// alone, while the set runs. False (and nothing changes) for a battle
    /// that plays no opponent, or when switching to a simulation-modifying
    /// practice opponent while a replay or spectate recorder is active.
    pub fn set_opponent(&mut self, opponent: Opponent) -> bool {
        let recording = self.session.recorder.is_some() || self.session.spectate_recorder.is_some();
        if recording && !crate::driver::LivePlayer::opponent_recordable(self.session.battle.game_rules().flow.real_operation(), opponent.in_fight) {
            return false;
        }
        self.session.driver.set_opponent(opponent)
    }

    /// A training session's options on live play (none for a battle that
    /// isn't live play).
    pub fn training(&self) -> Option<Training> {
        self.session.driver.live().map(LivePlayer::training)
    }

    /// Have a training session's options change the battle, at once and
    /// before every tick after (`LivePlayer::set_training`). False (and
    /// nothing changes) for a battle that isn't live play, and while a
    /// replay of it is written: what the options change isn't a match's.
    pub fn set_training(&mut self, training: Training) -> bool {
        let session = &mut self.session;
        let Some(live) = session.driver.live_mut().filter(|_| session.recorder.is_none()) else { return false };
        live.set_training(training, &mut session.battle);
        true
    }

    /// The active Practice all-chips (`*`) catalog on live play, if enabled.
    pub fn chip_catalog(&self) -> Option<&ChipCatalog> {
        self.session.driver.live().and_then(LivePlayer::chip_catalog)
    }

    /// Enable, update, or disable the Practice all-chips (`*`) catalog on live play.
    pub fn set_chip_catalog(&mut self, catalog: Option<ChipCatalog>) -> bool {
        let session = &mut self.session;
        let Some(live) = session.driver.live_mut().filter(|_| session.recorder.is_none()) else { return false };
        live.set_chip_catalog(catalog, &mut session.battle);
        true
    }

    /// Enable or disable the Practice-only EXE5DS Sea-panel step cry easter egg.
    pub fn set_ds_sea_step_cry(&mut self, on: bool) {
        self.ds_voices.set_sea_step_cry(on);
    }

    /// Update EXE4.5 Real Operation Auto Charge bits on live Practice play without restarting
    /// the current battle, while replacing the stored set so subsequent restarts keep them.
    pub fn set_real_op_auto_charge(&mut self, set: saito_match::Set) -> bool {
        let session = &mut self.session;
        let Some(live) = session.driver.live_mut().filter(|_| session.recorder.is_none()) else { return false };
        const MASK: u32 = saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1
            | saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P2;
        let bits = set.first().settings.effects & MASK;
        session.battle.setup.settings.effects = (session.battle.setup.settings.effects & !MASK) | bits;
        live.play_set(set);
        true
    }

    /// Live play's set on other backgrounds (a training session's
    /// Background changed): `set` is the one it plays from now, the same
    /// as the one playing but for its rounds' backgrounds. The battle goes
    /// on as it is, drawn on the background `set` has for the round being
    /// played, and the rounds after (and the set's next start) are on
    /// theirs, the music by background following at once (held or not). A
    /// round's background is in its setup, and the digest with it, but no
    /// tick reads it: the renderer alone does, so the battle steps as it
    /// would have. False (and nothing changes) for a battle that isn't live
    /// play, and while a recording is made.
    pub fn set_backgrounds(&mut self, set: saito_match::Set) -> bool {
        let session = &mut self.session;
        let Some(live) = session.driver.live_mut().filter(|_| session.recorder.is_none()) else { return false };
        let (first, setup) = (set.first(), &mut session.battle.setup);
        // (The round's place among the set's: the rounds before it, as its score counts them.)
        setup.settings.background = match setup.score.round {
            0 => first.settings.background,
            n => first.later_stages.get(n as usize - 1).map_or(setup.settings.background, |s| s.background),
        };
        for (now, then) in setup.later_stages.iter_mut().zip(&first.later_stages) {
            now.background = then.background;
        }
        let background = setup.settings.background;
        // (Another game's background is drawn once extracted: until then, the stage's own.)
        self.renderer.graphics().want_backgrounds(set.content(), saito_render::graphics::set_backgrounds(set.first()));
        live.play_set(set);
        // (The music by background follows at once, held or not: `BattleAudio::round`, as the round's start would.)
        if let Some(audio) = &mut self.audio {
            audio.round(background);
        }
        true
    }

    /// Live play's driver, for the rest a training session sets on it (the
    /// opponent's recording, its second pad); none for a battle that isn't
    /// live play.
    pub fn live(&self) -> Option<&LivePlayer> {
        self.session.driver.live()
    }

    pub fn live_mut(&mut self) -> Option<&mut LivePlayer> {
        self.session.driver.live_mut()
    }

    /// Have the navi the local player fights press nothing from the next
    /// tick on (a host's menu over a battle that steps on), or press as it
    /// chose again: its choices and random presses go on as they would,
    /// only what reaches the battle is held. False for a battle that plays
    /// no opponent.
    pub fn hold_opponent(&mut self, held: bool) -> bool {
        self.session.driver.hold_opponent(held)
    }

    /// Start over: what the driver plays from its beginning (a recording's
    /// round, live play's set from its first round). False in real time.
    pub fn restart(&mut self) -> bool {
        if self.real_time() {
            return false;
        }
        self.session.restart();
        self.renderer.reset();
        self.reset_pointer();
        self.clock.rest();
        self.switch = None;
        self.shout = 0;
        self.choice = None;
        self.presentation_key = None;
        self.apply_round_presentation();
        true
    }

    // ---- The picture and the sound ---------------------------------------

    /// The battle's picture now, with nothing over it: the renderer's frame size (`Renderer::frame_size`).
    pub fn frame(&mut self) -> Frame {
        let overlay = self.current_drag_overlay();
        self.renderer.set_drag_overlay(overlay);
        self.renderer.set_custom_peek(self.pointer.peek_scroll());
        self.renderer.set_tactics_distance_preview(self.tactics_input.distance_preview());
        self.renderer.set_tactics_target_preview(self.tactics_input.target_preview());
        self.renderer.set_tactics_prompt_preview(self.tactics_input.prompt_preview());
        self.renderer.set_tactics_chip_preview(self.tactics_input.chip_preview());
        let frame = self.renderer.render(&self.session.battle, self.session.driver.layers());
        self.tactics_input.mark_rendered(&mut self.pointer);
        frame
    }

    /// The picture into the host's pixels: `buffer` holds `width` x
    /// `height` of them, 0x00RRGGBB each, row by row. The frame is scaled
    /// up by the largest whole factor that fits and centered, and the sharp
    /// text and HUD (the game's own) are drawn at the buffer's resolution.
    /// Nothing else is drawn.
    pub fn present(&mut self, buffer: &mut [u32], width: usize, height: usize) {
        let frame = self.frame();
        saito_render::present::present_with_scratch(&frame, self.text.as_mut(), buffer, width, height, &mut self.present_scratch);
    }

    /// The host's levels for the battle's sound, each 0 to 1 (1: as the
    /// game plays it): its music's and its effects'
    /// (`BattleAudio::set_levels`: the sound driver mixes them, so a
    /// host can't turn one down in the samples it is given).
    pub fn set_sound_levels(&mut self, music: f32, effects: f32) {
        if let Some(audio) = &mut self.audio {
            audio.set_levels(music, effects);
        }
    }

    /// Play the battle's sounds by `parts` from now on (`Sound::parts`: the
    /// game's own, or a battle theme in place of its music), as a host
    /// changes the battle's music while it runs: the music playing now, if it
    /// is the battle's own, starts again as the new song at once
    /// (`BattleAudio::set_songs`). Presentation alone: the battle and its
    /// cues are the same. Nothing for a player without audio.
    pub fn set_sound_parts(&mut self, (banks, songs): crate::preload::SoundParts) {
        if let Some(audio) = &mut self.audio {
            audio.set_round_music(None);
            audio.set_songs(banks, songs);
        }
    }

    /// Play the battle's music by its round's background from now on
    /// (`music`: each background's music in place of the battle's own;
    /// docs/app.md §1, "The battle's music"): the round on now's at once, as
    /// [`Player::set_sound_parts`] changes it, and each round after it as it
    /// starts. Presentation alone. Nothing for a player without audio.
    pub fn set_round_music(&mut self, music: std::sync::Arc<saito_audio::RoundMusic>) {
        if let Some(audio) = &mut self.audio {
            audio.set_round_music(Some(music));
            audio.round(self.session.battle.setup.settings.background);
        }
    }

    /// Install or clear a client-local per-round presentation resolver (stage
    /// background override and BGM per round/score). Presentation only: the
    /// simulation state and digests are never modified.
    pub fn set_round_presentation(&mut self, resolver: Option<RoundResolver>) {
        self.presentation = resolver;
        self.presentation_key = None;
        if self.presentation.is_some() {
            if let Some(audio) = &mut self.audio {
                audio.set_round_music(None);
            }
            self.apply_round_presentation();
        } else {
            self.renderer.set_background_override(None);
        }
    }

    fn apply_round_presentation(&mut self) {
        let score = self.session.battle.setup.score;
        let key = (score.round, score.wins, score.losses);
        if self.presentation_key == Some(key) {
            return;
        }
        let Some(resolver) = &mut self.presentation else { return };
        let max_rounds = self.session.battle.setup.rounds() as u8;
        let first_to = max_rounds.saturating_add(1) / 2;
        let look = resolver(RoundContext {
            round: score.round,
            wins: score.wins,
            losses: score.losses,
            max_rounds,
            first_to,
            default_background: self.session.battle.setup.settings.background,
        });
        self.presentation_key = Some(key);
        self.renderer.set_background_override(look.background);
        if let Some(bg) = look.background {
            self.renderer.graphics().want_backgrounds(&self.session.battle.content, [bg]);
        }
        if let (Some(audio), Some((banks, songs))) = (&mut self.audio, look.sound) {
            audio.set_songs(banks, songs);
        }
    }

    /// The battle's sound as it stands (none: silent): what each game's
    /// driver plays (a host's check of the music it was given).
    pub fn audio(&self) -> Option<&BattleAudio> {
        self.audio.as_ref()
    }

    /// The sound of the ticks run since the last call, appended to `out`:
    /// stereo samples at `saito_audio::SAMPLE_RATE`, about 549 a tick,
    /// for the host's own output. Nothing from a player without audio. (A
    /// host that never asks loses all but the last second.)
    pub fn take_samples(&mut self, out: &mut Vec<[f32; 2]>) {
        out.append(&mut self.samples);
    }

    /// Show the battle in another language from the next frame: `graphics`
    /// are the game's in it (`Game::graphics(lang)`; the host loads each
    /// language it offers and keeps it, and nothing is loaded here). Only the
    /// drawing changes, the game's lettering and the content's strings: the
    /// battle doesn't know its language, what the renderer follows over
    /// time (the HUD's rolling numbers, its timers) carries on.
    pub fn set_language(&mut self, graphics: &Graphics) {
        self.renderer.set_graphics(graphics.game_graphics());
        self.renderer.set_strings(graphics.strings.clone());
    }

    /// Draw the sharp text and HUD in `font` from the next frame (another
    /// language's: the bundled font's cut of it, `Loaded::font_in`), its text
    /// renderer made again for it; nothing without either.
    pub fn set_font(&mut self, font: Option<Arc<VectorFont>>) {
        let enhancements = self.renderer.enhancements();
        if !enhancements.wants_font() {
            return;
        }
        self.renderer.set_enhancements(enhancements, font.clone());
        self.text = font.map(TextRenderer::new);
    }

    /// Draw the battle with `enhancements` from the next frame (`font`: the
    /// sharp text's and HUD's, [`crate::game::font`]; none without either),
    /// its text renderer made again for it. As with [`Player::set_language`],
    /// only the drawing changes.
    pub fn set_enhancements(&mut self, enhancements: Enhancements, font: Option<Arc<VectorFont>>) {
        let font = font.filter(|_| enhancements.wants_font());
        self.renderer.set_enhancements(enhancements, font.clone());
        self.text = font.map(TextRenderer::new);
    }

    /// Set the display player IDs / nicknames for side 0 and side 1.
    pub fn set_player_names(&mut self, names: [String; 2]) {
        self.renderer.set_player_names(names);
    }

    // ---- What a host may show ------------------------------------------------

    /// State corresponding to settled inputs for a spectator broadcast.
    pub fn settled_battle(&self) -> Option<&Battle> {
        self.session.driver.settled_battle()
    }

    /// How the connection to the other player is doing, in a netplay match
    /// (its ping, jitter and quality, the loss, the input delay and the
    /// rollbacks; and while it is down, for how long and how long is left);
    /// none for a battle without one.
    pub fn net_status(&self) -> Option<NetStatus> {
        self.session.driver.net_status()
    }

    /// In a netplay match, the player's input delay from the next frame on,
    /// in ticks (`crate::netplay::NetOptions::input_delay`: the player's
    /// own, never sent; kept within `crate::netplay::INPUT_DELAY`); false
    /// for a battle without one.
    pub fn set_input_delay(&mut self, ticks: u32) -> bool {
        self.session.driver.set_input_delay(ticks)
    }

    /// Where playback is, in a few words.
    pub fn position(&self) -> String {
        self.session.driver.position()
    }

    /// Why the battle stopped, once it has, in words for a log: the engine
    /// stopped, the input ran out, the set is over, the other player left.
    /// What a host tells its player is [`Player::stop_reason`], in its own
    /// words.
    pub fn stopped(&self) -> Option<&str> {
        self.session.stopped.as_deref()
    }

    /// Why the battle stopped, once it has, as a host can tell its player
    /// (the set ended, the other player left, the connection was lost,
    /// something internal).
    pub fn stop_reason(&self) -> Option<StopReason> {
        self.session.stop_reason
    }

    /// It stopped because what the driver plays came to its end (a
    /// recording's round ran out, a set was played out), not because
    /// something went wrong.
    pub fn finished(&self) -> bool {
        self.session.finished
    }

    /// A set's result for the local player, once it was played out (a
    /// netplay match's as soon as it is over, while the players are still
    /// connected).
    pub fn result(&self) -> Option<BattleResult> {
        self.session.result.or_else(|| self.session.driver.result())
    }

    /// Trigger the local opponent escape-forfeit sequence when the peer has
    /// left or disconnected. Returns true if the escape tail is now running.
    pub fn trigger_opponent_escape(&mut self) -> bool {
        self.session.driver.trigger_opponent_escape()
    }

    /// Trigger the local self escape-forfeit sequence when this player chooses
    /// to leave mid-match. Returns true if the escape tail is now running.
    pub fn trigger_self_escape(&mut self) -> bool {
        self.session.driver.trigger_self_escape()
    }

    /// Whether the driver is currently playing out a local escape-forfeit tail.
    pub fn finishing_escape(&self) -> bool {
        self.session.driver.finishing_escape()
    }

    /// The first difference from what the driver's source recorded, once
    /// there is one.
    pub fn diverged(&self) -> Option<&str> {
        self.session.diverged.as_deref()
    }

    /// Ticks run since the start (wall-clock frames, of a driver that runs
    /// the battle itself).
    pub fn ticks(&self) -> u64 {
        self.session.ticks
    }

    /// The battle as it stands.
    pub fn battle(&self) -> &Battle {
        &self.session.battle
    }

    /// Each side's custom screen layer the driver keeps (`saito_battle::custom::Layer`: the cursor and what only
    /// shows), by side; none for a side it keeps none of (netplay's other player).
    pub fn layers(&self) -> [Option<&saito_battle::custom::Layer>; 2] {
        self.session.driver.layers()
    }

    /// The clock the stage's scenery is drawn on now: the battle's own, and
    /// the frames it moved on while held ([`Player::set_held`]).
    pub fn stage_clock(&self) -> saito_render::stage::StageClock {
        self.renderer.stage_clock(&self.session.battle)
    }

    // ---- The parts, for a host that needs one ------------------------------

    /// The session: the driver, and the last step's details.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The renderer (what it looked up and didn't find, its graphics mode).
    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    /// The sharp text's text renderer, for drawing a frame's text items
    /// oneself (`saito_render::present`).
    pub fn text(&mut self) -> Option<&mut TextRenderer> {
        self.text.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{LivePlayer, Ran, Step, Stop, bot_tick, folder_of, live_setup};
    use saito_battle::PlayerTick;

    /// A tick of `p` with `input`: its choice made as a pointer makes one
    /// (`Player::choose`), its buttons held.
    fn tick_with(p: &mut Player, input: PlayerTick) -> bool {
        if let Some(c) = input.choice {
            p.choose(c);
        }
        p.tick(input.held)
    }
    use crate::game::Enhancements;
    use saito_battle::content::testing;
    use std::sync::Arc;

    /// A live set on the engine's test content, to play.
    fn live() -> Box<dyn Driver> {
        let content = testing::content();
        let settings = saito_battle::BattleSettings::on(&content, content.stage_by_key(testing::LINK_BATTLE));
        let folder = folder_of(&content, &[("gundels3", 13)]);
        let setup = live_setup(&content, settings, [folder, folder], "falzar", 1);
        Box::new(LivePlayer::new(saito_match::Set::new(content.clone(), setup, [folder, folder])))
    }

    fn operation_player(delay: u32) -> Player {
        operation_player_on(delay, None)
    }

    fn operation_player_on(delay: u32, stage: Option<&str>) -> Player {
        use saito_render::compose::Size;

        let content = saito_match::testing::exe45_content();
        let mut m = saito_match::pick::live(&content, "exe45", 11, None).unwrap();
        if let Some(stage) = stage {
            m.rounds = vec![saito_match::RoundSettings {
                stage: Some(saito_match::link_stage(&content, "exe45", stage).unwrap()),
                background: None,
            }];
        }
        let mut assets = saito_assets::Bundle::default();
        assets.hud.real_op_bar = Some(Default::default());
        assets.hud.chatbox.tiles.pixels = vec![0; 64];
        let mut menu = saito_assets::TacticsScreen::default();
        menu.window_tiles.pixels = vec![0; 64];
        // A solid arrow in all three animation frames for pixel assertions.
        menu.target_cursor.pixels = vec![1; 3 * 4 * 64];
        menu.distance_cursor.pixels = vec![1; 3 * 4 * 64];
        menu.chip_card_tiles.pixels = vec![1; 64];
        menu.chip_card_map = vec![
            saito_assets::MapEntry { tile: 0, hflip: false, vflip: false, palette: 0 };
            saito_assets::TacticsScreen::CHIP_CARD_COLS * saito_assets::TacticsScreen::CHIP_CARD_ROWS
        ];
        menu.chip_card_palettes = [[0, 0x3DEF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]; 3];
        menu.obj_palette[1] = 0x51AF;
        assets.hud.tactics = Some(menu);
        let mut renderer = Renderer::new(Arc::new(assets));
        renderer.size = Size::new(320, 200);
        renderer.set_enhancements(Enhancements { fill: true, ..Enhancements::NONE }, None);
        let driver = LivePlayer::new(saito_match::Set::of(&content, &m, 11)).with_input_delay(delay);
        Player::with(renderer, None, None, Box::new(driver))
    }

    fn operation_bar(delay: u32) -> Player {
        let mut p = operation_player(delay);
        for _ in 0..600 {
            assert!(p.tick(p.battle().tactics_auto_dismiss_keys(0).unwrap_or(0)));
            if p.battle().round.battle_time > 5 {
                break;
            }
        }
        p.session.battle.sides[0].gauge = 0x4000;
        p.frame();
        assert!(p.takes_pointer());
        p
    }

    fn wait_for_tactics(p: &mut Player, phase: saito_battle::tactics::TacticsPhase) {
        for _ in 0..600 {
            if p.local_tactics().is_some_and(|st| st.phase == phase) {
                p.frame();
                assert!(p.takes_pointer());
                return;
            }
            assert!(p.tick(0));
        }
        panic!("did not reach {phase:?}");
    }

    #[test]
    fn tactics_click_inspects_a_hand_slot_without_playing_it() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;
        for delay in [0, 3] {
            let mut p = operation_player(delay);
            wait_for_tactics(&mut p, TacticsPhase::Target);
            let hand = p.battle().real_op_hud[0].unwrap();
            let event = |kind, x| PointerEvent { kind, button: PointerButton::Primary, x, y: 192.0 };
            for slot in [2, 1, 0] {
                assert!(hand.slots[slot].is_some());
                let x = 80.0 + slot as f32 * 80.0;
                p.point(event(Moved, x));
                assert!(p.pointer_on_target());
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons(), 0);
                p.point(event(Down, x));
                p.point(event(Up, x));
                wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: slot as u8, return_to_target: true });
                assert_eq!(p.battle().real_op_hud[0].unwrap().slots, hand.slots);
            }
            p.point(event(Down, 80.0));
            p.point(event(Up, 80.0));
            wait_for_tactics(&mut p, TacticsPhase::Target);
            assert_eq!(p.battle().real_op_hud[0].unwrap().slots, hand.slots);
        }
    }

    #[test]
    fn tactics_chip_info_jumps_directly_and_clicks_arrows() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;
        use saito_render::tactics::Choice;

        let click = |p: &mut Player, x, y| {
            for kind in [Down, Up] {
                p.point(PointerEvent { kind, button: PointerButton::Primary, x, y });
            }
        };
        let arrow_hit = |p: &mut Player, goal: u8| {
            p.renderer()
                .tactics_targets()
                .iter()
                .find_map(|&(c, r)| (c == Choice::Chip(goal) && r.y < 144).then_some(r))
        };

        for delay in [0, 3] {
            let mut p = operation_player(delay);
            wait_for_tactics(&mut p, TacticsPhase::Target);
            assert_eq!(p.battle().real_op_hud[0].unwrap().cursor, 1);

            // In 320x200 (CENTER origin = (40, 20)), slot `s` card occupies x = 40 + s * 80 .. +80, y = 28..164.
            let card_slots = |p: &mut Player| {
                let frame = p.frame();
                (0..3usize)
                    .filter(|&s| frame.pixels[60 * frame.size.width + 40 + s * 80 + 4] == 0x3DEF)
                    .collect::<Vec<_>>()
            };

            // Click slot 0 directly from Target (while cursor is on center slot 1): every rendered
            // ChipInfo frame must already show slot 0 — never flashing slot 1 first.
            click(&mut p, 80.0, 192.0);
            let mut saw_chip_info = false;
            for _ in 0..40 {
                assert!(p.tick(0));
                if matches!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::ChipInfo { .. })) {
                    saw_chip_info = true;
                    assert_eq!(card_slots(&mut p), [0], "must not flash slot 1 before landing on slot 0");
                }
                if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::ChipInfo { slot: 0, return_to_target: true }) {
                    break;
                }
            }
            assert!(saw_chip_info);
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::ChipInfo { slot: 0, return_to_target: true });
            p.frame();

            // Move to slot 1 via its right arrow so we can test both arrows on slot 1.
            let right_arrow = arrow_hit(&mut p, 1).expect("right arrow on slot 0");
            click(&mut p, (right_arrow.x + right_arrow.w / 2) as f32, (right_arrow.y + right_arrow.h / 2) as f32);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 1, return_to_target: true });
            p.frame();

            // Clicking inside the cartridge card itself (outside the arrows) shows arrow cursor and does not close.
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 160.0, y: 80.0 });
            assert!(!p.pointer_on_target());
            click(&mut p, 160.0, 80.0);
            for _ in 0..8 {
                assert!(p.tick(0));
            }
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::ChipInfo { slot: 1, return_to_target: true });

            // Slot 1 has both left (slot 0) and right (slot 2) card arrows.
            let right_arrow = arrow_hit(&mut p, 2).expect("right arrow on slot 1");
            let left_arrow = arrow_hit(&mut p, 0).expect("left arrow on slot 1");
            assert!(right_arrow.x > left_arrow.x);

            // Click right arrow -> switches to slot 2 immediately on preview and settles on slot 2.
            click(&mut p, (right_arrow.x + right_arrow.w / 2) as f32, (right_arrow.y + right_arrow.h / 2) as f32);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 2, return_to_target: true });
            assert_eq!(card_slots(&mut p), [2]);
            assert!(arrow_hit(&mut p, 1).is_some());
            assert!(arrow_hit(&mut p, 0).is_none());

            // Click left arrow twice -> slot 1 -> slot 0.
            let left = arrow_hit(&mut p, 1).expect("left arrow on slot 2");
            click(&mut p, (left.x + left.w / 2) as f32, (left.y + left.h / 2) as f32);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 1, return_to_target: true });
            let left = arrow_hit(&mut p, 0).expect("left arrow on slot 1");
            click(&mut p, (left.x + left.w / 2) as f32, (left.y + left.h / 2) as f32);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 0, return_to_target: true });
            assert!(arrow_hit(&mut p, 1).is_some());
            assert!(arrow_hit(&mut p, 2).is_none());

            // With middle slot 1 empty, slot 0's right arrow jumps straight to slot 2 and back.
            p.session.battle.real_op_hud[0].as_mut().unwrap().slots[1] = None;
            p.frame();
            let right = arrow_hit(&mut p, 2).expect("right arrow skips empty slot 1");
            click(&mut p, (right.x + right.w / 2) as f32, (right.y + right.h / 2) as f32);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 2, return_to_target: true });
            let left = arrow_hit(&mut p, 0).expect("left arrow skips empty slot 1");
            click(&mut p, (left.x + left.w / 2) as f32, (left.y + left.h / 2) as f32);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 0, return_to_target: true });
        }
    }

    #[test]
    fn tactics_blank_click_closes_chip_info_without_clicking_through() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;
        let click = |p: &mut Player, x, y| {
            for kind in [Down, Up] {
                p.point(PointerEvent { kind, button: PointerButton::Primary, x, y });
            }
        };
        for delay in [0, 3] {
            let mut p = operation_player(delay);
            wait_for_tactics(&mut p, TacticsPhase::Target);
            let hand = p.battle().real_op_hud[0].unwrap();
            for phase in [TacticsPhase::Target, TacticsPhase::Distance] {
                if phase == TacticsPhase::Distance {
                    click(&mut p, 36.0, 81.0);
                    wait_for_tactics(&mut p, phase);
                }
                let return_to_target = phase == TacticsPhase::Target;
                let info = TacticsPhase::ChipInfo { slot: 0, return_to_target };
                click(&mut p, 80.0, 192.0);
                wait_for_tactics(&mut p, info);
                // A click outside the game viewport is ignored.
                click(&mut p, -1.0, 10.0);
                for _ in 0..6 {
                    assert!(p.tick(0));
                    assert_eq!(p.local_tactics().unwrap().phase, info);
                }
                click(&mut p, 313.0, 10.0);
                wait_for_tactics(&mut p, phase);
                // Dismiss immediately on the first frame, over a menu hitbox.
                click(&mut p, 80.0, 192.0);
                wait_for_tactics(&mut p, info);
                click(&mut p, 36.0, if return_to_target { 81.0 } else { 111.0 });
                wait_for_tactics(&mut p, phase);
                for _ in 0..8 {
                    assert!(p.tick(0));
                    assert_eq!(p.local_tactics().unwrap().phase, phase);
                }
                assert_eq!(p.battle().real_op_hud[0].unwrap().slots, hand.slots);
            }
        }
    }

    #[test]
    fn tactics_selects_by_name_or_field_and_confirms_each_distance() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;

        let event = |kind, x, y| PointerEvent { kind, button: PointerButton::Primary, x, y };
        for distance in 1..=5 {
            let mut p = operation_player(if distance % 2 == 0 { 3 } else { 0 });
            wait_for_tactics(&mut p, TacticsPhase::Target);
            let enemy = p.battle().player(1).unwrap();
            let pos = p.battle().objects.get(enemy).pos;
            // In this 320x200 frame the field is centered, the menu is top-left.
            let actor = (160.0 + (pos.x >> 16) as f32, 100.0 + (pos.y >> 16) as f32 - 24.0);
            let (x, y) = if distance % 2 == 0 { actor } else { (36.0, 81.0) };
            p.point(event(Down, x, y));
            assert!(p.pointer_on_target());
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
            p.point(event(Up, x, y));
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            assert_eq!(p.local_tactics().unwrap().pending_target, Some(enemy));

            // Hover the numeral, then tap the panel under it.
            let x = 96.0 - f32::from(distance) * 16.0;
            p.point(event(Moved, x, 92.0));
            assert!(p.pointer_on_target());
            for _ in 0..18 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::A, 0);
            }
            let st = p.local_tactics().unwrap();
            assert_eq!(st.phase, TacticsPhase::Distance);
            assert_eq!(st.distance, distance);
            p.point(event(Down, x, 111.0));
            p.point(event(Up, x, 111.0));
            for _ in 0..30 {
                assert!(p.tick(0));
                if p.battle().tactics.is_none() {
                    break;
                }
            }
            assert!(p.battle().tactics.is_none());
            assert_eq!(p.battle().real_op_tactics[0].distance, distance);
            assert_eq!(p.battle().real_op_tactics[0].target, Some(enemy));
        }
    }

    #[test]
    fn tactics_distance_arrow_jumps_straight_from_one_to_three() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;

        let event = |kind, x| PointerEvent { kind, button: PointerButton::Primary, x, y: 92.0 };
        let arrow = |p: &mut Player| {
            let frame = p.frame();
            let row = &frame.pixels[104 * frame.size.width..];
            (1..=5).filter(|&d| row[96 - 16 * d] == 0x51AF).collect::<Vec<_>>()
        };
        for (delay, keyboard) in [(0, false), (3, true)] {
            let mut p = operation_player(delay);
            wait_for_tactics(&mut p, TacticsPhase::Target);
            assert!(p.tick(keys::A));
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            p.point(event(Moved, 80.0));
            for _ in 0..18 {
                assert!(p.tick(0));
            }
            assert_eq!(arrow(&mut p), [1]);
            p.point(event(Moved, 48.0));
            assert_eq!(arrow(&mut p), [3]);
            for _ in 0..2 {
                assert!(p.tick(0));
                assert_eq!(arrow(&mut p), [3]);
            }
            if keyboard {
                assert!(p.tick(keys::A));
            } else {
                p.point(event(Down, 48.0));
                p.point(event(Up, 48.0));
            }
            for _ in 0..40 {
                if p.local_tactics().is_some_and(|st| st.phase == TacticsPhase::Distance) {
                    assert_eq!(arrow(&mut p), [3]);
                }
                assert!(p.tick(0));
            }
            assert!(p.battle().tactics.is_none());
            assert_eq!(p.battle().real_op_tactics[0].distance, 3);
        }
    }

    #[test]
    fn tactics_click_moves_to_another_target_before_confirming() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;

        let mut p = operation_player_on(3, Some("netbattle-25"));
        wait_for_tactics(&mut p, TacticsPhase::Target);
        let b = p.battle();
        let [first, second] = [6, 7].map(|i| b.field.objects.slots[i].unwrap());
        assert_eq!(b.tactics.as_ref().unwrap().sides[0].targets, [b.player(1).unwrap(), first, second]);
        p.frame();
        for kind in [Down, Up] {
            p.point(PointerEvent { kind, button: PointerButton::Primary, x: 36.0, y: 97.0 });
        }
        wait_for_tactics(&mut p, TacticsPhase::Distance);
        assert_eq!(p.local_tactics().unwrap().pending_target, Some(first));
    }

    #[test]
    fn tactics_target_hover_moves_cursor_from_list_and_field_and_confirms_with_a_or_click() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;
        use saito_render::tactics::Choice;

        let event = |kind, x, y| PointerEvent { kind, button: PointerButton::Primary, x, y };
        let cursor_rows = |p: &mut Player| {
            let frame = p.frame();
            (0..4usize)
                .filter(|&row| frame.pixels[(73 + row * 16 + 4) * frame.size.width + 12] == 0x51AF)
                .collect::<Vec<_>>()
        };

        for (delay, keyboard) in [(0, false), (3, true)] {
            let mut p = operation_player_on(delay, Some("netbattle-25"));
            wait_for_tactics(&mut p, TacticsPhase::Target);
            let b = p.battle();
            let enemy = b.player(1).unwrap();
            let [first, second] = [6, 7].map(|i| b.field.objects.slots[i].unwrap());
            assert_eq!(b.tactics.as_ref().unwrap().sides[0].targets, [enemy, first, second]);
            assert_eq!(cursor_rows(&mut p), [0]);
            // <= 4 targets: no scroll area and wheel scrolling is ignored.
            assert_eq!(p.renderer().tactics_scroll_rect(), None);
            assert!(!p.scroll(36.0, 97.0, -60.0));

            // Hovering row 1 ("巨岩1") previews immediately and settles without confirming.
            p.point(event(Moved, 36.0, 97.0));
            assert!(p.pointer_on_target());
            assert_eq!(cursor_rows(&mut p), [1]);
            for _ in 0..18 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::A, 0);
            }
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);
            assert_eq!(p.local_tactics().unwrap().target_cursor, 1);

            // Holding A continuously from before Target opens while hovering another
            // target must NOT auto-confirm it.
            let mut held_a = operation_player_on(delay, Some("netbattle-25"));
            for _ in 0..600 {
                if held_a.local_tactics().is_some_and(|st| st.phase == TacticsPhase::Target) {
                    held_a.frame();
                    break;
                }
                let hold = if held_a.local_tactics().is_some() { keys::A } else { 0 };
                assert!(held_a.tick(hold));
            }
            held_a.point(event(Moved, 36.0, 97.0));
            for _ in 0..12 {
                assert!(held_a.tick(keys::A));
            }
            assert_eq!(held_a.local_tactics().unwrap().phase, TacticsPhase::Target);

            // Hovering the second boulder directly on the battlefield immediately moves
            // the left list cursor to row 2 without confirming.
            let field_rect = p
                .renderer()
                .tactics_targets()
                .iter()
                .find_map(|&(choice, r)| (choice == Choice::Target(second) && r.x >= 116).then_some(r))
                .expect("second boulder field hitbox");
            let (fx, fy) = ((field_rect.x + field_rect.w / 2) as f32, (field_rect.y + field_rect.h / 2) as f32);
            p.point(event(Moved, fx, fy));
            assert!(p.pointer_on_target());
            assert_eq!(cursor_rows(&mut p), [2]);
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);

            // Confirm either immediately via keyboard A (even mid-delay) or via click.
            if keyboard {
                assert!(p.tick(keys::A));
            } else {
                p.point(event(Down, fx, fy));
                p.point(event(Up, fx, fy));
            }
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            assert_eq!(p.local_tactics().unwrap().pending_target, Some(second));
        }
    }

    #[test]
    fn tactics_target_wheel_and_arrows_page_through_more_than_four_targets() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::kinds::Vars;
        use saito_battle::object::{New, Pool, Vec3};
        use saito_battle::tactics::TacticsPhase;
        use saito_render::tactics::Choice;

        let event = |kind, x, y| PointerEvent { kind, button: PointerButton::Primary, x, y };
        let list_targets = |p: &mut Player| {
            p.renderer()
                .tactics_targets()
                .iter()
                .filter_map(|&(c, r)| match c {
                    Choice::Target(obj) if r.x < 104 => Some(obj),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        for delay in [0, 3] {
            let mut p = operation_player_on(delay, Some("netbattle-25"));
            wait_for_tactics(&mut p, TacticsPhase::Target);
            // Append 3 extra allocated field targets so the list spans 2 pages (6 targets).
            let boulder_kind = p.session.battle.objects.get(p.session.battle.field.objects.slots[6].unwrap()).kind;
            let mut extras = Vec::new();
            for (dx, dy) in [(40, 20), (80, 0), (80, 32)] {
                let obj = p
                    .session
                    .battle
                    .objects
                    .spawn(New {
                        pool: Pool::Actor,
                        kind: boulder_kind,
                        vars: Vars::None,
                        state_size: 0,
                        pos: Vec3::px(dx, dy, 0),
                        params: [0; 4],
                    })
                    .expect("extra target slot");
                extras.push(obj);
            }
            p.session.battle.tactics.as_mut().unwrap().sides[0].targets.extend_from_slice(&extras);
            let targets = p.local_tactics().unwrap().targets.clone();
            assert_eq!(targets.len(), 6);
            p.frame();

            assert!(p.renderer().tactics_scroll_rect().is_some());
            assert_eq!(list_targets(&mut p), targets[0..4]);

            // Wheel outside the left Tactics menu (over the battlefield) is ignored.
            assert!(!p.scroll(220.0, 97.0, -60.0));
            assert_eq!(list_targets(&mut p), targets[0..4]);

            // Hover row 1 on page 0, then accumulate small trackpad wheel deltas to turn to page 1.
            p.point(event(Moved, 36.0, 97.0));
            assert!(p.scroll(36.0, 97.0, -15.0));
            assert!(p.scroll(36.0, 97.0, -15.0));
            p.frame();
            assert_eq!(list_targets(&mut p), targets[0..4]);
            assert!(p.scroll(36.0, 97.0, -15.0));
            // A stale 1px mouse move arriving before `frame()` refreshes hitboxes
            // must not undo the pending page turn.
            p.point(event(Moved, 37.0, 97.0));
            p.frame();
            // Immediately previews page 1 rows (`targets[4..6]`) and settles via RIGHT without confirming.
            assert_eq!(list_targets(&mut p), targets[4..6]);
            for _ in 0..18 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::A, 0);
            }
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);
            assert_eq!(p.local_tactics().unwrap().target_cursor, 4);

            // Hovering the up scroll arrow shows a hand cursor without paging; clicking it pages back to 0.
            let prev_arrow = p
                .renderer()
                .tactics_targets()
                .iter()
                .find_map(|&(c, r)| (c == Choice::TargetPage(-1)).then_some(r))
                .expect("prev page arrow hitbox");
            let (ax, ay) = ((prev_arrow.x + prev_arrow.w / 2) as f32, (prev_arrow.y + prev_arrow.h / 2) as f32);
            p.point(event(Moved, ax, ay));
            assert!(p.pointer_on_target());
            p.frame();
            assert_eq!(list_targets(&mut p), targets[4..6]);
            p.point(event(Down, ax, ay));
            p.point(event(Up, ax, ay));
            p.frame();
            assert_eq!(list_targets(&mut p), targets[0..4]);
            for _ in 0..18 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::A, 0);
            }
            assert_eq!(p.local_tactics().unwrap().target_cursor, 0);

            // Hovering a battlefield target on page 1 previews page 1 and steps there cleanly.
            let page2_target = targets[5];
            let field_rect = p
                .renderer()
                .tactics_targets()
                .iter()
                .find_map(|&(c, r)| (c == Choice::Target(page2_target) && r.x >= 116).then_some(r))
                .expect("page 2 battlefield hitbox");
            let (fx, fy) = ((field_rect.x + field_rect.w / 2) as f32, (field_rect.y + field_rect.h / 2) as f32);
            p.point(event(Moved, fx, fy));
            p.frame();
            assert_eq!(list_targets(&mut p), targets[4..6]);
            for _ in 0..24 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::A, 0);
            }
            assert_eq!(p.local_tactics().unwrap().target_cursor, 5);

            // Wheel back to page 0, then wheel to page 1 and click in place over row 1 (`targets[5]`) to confirm.
            assert!(p.scroll(36.0, 97.0, 60.0));
            p.frame();
            assert_eq!(list_targets(&mut p), targets[0..4]);
            assert!(p.scroll(36.0, 97.0, -60.0));
            p.frame();
            assert_eq!(list_targets(&mut p), targets[4..6]);
            p.point(event(Down, 36.0, 97.0));
            p.point(event(Up, 36.0, 97.0));
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            assert_eq!(p.local_tactics().unwrap().pending_target, Some(page2_target));
        }
    }

    #[test]
    fn tactics_cancels_slides_and_retargets_a_delayed_hover_before_confirming() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;

        let mut p = operation_player(3);
        wait_for_tactics(&mut p, TacticsPhase::Target);
        let event = |kind, x, y| PointerEvent { kind, button: PointerButton::Primary, x, y };
        p.point(event(Down, 40.0, 81.0));
        p.point(event(Moved, 40.0, 100.0));
        p.point(event(Up, 40.0, 81.0));
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), 0);
        p.point(event(Down, 40.0, 81.0));
        p.point(event(Up, 40.0, 81.0));
        wait_for_tactics(&mut p, TacticsPhase::Distance);
        p.point(event(Moved, 96.0, 110.0));
        assert!(!p.pointer_on_target());
        p.point(event(Moved, 16.0, 100.0));
        assert!(p.tick(0));
        assert!(p.tick(0));
        p.point(event(Down, 80.0, 110.0));
        p.point(event(Up, 80.0, 110.0));
        p.point(event(Moved, 32.0, 100.0));
        for _ in 0..40 {
            assert!(p.tick(0));
        }
        assert!(p.battle().tactics.is_none());
        assert_eq!(p.battle().real_op_tactics[0].distance, 1);
    }

    #[test]
    fn tactics_blank_click_right_click_and_system_back() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::TacticsPhase;

        let click = |p: &mut Player, x, y| {
            for kind in [Down, Up] {
                p.point(PointerEvent { kind, button: PointerButton::Primary, x, y });
            }
        };
        let right_click = |p: &mut Player, x, y| {
            p.point(PointerEvent { kind: Down, button: PointerButton::Secondary, x, y });
            p.point(PointerEvent { kind: Up, button: PointerButton::Secondary, x, y });
        };
        let wait_battle = |p: &mut Player| {
            for _ in 0..80 {
                if p.battle().tactics.is_none() {
                    return;
                }
                assert!(p.tick(0));
            }
            panic!("tactics did not close back to battle");
        };

        for delay in [0, 3] {
            // 1. Opening chained Target (`mask == 3`): B is refused by BR4J, so blank clicks,
            //    non-chip right-clicks, and system back stay silent/unhandled.
            let mut p = operation_player(delay);
            wait_for_tactics(&mut p, TacticsPhase::Target);
            assert_eq!(p.local_tactics().unwrap().mask, 3);
            assert_eq!(p.tactics_back_state(), TacticsBack::Unhandled);
            assert!(!p.press_tactics_back());

            // Hovering empty battlefield shows arrow cursor, not hand.
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 300.0, y: 20.0 });
            assert!(!p.pointer_on_target());
            click(&mut p, 300.0, 20.0);
            right_click(&mut p, 300.0, 20.0);
            for _ in 0..10 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::B, 0);
            }
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);

            // Right-clicking a bottom chip slot still inspects it, and right-clicking closes it.
            right_click(&mut p, 80.0, 192.0);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 0, return_to_target: true });
            assert_eq!(p.tactics_back_state(), TacticsBack::Back);
            right_click(&mut p, 300.0, 20.0);
            wait_for_tactics(&mut p, TacticsPhase::Target);

            // Confirm Target -> chained Distance (`mask == 3`).
            click(&mut p, 36.0, 81.0);
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            assert_eq!(p.tactics_back_state(), TacticsBack::Back);

            // Blank click inside the left Tactics panel, or dragging across the panel border, must NOT go back.
            click(&mut p, 28.0, 46.0);
            click(&mut p, 108.0, 130.0);
            click(&mut p, -1.0, 10.0);
            p.point(PointerEvent { kind: Down, button: PointerButton::Primary, x: 40.0, y: 40.0 });
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 300.0, y: 40.0 });
            p.point(PointerEvent { kind: Up, button: PointerButton::Primary, x: 300.0, y: 40.0 });
            p.point(PointerEvent { kind: Down, button: PointerButton::Primary, x: 300.0, y: 40.0 });
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 40.0, y: 40.0 });
            p.point(PointerEvent { kind: Up, button: PointerButton::Primary, x: 40.0, y: 40.0 });
            for _ in 0..10 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::B, 0);
            }
            assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Distance);

            // Blank click outside the Tactics panel returns to Target.
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 300.0, y: 20.0 });
            assert!(!p.pointer_on_target());
            click(&mut p, 300.0, 20.0);
            // Mid-closing animation absorbs stray system-back taps (`Busy`).
            for _ in 0..10 {
                assert!(p.tick(0));
                if matches!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::Closing { .. })) {
                    assert_eq!(p.tactics_back_state(), TacticsBack::Busy);
                    assert!(!p.press_tactics_back());
                    break;
                }
            }
            wait_for_tactics(&mut p, TacticsPhase::Target);

            // Re-enter Distance, verify right-click over the menu panel returns to Target.
            click(&mut p, 36.0, 81.0);
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            right_click(&mut p, 40.0, 100.0);
            wait_for_tactics(&mut p, TacticsPhase::Target);

            // Re-enter Distance, inspect a chip, then use Android system back twice:
            // ChipInfo -> Distance -> Target.
            click(&mut p, 36.0, 81.0);
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            click(&mut p, 80.0, 192.0);
            wait_for_tactics(&mut p, TacticsPhase::ChipInfo { slot: 0, return_to_target: false });
            assert!(p.press_tactics_back());
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            assert!(p.press_tactics_back());
            wait_for_tactics(&mut p, TacticsPhase::Target);

            // Finish opening Tactics to enter live Real Operation battle (past the BATTLE START banner).
            click(&mut p, 36.0, 81.0);
            wait_for_tactics(&mut p, TacticsPhase::Distance);
            click(&mut p, 48.0, 100.0);
            wait_battle(&mut p);
            for _ in 0..300 {
                if p.battle().round.battle_time > 5 {
                    break;
                }
                assert!(p.tick(0));
            }
            assert!(p.battle().round.battle_time > 5);
            assert_eq!(p.tactics_back_state(), TacticsBack::Unhandled);

            // 2. Mid-battle standalone Target (`mask == 2`, opened with UP):
            //    blank click outside panel, right-click, and system back all cancel back to battle.
            for mode in 0..3 {
                assert!(p.tick(keys::UP));
                wait_for_tactics(&mut p, TacticsPhase::Target);
                assert_eq!(p.local_tactics().unwrap().mask, 2);
                assert_eq!(p.tactics_back_state(), TacticsBack::Back);
                // Dead space inside the left panel (below the last target row) must not cancel.
                click(&mut p, 40.0, 124.0);
                for _ in 0..8 {
                    assert!(p.tick(0));
                }
                assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);
                match mode {
                    0 => click(&mut p, 300.0, 20.0),
                    1 => right_click(&mut p, 40.0, 81.0),
                    _ => assert!(p.press_tactics_back()),
                }
                wait_battle(&mut p);
                for _ in 0..5 {
                    assert!(p.tick(0));
                }
            }

            // 3. Mid-battle standalone Distance (`mask == 1`, opened with DOWN):
            //    cancelling restores the snapshot distance, even while DOWN stays held.
            let before_dist = p.battle().real_op_tactics[0].distance;
            for mode in 0..3 {
                assert!(p.tick(keys::DOWN));
                wait_for_tactics(&mut p, TacticsPhase::Distance);
                assert_eq!(p.local_tactics().unwrap().mask, 1);
                // Hover another distance before cancelling to verify preview is overridden.
                p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 80.0, y: 100.0 });
                assert!(p.tick(0));
                match mode {
                    0 => {
                        click(&mut p, 300.0, 20.0);
                        wait_battle(&mut p);
                    }
                    1 => {
                        assert!(p.press_tactics_back());
                        wait_battle(&mut p);
                    }
                    _ => {
                        // Holding DOWN while triggering right-click or system back must not discard Back.
                        right_click(&mut p, 40.0, 100.0);
                        for _ in 0..80 {
                            if p.battle().tactics.is_none() {
                                break;
                            }
                            assert!(p.tick(keys::DOWN));
                        }
                        assert!(p.battle().tactics.is_none());
                    }
                }
                assert_eq!(p.battle().real_op_tactics[0].distance, before_dist);
                for _ in 0..5 {
                    assert!(p.tick(0));
                }
            }
        }
    }

    #[test]
    fn tactics_system_back_handles_opponent_prompt_and_host_run_key() {
        use saito_battle::tactics::{TacticsPhase, TacticsScreenState};

        // Matches with `HostKeys::run` silence L (no run message) in both Target and Distance.
        let mut p = operation_player(0);
        wait_for_tactics(&mut p, TacticsPhase::Target);
        assert!(p.battle().setup.host_keys.run);
        assert!(p.tick(keys::L));
        assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);

        // When `host_keys.run` is off (console recording), L opens RunMessage and system back dismisses it.
        p.session.battle.setup.host_keys.run = false;
        assert!(p.tick(0));
        assert!(p.tick(keys::L));
        for _ in 0..10 {
            if matches!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::RunMessage { .. })) {
                break;
            }
            assert!(p.tick(0));
        }
        assert!(matches!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::RunMessage { return_to_target: true })));
        assert_eq!(p.tactics_back_state(), TacticsBack::Back);
        for _ in 0..4 {
            if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::Target) {
                break;
            }
            assert!(p.press_tactics_back());
            for _ in 0..10 {
                assert!(p.tick(0));
                if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::Target) {
                    break;
                }
            }
        }
        assert_eq!(p.local_tactics().unwrap().phase, TacticsPhase::Target);

        // OpponentPrompt: system back selects No (PromptClosing -> Waiting) and exits when opponent finishes.
        let mut p = operation_bar(0);
        p.session.battle.tactics = Some(TacticsScreenState::open(&p.session.battle, 0b1100));
        p.session.battle.fight.state = saito_battle::battle::fight::TACTICS;
        assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::PromptOpening));
        for _ in 0..saito_battle::tactics::PROMPT_ANIM_TICKS {
            assert!(p.tick(0));
        }
        assert!(matches!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::OpponentPrompt { .. })));
        assert_eq!(p.tactics_back_state(), TacticsBack::Back);
        assert!(p.press_tactics_back());
        assert!(p.tick(0));
        assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::PromptClosing { to_target: false }));
        assert_eq!(p.tactics_back_state(), TacticsBack::Unhandled);
        for _ in 0..saito_battle::tactics::PROMPT_ANIM_TICKS {
            assert!(p.tick(0));
        }
        assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::Waiting));
        assert_eq!(p.tactics_back_state(), TacticsBack::Unhandled);
    }

    #[test]
    fn tactics_opponent_prompt_hover_click_and_cancel() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_battle::tactics::{TacticsPhase, TacticsScreenState};
        use saito_render::tactics::Choice;

        let click = |p: &mut Player, x, y| {
            for kind in [Down, Up] {
                p.point(PointerEvent { kind, button: PointerButton::Primary, x, y });
            }
        };
        let right_click = |p: &mut Player, x, y| {
            p.point(PointerEvent { kind: Down, button: PointerButton::Secondary, x, y });
            p.point(PointerEvent { kind: Up, button: PointerButton::Secondary, x, y });
        };
        let open_prompt = |delay| {
            let mut p = operation_bar(delay);
            p.session.battle.tactics = Some(TacticsScreenState::open(&p.session.battle, 0b1100));
            p.session.battle.fight.state = saito_battle::battle::fight::TACTICS;
            for _ in 0..saito_battle::tactics::PROMPT_ANIM_TICKS {
                assert!(p.tick(0));
            }
            p.frame();
            assert!(p.takes_pointer());
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::OpponentPrompt { choice: 0 }));
            p
        };
        let hit_center = |p: &mut Player, choice: Choice| {
            let rect = p
                .renderer()
                .tactics_targets()
                .iter()
                .find_map(|&(c, r)| (c == choice).then_some(r))
                .expect("prompt option hitbox");
            ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32)
        };
        // In 320x200 (CENTER origin = (40, 20)), Yes cursor is at (95, 156) and No cursor is at (171, 156).
        let cursor_choices = |p: &mut Player| {
            let frame = p.frame();
            [(0u8, 95usize), (1u8, 171usize)]
                .into_iter()
                .filter_map(|(choice, x)| (frame.pixels[160 * frame.size.width + x + 4] == 0x51AF).then_some(choice))
                .collect::<Vec<_>>()
        };

        for delay in [0, 3] {
            // 1. Hover previews immediately, settles without confirming, and clicking Yes opens chained Target.
            let mut p = open_prompt(delay);
            let (yes_x, yes_y) = hit_center(&mut p, Choice::OpponentPrompt(0));
            let (no_x, no_y) = hit_center(&mut p, Choice::OpponentPrompt(1));
            assert_eq!(cursor_choices(&mut p), [0]);

            // Hovering No previews immediately and steps underlying choice to 1 without confirming.
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: no_x, y: no_y });
            assert!(p.pointer_on_target());
            assert_eq!(cursor_choices(&mut p), [1]);
            for _ in 0..16 {
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons() & keys::A, 0);
            }
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::OpponentPrompt { choice: 1 }));

            // Dead space inside the chatbox (portrait / prompt question) shows arrow cursor and does not cancel.
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 120.0, y: 130.0 });
            assert!(!p.pointer_on_target());
            click(&mut p, 120.0, 130.0);
            for _ in 0..10 {
                assert!(p.tick(0));
            }
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::OpponentPrompt { choice: 1 }));

            // Clicking Yes from choice == 1 steps left and confirms -> chained Target (mask == 3).
            click(&mut p, yes_x, yes_y);
            wait_for_tactics(&mut p, TacticsPhase::Target);
            assert_eq!(p.local_tactics().unwrap().mask, 3);

            // 2. Clicking No directly from choice == 0 steps right and confirms -> Waiting.
            let mut p = open_prompt(delay);
            let (no_x, no_y) = hit_center(&mut p, Choice::OpponentPrompt(1));
            click(&mut p, no_x, no_y);
            for _ in 0..24 {
                if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::Waiting) {
                    break;
                }
                assert!(p.tick(0));
            }
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::Waiting));

            // 3. Hovering No + fresh keyboard A confirms No -> Waiting (even before cursor catches up).
            let mut p = open_prompt(delay);
            let (no_x, no_y) = hit_center(&mut p, Choice::OpponentPrompt(1));
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: no_x, y: no_y });
            assert!(p.tick(keys::A));
            for _ in 0..24 {
                if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::Waiting) {
                    break;
                }
                assert!(p.tick(0));
            }
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::Waiting));

            // 4. Blank click outside the chatbox (above y = cy + 96 = 116) cancels -> Waiting.
            let mut p = open_prompt(delay);
            p.point(PointerEvent { kind: Moved, button: PointerButton::Primary, x: 160.0, y: 50.0 });
            assert!(!p.pointer_on_target());
            click(&mut p, 160.0, 50.0);
            for _ in 0..16 {
                if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::Waiting) {
                    break;
                }
                assert!(p.tick(0));
            }
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::Waiting));

            // 5. Right-click inside the chatbox cancels -> Waiting.
            let mut p = open_prompt(delay);
            right_click(&mut p, 120.0, 130.0);
            for _ in 0..16 {
                if p.local_tactics().is_some_and(|s| s.phase == TacticsPhase::Waiting) {
                    break;
                }
                assert!(p.tick(0));
            }
            assert_eq!(p.local_tactics().map(|s| s.phase), Some(TacticsPhase::Waiting));
        }
    }

    #[test]
    fn operation_bar_hover_moves_once_without_playing_a_chip() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};

        let mut p = operation_bar(0);
        let event = |kind, x| PointerEvent { kind, button: PointerButton::Primary, x, y: 192.0 };
        let before = p.battle().real_op_hud[0].unwrap();
        assert_eq!(before.cursor, 1);
        for (x, slot) in [(40.0, 0), (200.0, 2), (199.9, 1)] {
            p.point(event(Moved, x));
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), keys::LEFT);
            let hand = p.battle().real_op_hud[0].unwrap();
            assert_eq!(hand.cursor, slot);
            assert_eq!(hand.deck_remaining, before.deck_remaining);
            assert!(p.pointer_on_target());
            p.point(event(Moved, x + 0.01));
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
        }
        // Leave before the next tick, or use the keyboard instead.
        p.point(event(Moved, 120.0));
        p.point(event(Moved, 280.0));
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), 0);
        p.point(event(Moved, 120.0));
        assert!(p.tick(keys::LEFT));
        assert_eq!(p.last_effective_buttons(), keys::LEFT);
        for _ in 0..3 {
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
        }
        assert_eq!(p.battle().real_op_hud[0].unwrap().cursor, 0);
    }

    #[test]
    fn operation_bar_ignores_empty_slots_and_keeps_clicks_on_their_target() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};

        let mut p = operation_bar(0);
        let event = |kind, x| PointerEvent { kind, button: PointerButton::Primary, x, y: 192.0 };
        p.session.battle.real_op_hud[0].as_mut().unwrap().slots[1] = None;
        p.point(event(Moved, 160.0));
        assert!(!p.pointer_on_target());
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), 0);

        p.point(event(Moved, 240.0));
        p.point(event(Down, 240.0));
        p.point(event(Up, 240.0));
        p.point(event(Moved, 80.0));
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), keys::RIGHT | keys::A);
        assert_eq!(p.battle().real_op_hud[0].unwrap().cursor, 2);
    }

    #[test]
    fn operation_bar_tracks_fast_hover_and_clicks_during_input_delay() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};

        let mut p = operation_bar(3);
        let event = |kind, x| PointerEvent { kind, button: PointerButton::Primary, x, y: 192.0 };
        let before = p.battle().real_op_hud[0].unwrap();
        p.point(event(Moved, 240.0));
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), keys::RIGHT);
        assert!(p.takes_pointer());
        p.point(event(Moved, 160.0));
        p.point(event(Moved, 80.0));
        for _ in 0..3 {
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
        }
        assert_eq!(p.battle().real_op_hud[0].unwrap().cursor, 2);
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), keys::RIGHT);
        p.point(event(Down, 80.0));
        assert!(p.tick(0));
        p.point(event(Up, 80.0));
        for _ in 0..2 {
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
        }
        assert_eq!(p.battle().real_op_hud[0].unwrap().cursor, 0);
        assert!(p.tick(0));
        assert_eq!(p.last_effective_buttons(), keys::A);
        for _ in 0..3 {
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
        }
        let after = p.battle().real_op_hud[0].unwrap();
        assert_eq!(after.cursor, 0);
        assert_eq!(after.deck_remaining, before.deck_remaining - 1);
    }

    #[test]
    fn operation_bar_clicks_use_one_button_pulse_and_respect_input_delay() {
        use crate::pointer::{PointerButton, PointerEvent, PointerKind::*};
        use saito_render::Consoles;

        for (slot, delay) in [(0u8, 0), (1, 0), (2, 3)] {
            let mut p = operation_bar(delay);
            let x = 80.0 + f32::from(slot) * 80.0;
            let event = |kind, x| PointerEvent { kind, button: PointerButton::Primary, x, y: 192.0 };
            let before = p.battle().real_op_hud[0].unwrap();
            p.point(PointerEvent { button: PointerButton::Secondary, ..event(Down, x) });
            p.point(PointerEvent { button: PointerButton::Secondary, ..event(Up, x) });
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
            p.point(event(Down, x));
            p.point(event(Moved, 39.0));
            assert!(!p.pointer_on_target());
            p.point(event(Up, x));
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
            p.point(event(Down, x));
            p.point(event(Up, x));
            assert!(p.tick(0));
            let direction = match (slot + 3 - before.cursor) % 3 { 0 => 0, 1 => keys::RIGHT, _ => keys::LEFT };
            assert_eq!(p.last_effective_buttons(), direction | keys::A);
            for _ in 0..delay {
                p.point(event(Down, 80.0));
                p.point(event(Up, 80.0));
                assert!(p.tick(0));
                assert_eq!(p.last_effective_buttons(), 0);
            }
            let after = p.battle().real_op_hud[0].unwrap();
            assert_eq!(after.cursor, slot);
            assert_eq!(after.deck_remaining, before.deck_remaining - 1);
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
            p.point(event(Down, x));
            p.point(event(Up, x));
            assert!(p.set_held(true));
            assert!(!p.takes_pointer());
            assert!(p.set_held(false));
            assert!(p.tick(0));
            assert_eq!(p.last_effective_buttons(), 0);
            p.renderer.consoles = Consoles::Both;
            p.frame();
            assert!(!p.takes_pointer());
            p.renderer.consoles = Consoles::One;
            p.session.battle.real_op_hud[0].as_mut().unwrap().shuffling = true;
            p.frame();
            assert!(!p.takes_pointer());
        }
    }

    /// A player's time, at the original's rate: `ticks` of them.
    fn time(ticks: f64) -> Duration {
        Duration::from_secs_f64(ticks / FRAME_RATE)
    }

    /// The clock is the player's: it runs the ticks due for the time that
    /// passed at the speed set, keeps the part of a tick left over, and
    /// doesn't catch up after a stall. Paused it runs none, and a tick
    /// asked for outright still runs.
    #[test]
    fn the_player_keeps_the_clock() {
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, live());
        assert_eq!(p.advance(time(10.5), 0), 10);
        assert_eq!(p.advance(time(0.6), 0), 1, "the half tick left over counts");
        assert_eq!(p.ticks(), 11);
        assert_eq!(p.advance(Duration::from_secs(5), 0), 15, "a quarter of a second at most (14.9 ticks, and the 0.1 left over)");
        assert!(p.faster() && p.speed() == 2.0);
        assert_eq!(p.advance(time(10.2), 0), 20);
        assert!(p.slower() && p.slower() && p.speed() == 0.5);
        assert_eq!(p.advance(time(10.2), 0), 5);
        assert!(p.faster());
        let ticks = p.ticks();
        assert!(p.set_paused(true) && p.paused());
        assert_eq!((p.advance(time(30.0), 0), p.ticks()), (0, ticks));
        assert!(p.tick(0), "a frame's step while paused");
        assert_eq!(p.ticks(), ticks + 1);
        assert!(p.set_paused(false));
        assert_eq!(p.advance(time(3.1), 0), 3, "nothing owed from the pause");
        // Starting over, and going on with another driver.
        assert!(p.restart());
        assert_eq!((p.ticks(), p.position().as_str()), (0, "live round 1 tick 0"));
        p.advance(time(4.1), 0);
        p.play(live());
        assert_eq!((p.ticks(), p.stopped(), p.finished(), p.result()), (0, None, false, None));
    }

    /// START is the host's where the game's pause was: on the custom screen
    /// it takes the cursor to OK as it did and nothing is said; in the fight
    /// the battle runs on unpaused and the player says who pressed it, once
    /// a press, until the host takes it. The host holds the ticks itself;
    /// starting over forgets a request nobody took.
    #[test]
    fn start_in_the_fight_is_the_hosts_to_answer() {
        use saito_battle::battle::{fight, mode};
        use saito_battle::input::keys;
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, live());
        let fighting = |p: &Player| p.battle().round.mode == mode::FIGHTING && p.battle().fight.state == fight::FIGHTING;
        // Through the custom screen by keys, as a player presses them (through their layer): a chip, START to OK,
        // A.
        let mut starts = 0;
        for tick in 0..3000u32 {
            if fighting(&p) {
                break;
            }
            let buttons = bot_keys(&p, tick);
            starts += (buttons & keys::START != 0) as u32;
            assert!(p.tick(buttons));
        }
        assert!(fighting(&p) && starts > 0, "the fight runs, after {starts} START presses on the custom screen");
        assert_eq!(p.take_pause_requests(), [false; 2]);
        // In the fight: held three ticks, one press.
        for _ in 0..3 {
            assert!(p.tick(keys::START));
            assert!(fighting(&p) && !p.battle().paused);
        }
        assert!(p.tick(0));
        assert_eq!(p.take_pause_requests(), [true, false]);
        assert_eq!(p.take_pause_requests(), [false; 2], "taken once");
        // The host's own pause: no tick runs while it holds them.
        assert!(p.set_paused(true));
        let ticks = p.ticks();
        assert_eq!((p.advance(time(30.0), keys::START), p.ticks()), (0, ticks));
        assert_eq!(p.take_pause_requests(), [false; 2]);
        assert!(p.set_paused(false));
        assert_eq!(p.advance(time(1.1), keys::START), 1);
        assert_eq!(p.session().pause_requests, [true, false]);
        assert!(p.restart());
        assert_eq!(p.take_pause_requests(), [false; 2]);
    }

    /// The opponent's two choices are the player's to read and change
    /// while a live set runs; a battle that plays no opponent has none.
    #[test]
    fn the_opponent_is_changed_through_the_player() {
        use crate::driver::{InFight, OnCustomScreen, Opponent};
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, live());
        assert_eq!(p.opponent(), Some(Opponent::default()));
        p.advance(time(20.2), 0);
        let wanted = Opponent { in_fight: InFight::AttacksAtRandom, on_custom_screen: OnCustomScreen::PicksNothing };
        assert!(p.set_opponent(wanted));
        assert_eq!(p.opponent(), Some(wanted));
        // (It stays through starting over.)
        assert!(p.restart());
        assert_eq!(p.opponent(), Some(wanted));
        let mut other = Player::with(Renderer::new(graphics.clone()), None, None, Box::new(RealTime(live())));
        assert_eq!(other.opponent(), None);
        assert!(!other.set_opponent(wanted));
    }

    /// Recording sessions must reject mid-session opponent switches that modify
    /// simulation behavior outside button inputs (such as EXE4.5 frozen StandsStill).
    #[test]
    fn recording_player_rejects_unrecordable_opponent_switch() {
        use crate::driver::{InFight, LivePlayer, Opponent};
        use crate::replay::{Info, MatchKind, Recorder};
        let content = saito_match::testing::exe45_content();
        let mut m = saito_match::pick::live(&content, "exe45", 11, None).unwrap();
        m.rounds = vec![saito_match::RoundSettings {
            stage: Some(saito_match::link_battle_stages(&content, "exe45")[0]),
            background: None,
        }];
        let dodges = Opponent { in_fight: InFight::Dodges, ..Default::default() };
        let driver = LivePlayer::against(saito_match::Set::of(&content, &m, 11), dodges, 11);
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics), None, None, Box::new(driver));
        let rec = Recorder::new(Box::new(Vec::<u8>::new()), &content, &m, &Info::of(MatchKind::Offline, 0)).unwrap();
        p.record(rec).unwrap();
        assert!(!p.set_opponent(Opponent { in_fight: InFight::StandsStill, ..dodges }));
        assert!(!p.set_opponent(Opponent { in_fight: InFight::AbdInspect, ..dodges }));
        assert_eq!(p.opponent(), Some(dodges));
        let moves = Opponent { in_fight: InFight::MovesAround, ..dodges };
        assert!(p.set_opponent(moves));
        assert_eq!(p.opponent(), Some(moves));
    }

    /// On a display with frames to spare (120 a second), a late frame's two
    /// ticks are spread over it and the next: no frame runs two, and the
    /// clock loses nothing. On a display without (50 a second), a frame
    /// runs what it owes.
    #[test]
    fn a_late_frame_on_a_fast_display_spreads_its_ticks() {
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, live());
        let frame = Duration::from_secs_f64(1.0 / 120.0);
        let mut elapsed = Duration::ZERO;
        for i in 0..240 {
            // Every 40th frame comes two frames late (25 ms).
            let e = if i % 40 == 39 { frame * 3 } else { frame };
            elapsed += e;
            assert!(p.advance(e, 0) <= 1, "frame {i}");
        }
        // One five frames late (42 ms, two and a half ticks) runs two at most.
        elapsed += frame * 5;
        assert!(p.advance(frame * 5, 0) <= 2);
        let clock = elapsed.as_secs_f64() * FRAME_RATE;
        assert!((clock - p.ticks() as f64).abs() < 2.0, "{} ticks for {clock:.2}", p.ticks());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, live());
        let frame = Duration::from_secs_f64(1.0 / 50.0);
        let ran: Vec<u32> = (0..100).map(|i| p.advance(if i % 20 == 19 { frame * 2 } else { frame }, 0)).collect();
        assert!(ran.contains(&2), "{ran:?}");
    }

    /// The picture is the battle's, 240x160, and goes into a buffer of any
    /// size with nothing written over it: paused or not, the buffer is the
    /// frame scaled up, and what a host might say is values.
    #[test]
    fn the_player_gives_the_picture_alone() {
        use saito_render::compose::{HEIGHT, WIDTH};
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, live());
        for _ in 0..3 {
            p.advance(time(10.2), 0);
        }
        let frame = p.frame();
        assert_eq!(frame.pixels.len(), WIDTH * HEIGHT);
        let (w, h) = (WIDTH * 2 + 7, HEIGHT * 2 + 3);
        let mut running = vec![0u32; w * h];
        p.present(&mut running, w, h);
        let mut plain = vec![0u32; w * h];
        saito_render::present::present(&frame, None, &mut plain, w, h);
        assert_eq!(running, plain, "the frame, and nothing over it");
        p.set_paused(true);
        let mut paused = vec![0u32; w * h];
        p.present(&mut paused, w, h);
        assert_eq!(paused, running, "a pause writes nothing on the picture");
        assert_eq!((p.paused(), p.position().as_str(), p.speed(), p.stopped(), p.net_status()), (true, "live round 1 tick 30", 1.0, None, None));
    }

    /// A driver that runs in real time with another player (netplay's): it
    /// advances a tick a frame and says so.
    struct RealTime(Box<dyn Driver>);

    impl Driver for RealTime {
        fn start(&mut self) -> Battle {
            self.0.start()
        }
        fn next(&mut self, b: &Battle, input: PlayerTick) -> Option<Step> {
            self.0.next(b, input)
        }
        fn layers(&self) -> [Option<&saito_battle::custom::Layer>; 2] {
            self.0.layers()
        }
        fn follow(&mut self, b: &Battle) {
            self.0.follow(b);
        }
        fn position(&self) -> String {
            self.0.position()
        }
        fn net_status(&self) -> Option<NetStatus> {
            Some(NetStatus { ping_ms: Some(3.0), ..NetStatus::default() })
        }
        fn result(&self) -> Option<BattleResult> {
            Some(BattleResult::Won)
        }
        fn real_time(&self) -> bool {
            true
        }
    }

    /// In real time the player refuses a pause, another speed and starting
    /// over, and goes on at the original's rate; the connection's figures
    /// and the result the driver knows are the player's to give.
    #[test]
    fn a_real_time_battle_is_not_paused_or_restarted() {
        let graphics = Arc::new(saito_assets::Bundle::default());
        let mut p = Player::with(Renderer::new(graphics.clone()), None, None, Box::new(RealTime(live())));
        assert!(p.real_time());
        assert!(!p.set_paused(true) && !p.faster() && !p.slower() && !p.restart());
        assert_eq!((p.paused(), p.speed()), (false, 1.0));
        assert_eq!(p.advance(time(5.1), 0), 5);
        assert_eq!(p.net_status().and_then(|n| n.ping_ms), Some(3.0));
        assert_eq!((p.result(), p.stopped()), (Some(BattleResult::Won), None));
    }

    /// Graphics whose panels are one solid tile of `color`, as a language's
    /// graphics.
    fn graphics_of(color: u16) -> Graphics {
        crate::testing::graphics(&saito_battle::content::testing::content(), color)
    }

    /// The language changes mid-battle without a reset: a player shown in
    /// one language's graphics and then another's draws the first's frames
    /// up to the change and, from it on, exactly the frames of a player
    /// shown in the other from the start (what the renderer follows over
    /// time carries across). The battle itself is the same in all three.
    #[test]
    fn the_language_changes_mid_battle() {
        let (red, green) = (graphics_of(0x001F), graphics_of(0x03E0));
        let player = |g: &Graphics| Player::with(g.renderer(Enhancements::NONE, None), None, None, live());
        let (mut first, mut second, mut swapped) = (player(&red), player(&green), player(&red));
        let mut differed = 0;
        for tick in 1..=240u32 {
            if tick == 150 {
                swapped.set_language(&green);
            }
            for p in [&mut first, &mut second, &mut swapped] {
                assert!(p.tick(0));
            }
            let (a, b, s) = (first.frame(), second.frame(), swapped.frame());
            differed += (a.pixels != b.pixels) as u32;
            let same = if tick < 150 { &a } else { &b };
            assert!(s.pixels == same.pixels && s.depth == same.depth, "tick {tick}");
            assert_eq!(swapped.battle().digest(), first.battle().digest(), "tick {tick}: the battle doesn't know its language");
        }
        assert!(differed > 100, "the two graphics draw alike ({differed} frames differ)");
        assert_eq!((swapped.ticks(), swapped.position()), (first.ticks(), first.position()));
    }

    /// The sound comes as samples, a frame of them a tick, for the host to
    /// take: taking them empties what the player kept; a player without
    /// audio gives none.
    #[test]
    fn the_player_gives_the_sound_as_samples() {
        use m4a::bank::{MixerConfig, PlayerConfig};
        let graphics = Arc::new(saito_assets::Bundle::default());
        // A sound bank with EXE6's players and no songs: a silent frame a tick.
        let players = (0..32).map(|p| PlayerConfig { max_tracks: if p == 31 { 8 } else { 2 }, uses_priority: p != 31, track_order: p as u8 }).collect();
        let bank = m4a::SoundBank {
            mixer: MixerConfig { mix_rate: 10512, ds_channels: 4, master_volume: 15, reverb: 0, dac_resolution: 1 },
            players,
            songs: vec![None; 0x100],
            voicegroups: vec![],
            key_maps: vec![],
            samples: vec![],
            waves: vec![],
        };
        let audio = BattleAudio::with_banks(vec![Arc::new(bank)], saito_audio::Songs::numbers(0x100));
        let mut p = Player::with(Renderer::new(graphics.clone()), None, Some(audio), live());
        assert_eq!(p.advance(time(10.1), 0) + p.advance(time(10.1), 0), 20);
        let mut samples = Vec::new();
        p.take_samples(&mut samples);
        // (A frame is 548 or 549 samples at 32768 Hz.)
        assert!((20 * 548..=20 * 549).contains(&samples.len()), "{} samples", samples.len());
        let had = samples.len();
        p.take_samples(&mut samples);
        assert_eq!(samples.len(), had, "taken once");
        // A host that never takes them keeps no more than a second.
        for _ in 0..200 {
            p.tick(0);
        }
        samples.clear();
        p.take_samples(&mut samples);
        assert_eq!(samples.len(), MOST_SAMPLES);
        let mut silent = Player::with(Renderer::new(graphics.clone()), None, None, live());
        silent.advance(time(5.1), 0);
        samples.clear();
        silent.take_samples(&mut samples);
        assert!(samples.is_empty());
    }

    /// The smooth motion (`saito_render::smooth`): the gauge's fill shows between its whole pixels (a nudge)
    /// without changing the frame's own pixels, and everything else, the custom screen's slide among it, moves as
    /// the original's does (the same pixels as the original's, here with no font for the text); every frame is
    /// the battle's alone: a renderer that draws a copy of the battle as it was at that tick, with the HUD's
    /// rolling state as it was, draws the same frame (as a rollback or a seek draws a frame again). Without it
    /// the frame has none of the motion's parts.
    #[test]
    fn the_smooth_motion_is_the_battles_alone_and_moves_nothing_the_original_doesnt() {
        use saito_battle::battle::{fight, mode};
        let content = testing::content();
        let mut graphics = crate::testing::graphics(&content, 0x001F);
        // (A HUD with tiles: the HP box and the gauge drawn, its cells by eighths in their own colors.)
        let mut bundle = (*graphics.bundle).clone();
        let hud = &mut bundle.hud;
        hud.tiles = saito_assets::Tiles { pixels: vec![1; 0x40 * saito_assets::Tiles::TILE] };
        hud.first_tile = 0x100;
        hud.gauge_tiles = saito_assets::Tiles { pixels: (0..0x20 * saito_assets::Tiles::TILE).map(|i| (i / saito_assets::Tiles::TILE) as u8 % 15 + 1).collect() };
        hud.gauge_first_tile = 0x200;
        hud.hp_palettes = [[0x7FFF; 16]; 3];
        hud.gauge_palette = std::array::from_fn(|i| i as u16 * 0x421);
        let entry = |tile| saito_assets::MapEntry { tile, hflip: false, vflip: false, palette: 13 };
        hud.hp_box = vec![entry(0x120); 12];
        hud.gauge_frame = vec![entry(0x200); 36];
        graphics.bundle = Arc::new(bundle);
        let renderer = |enhancements: Enhancements| {
            let mut renderer = Renderer::with_graphics(graphics.game_graphics());
            renderer.set_enhancements(enhancements, None);
            renderer
        };
        let player = |enhancements| Player::with(renderer(enhancements), None, None, live());
        let (mut on, mut off) = (player(Enhancements::ALL), player(Enhancements { motion: false, ..Enhancements::ALL }));
        let mut original = player(Enhancements::NONE);
        let (mut nudged_gauge, mut lifted, mut overlaid, mut fought) = (0, 0, 0, 0);
        for tick in 0..3000u32 {
            let k = bot_tick(on.battle(), 0, tick);
            assert!(tick_with(&mut on, k) && tick_with(&mut off, k) && tick_with(&mut original, k));
            let frame = on.frame();
            let t = on.battle().round.ticks;
            let plain = off.frame();
            assert!(plain.nudge.is_none() && plain.lift.is_none() && plain.overlays.is_empty() && plain.pixels == frame.pixels, "tick {t}: without the motion");
            if let Some(n) = &frame.nudge {
                assert!(n.sub > 0 && n.sub < 16);
                nudged_gauge += 1;
            }
            // The custom screen's slide: the camera half a pixel past its whole pixels on its odd ticks.
            if let Some(l) = &frame.lift {
                assert!(l.sub == 0x8000 && l.pixels != frame.pixels, "tick {t}: the field a pixel up");
                lifted += 1;
            }
            // Drawn again from a copy of the battle at this tick.
            let mut again = renderer(Enhancements::ALL);
            again.hud_state = on.renderer().hud_state.clone();
            let copy = on.battle().clone();
            let redrawn = again.render(&copy, on.session.driver.layers());
            assert!(
                redrawn.pixels == frame.pixels && redrawn.nudge == frame.nudge && redrawn.lift == frame.lift && redrawn.overlays == frame.overlays,
                "tick {t}: drawn again"
            );
            let o = original.frame();
            assert!(o.pixels == plain.pixels && o.nudge.is_none() && o.lift.is_none() && o.overlays.is_empty(), "tick {t}: the original's");
            // The smooth frame's own pixels are the original's but where the sprites it leaves to the output are
            // (squashed, turned, or between whole pixels: overlays).
            for i in (0..o.pixels.len()).filter(|&i| o.pixels[i] != frame.pixels[i]) {
                let (x, y) = ((i % 240) as i32, (i / 240) as i32);
                let under = |v: &saito_render::smooth::Overlay| (v.x..v.x + v.width).contains(&x) && (v.y..v.y + v.height).contains(&y);
                assert!(frame.overlays.iter().any(under), "tick {t}: ({x}, {y}) is the original's");
            }
            overlaid += !frame.overlays.is_empty() as u32;
            fought += (on.battle().round.mode == mode::FIGHTING && on.battle().fight.state == fight::FIGHTING) as u32;
            if fought > 60 {
                break;
            }
        }
        assert!(fought > 60, "the fight runs");
        assert!(nudged_gauge > 10, "the gauge fills between its whole pixels ({nudged_gauge} frames)");
        assert!(lifted >= 10, "the field slides between its whole pixels ({lifted} frames)");
        assert!(overlaid >= lifted, "the sprites on the field slide with it ({overlaid} frames)");
    }

    /// A battle held where it stands (`set_held`: a host's menu over it) steps nothing, while its stage's
    /// scenery moves on a frame a tick as the game's own pause shows it: the background scrolls on, drawn
    /// anew. Let go, the battle goes on from the tick it was held at, as one never held does, digest for
    /// digest, and the scenery goes on from where the hold left it, a frame a tick, nothing jumping back.
    /// A battle never held, or held for no tick, draws byte for byte as before; and starting over forgets
    /// the hold's frames.
    #[test]
    fn held_the_battle_stands_and_its_scenery_moves_on() {
        let content = testing::content();
        let mut graphics = crate::testing::graphics(&content, 0x001F);
        crate::testing::scrolling_background(&mut graphics);
        let settings = saito_battle::BattleSettings::on(&content, content.stage_by_key(testing::LINK_BATTLE));
        let folder = folder_of(&content, &[("gundels3", 13)]);
        let setup = live_setup(&content, settings, [folder, folder], "falzar", 1);
        let set = || Box::new(LivePlayer::new(saito_match::Set::new(content.clone(), setup.clone(), [folder, folder])));
        let player = || Player::with(Renderer::with_graphics(graphics.game_graphics()), None, None, set());
        let (mut never, mut held) = (player(), player());
        let both = |never: &mut Player, held: &mut Player, tick: u32| {
            let k = bot_tick(never.battle(), 0, tick);
            assert!(tick_with(never, k) && tick_with(held, k));
        };
        // Held for no tick: nothing of the frame changes.
        for tick in 0..120 {
            assert!(held.set_held(true) && held.set_held(false));
            both(&mut never, &mut held, tick);
            assert_eq!(never.frame().pixels, held.frame().pixels, "tick {tick}: never held and held for no tick, alike");
        }
        assert_eq!(held.stage_clock(), saito_render::stage::StageClock::of(held.battle()), "(no frames ahead)");
        // Held: no tick of the battle's, the scenery a frame on each, drawn anew.
        let (ticks, digest, clock) = (held.ticks(), held.battle().digest(), held.stage_clock());
        assert!(held.set_held(true));
        let mut last = held.frame().pixels;
        let mut drawn_anew = 0;
        for n in 1..=60u32 {
            // (The player's buttons reach nothing.)
            assert!(held.tick(saito_battle::input::keys::A));
            assert_eq!((held.ticks(), held.battle().digest()), (ticks, digest), "frame {n}: held");
            assert_eq!(held.stage_clock().background, clock.background + n, "frame {n}: the background a frame on");
            let now = held.frame().pixels;
            drawn_anew += (now != last) as u32;
            last = now;
        }
        assert!(drawn_anew >= 30, "the background scrolls on, drawn anew ({drawn_anew} of 60 frames)");
        // Let go: on from the tick it was held at, as the battle never held, the scenery on from the hold's.
        assert!(held.set_held(false));
        let ahead = held.stage_clock().background - saito_render::stage::StageClock::of(held.battle()).background;
        assert_eq!(ahead, 60);
        for tick in 120..300 {
            let before = held.stage_clock();
            both(&mut never, &mut held, tick);
            assert_eq!(held.battle().digest(), never.battle().digest(), "tick {tick}: stepped as the battle never held");
            assert_eq!(held.stage_clock().background, before.background + 1, "tick {tick}: no jump");
            assert_eq!(held.stage_clock(), never.stage_clock().ahead(saito_render::stage::StageClock { background: 60, field: 60 }));
        }
        // Started over: the hold's frames forgotten, the frames byte for byte the never held battle's.
        assert!(never.restart() && held.restart());
        for tick in 0..60 {
            both(&mut never, &mut held, tick);
            assert_eq!(never.frame().pixels, held.frame().pixels, "tick {tick}: started over, alike");
        }
    }

    /// A real-time driver that stalls (runs no tick, as netplay's does waiting on the other player) for its frames
    /// `from` to `from + len`, and otherwise gives each tick's inputs as `live()` does.
    struct Stalling {
        inner: Box<dyn Driver>,
        frames: u32,
        from: u32,
        len: u32,
    }

    impl Driver for Stalling {
        fn start(&mut self) -> Battle {
            self.inner.start()
        }
        fn next(&mut self, b: &Battle, input: PlayerTick) -> Option<Step> {
            self.inner.next(b, input)
        }
        fn layers(&self) -> [Option<&saito_battle::custom::Layer>; 2] {
            self.inner.layers()
        }
        fn follow(&mut self, b: &Battle) {
            self.inner.follow(b);
        }
        fn run_frame(&mut self, _input: PlayerTick, _shown: &mut Battle) -> Option<Result<Ran, Stop>> {
            let frame = self.frames;
            self.frames += 1;
            (self.from..self.from + self.len).contains(&frame).then(|| Ok(Ran::default()))
        }
        fn position(&self) -> String {
            self.inner.position()
        }
        fn real_time(&self) -> bool {
            true
        }
    }

    /// A real-time battle's stalled frames (no tick run) step nothing of the battle, while its stage's scenery
    /// moves on a frame each, as a held battle's does: the background scrolls on through a stall. After it the
    /// battle goes on as one never stalled, the scenery on from where the stall left it, nothing jumping back.
    #[test]
    fn a_stall_keeps_the_scenery_moving() {
        let content = testing::content();
        let mut graphics = crate::testing::graphics(&content, 0x001F);
        crate::testing::scrolling_background(&mut graphics);
        let settings = saito_battle::BattleSettings::on(&content, content.stage_by_key(testing::LINK_BATTLE));
        let folder = folder_of(&content, &[("gundels3", 13)]);
        let setup = live_setup(&content, settings, [folder, folder], "falzar", 1);
        let set = || Box::new(LivePlayer::new(saito_match::Set::new(content.clone(), setup.clone(), [folder, folder])));
        let mut never = Player::with(Renderer::with_graphics(graphics.game_graphics()), None, None, set());
        let stalling = Box::new(Stalling { inner: set(), frames: 0, from: 120, len: 60 });
        let mut stalled = Player::with(Renderer::with_graphics(graphics.game_graphics()), None, None, stalling);
        assert!(stalled.real_time());
        for tick in 0..120 {
            let k = bot_tick(never.battle(), 0, tick);
            assert!(tick_with(&mut never, k) && tick_with(&mut stalled, k));
        }
        // Stalled: no tick of the battle's, the scenery a frame on each, drawn anew.
        let (ticks, digest, clock) = (stalled.ticks(), stalled.battle().digest(), stalled.stage_clock());
        let mut last = stalled.frame().pixels;
        let mut drawn_anew = 0;
        for n in 1..=60u32 {
            assert!(stalled.tick(0));
            assert_eq!((stalled.ticks(), stalled.battle().digest()), (ticks, digest), "frame {n}: stalled");
            assert_eq!(stalled.stage_clock().background, clock.background + n, "frame {n}: the background a frame on");
            let now = stalled.frame().pixels;
            drawn_anew += (now != last) as u32;
            last = now;
        }
        assert!(drawn_anew >= 30, "the background scrolls on, drawn anew ({drawn_anew} of 60 frames)");
        // On again: as the battle never stalled, the scenery 60 frames ahead and moving a frame a tick.
        for tick in 120..240 {
            let before = stalled.stage_clock();
            let k = bot_tick(never.battle(), 0, tick);
            assert!(tick_with(&mut never, k) && tick_with(&mut stalled, k));
            assert_eq!(stalled.battle().digest(), never.battle().digest(), "tick {tick}: as never stalled");
            assert_eq!(stalled.stage_clock().background, before.background + 1, "tick {tick}: no jump");
        }
    }

    /// Keys that pick the first chip and press OK as a player does,
    /// walking the local player's layer's cursor (`p`'s driver's): A on a
    /// chip under it that can be picked while none is, else START to OK and
    /// A, a press every other tick.
    fn bot_keys(p: &Player, tick: u32) -> u16 {
        use saito_battle::battle::mode;
        use saito_battle::custom::{Phase, SlotKind, SlotState, screen::OK_SLOT};
        use saito_battle::input::keys;
        let b = p.battle();
        let s = &b.custom.sides[0];
        let Some(screen) = s.screen.as_ref().filter(|x| s.in_custom && b.round.mode == mode::CUSTOM && x.phase == Phase::Choosing) else { return 0 };
        let Some(layer) = p.session.driver.layers()[0].filter(|l| !l.is_up() && tick % 2 == 1) else { return 0 };
        let here = &screen.slots[layer.cursor as usize];
        if screen.selected == 0 && matches!(here.kind, SlotKind::Chip { .. }) && here.state == SlotState::Selectable {
            keys::A
        } else if layer.cursor != OK_SLOT {
            keys::START
        } else {
            keys::A
        }
    }

    #[test]
    fn set_real_op_auto_charge_updates_live_without_restarting() {
        use saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1;

        let content = testing::content();
        let graphics = crate::testing::graphics(&content, 0x001F);
        let settings_off = saito_battle::BattleSettings::on(&content, content.stage_by_key(testing::LINK_BATTLE));
        let mut settings_on = settings_off;
        settings_on.effects |= REAL_OP_AUTO_CHARGE_P1;
        let folder = folder_of(&content, &[("gundels3", 13)]);
        let setup_off = live_setup(&content, settings_off, [folder, folder], "falzar", 1);
        let setup_on = live_setup(&content, settings_on, [folder, folder], "falzar", 1);
        let set_off = saito_match::Set::new(content.clone(), setup_off, [folder, folder]);
        let set_on = saito_match::Set::new(content.clone(), setup_on, [folder, folder]);

        let mut player = Player::with(Renderer::with_graphics(graphics.game_graphics()), None, None, Box::new(LivePlayer::new(set_off.clone())));
        for _ in 0..30 {
            assert!(player.tick(0));
        }
        let ticks_before = player.ticks();
        assert_eq!(player.battle().setup.settings.effects & REAL_OP_AUTO_CHARGE_P1, 0);

        assert!(player.set_real_op_auto_charge(set_on));
        assert_eq!(player.ticks(), ticks_before, "toggling must not restart the battle");
        assert_ne!(player.battle().setup.settings.effects & REAL_OP_AUTO_CHARGE_P1, 0, "effect bit applies immediately");

        assert!(player.restart());
        assert_ne!(player.battle().setup.settings.effects & REAL_OP_AUTO_CHARGE_P1, 0, "stored set preserves effect bit across restart");

        for _ in 0..10 {
            assert!(player.tick(0));
        }
        let ticks_after = player.ticks();
        assert!(player.set_real_op_auto_charge(set_off));
        assert_eq!(player.ticks(), ticks_after, "disabling must not restart the battle");
        assert_eq!(player.battle().setup.settings.effects & REAL_OP_AUTO_CHARGE_P1, 0, "effect bit clears immediately");
    }
}
