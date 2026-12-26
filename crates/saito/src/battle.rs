//! A battle on screen (docs/app.md §1): the two cards while it is made ready, then the battle itself, with
//! saito's menu over it when Start or Esc asks.
//!
//! A screen starts one with [`Shell::start_battle`] and stays its owner: the menu's controls are the owner's
//! (the practice menu is Practice's, the match menu Play's: their names begin `menu.`), and the owner hears
//! when the battle begins and ends ([`BattleEvent`]). The shell does the rest: it makes the match ready before
//! its first tick (the library's `preload`: docs/frontend.md §9), runs the ticks due each frame with the buttons
//! held, presents the picture, and takes the keys for the battle while nothing is over it.
//!
//! The game's own pause never runs: START in a fight is reported by the library, not acted on, and what it
//! opens is saito's menu.
//!
//! A replay is watched through the library's `Viewer`, which is no battle of the shell's: the cards make it
//! ready the same way ([`Play::Watch`]) and hand it to the screen that asked ([`BattleEvent::Watching`]),
//! which keeps it, shows it in a `Picture` of its own ([`Shell::show_surface`]) and plays its sound
//! ([`Shell::play_samples`]).

use crate::errors::UserError;
use crate::nav::Key;
use crate::screens::ScreenId;
use crate::shell::Shell;
use crate::stage::{self, Stage, Surface};
use saito_battle::BattleResult;
use saito_frontend::driver::{Driver, StopReason};
use saito_frontend::preload::{Part, Preload};
use saito_frontend::replay::{Compat, Recorder, Replay};
use saito_frontend::viewer::Viewer;
use saito_match::Set;
use saito_render::vfont::TextRenderer;
use saito_ui::{BattleKind, VersusCard};
use slint::ComponentHandle;
use std::time::Duration;
use web_time::Instant;

mod history;
mod hold;
pub(crate) mod link;
pub(crate) mod party;

/// How long the two cards show at the least. A match is ready in a few milliseconds once the game is loaded,
/// and a screen shown for two frames is a flash; the bars say how far the loading is, not this.
const CARDS_SHOWN: Duration = Duration::from_millis(500);

/// How long a frame of the cards spends making the match ready, at the most.
const STEP_BUDGET: Duration = Duration::from_millis(6);

/// What the cards make ready.
pub enum Play {
    /// A battle the shell runs: what plays its set (a live set against a dummy, a match over a link).
    Drive(Box<dyn Driver>),
    /// The same, its driver made as the battle begins: an online match's, on the channel its lobby gives once
    /// both sides have loaded (the `gate` holds the start until then). None: there is none after all, and no
    /// battle begins.
    Make(Box<dyn FnOnce() -> Option<Box<dyn Driver>>>),
    /// A replay to watch, from a side (none: its recorder's), under compatibility mode `Compat`.
    Watch(Box<Replay>, Option<u8>, Compat),
}

/// The music a battle plays (docs/app.md §1, "The battle's music").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleMusic {
    /// The player's pick: Practice's own sessions (the pick is Practice's alone: the user, "why does the music
    /// setting carry over from practice mode into pvp mode?").
    Picked,
    /// Each round's background's: a match, a replay (the user: "for pvp it should use the game's default for
    /// now", then backgrounds paired with music, "Everywhere").
    Background,
    /// None of its own: the menus' music goes on under it (the practice battle beside a waiting invite: the user,
    /// "in the practice mode while the lobby is waiting, don't switch the music").
    None,
}

/// Client-local stage background & BGM overrides supplied for an online match.
pub struct BattlePresentation {
    pub extra_backgrounds: Vec<saito_battle::content::BackgroundId>,
    pub first_background: Option<saito_battle::content::BackgroundId>,
    pub resolver: saito_frontend::player::RoundResolver,
}

/// A battle to start.
pub struct BattleStart {
    /// The screen that starts it: its menu's controls and its events are that screen's.
    pub owner: ScreenId,
    /// Which menu Start opens.
    pub kind: BattleKind,
    /// The game it is of (ready).
    pub game: String,
    /// The game as it is drawn and heard, and its content played: other content of it than its own (a replay's,
    /// made on another revision: `Games::other_ready`); none, the game's own.
    pub ready: Option<std::rc::Rc<crate::games::Ready>>,
    /// The set played, and what plays it.
    pub set: Set,
    pub play: Play,
    /// The side whose console is shown: the local player's.
    pub viewer: u8,
    /// What it is recorded with, if it is.
    pub recorder: Option<Recorder>,
    /// The two cards shown while it is made ready, left and right; none: it starts with no cards (the practice
    /// battle beside a waiting invite).
    pub cards: Option<[VersusCard; 2]>,
    /// The picture fills the window. Else the owner's screen shows it in a `Picture` of its own.
    pub full: bool,
    /// Its music.
    pub music: BattleMusic,
    /// Online: called each frame with how far this side is (0 to 1), it tells the other side and says how far
    /// that one is. The battle starts when both are 1. None: nobody to wait for.
    pub gate: Option<Box<dyn FnMut(f32) -> f32>>,
    /// Client-local per-round stage background & BGM resolver (none: use `music` and set stages).
    pub presentation: Option<BattlePresentation>,
    /// Metadata for persistent ABD Mega/Giga/Dark/PA chip usage logging (Online & Practice EXE4/EXE5 battles).
    pub abd_log: Option<crate::abd_stats::AbdLogContext>,
    /// Locked Modern Mode command preset for the local player (`None` = Classic or disabled by host rules).
    pub modern_preset: Option<&'static saito_frontend::modern::Preset>,
    /// Display player IDs / nicknames for side 0 and side 1 (for `OpponentNameDisplay::PlayerId`).
    pub player_names: [String; 2],
}

/// What a battle's owner hears of it.
pub enum BattleEvent {
    /// It is ready and its first tick is about to run.
    Started,
    /// The replay asked for is ready to watch: its viewer, which is the owner's from here.
    Watching(Box<Viewer>),
    /// The legacy replay asked for is ready to watch inside a sandboxed historical WASM simulation kernel.
    WatchingWasm(Box<saito_sim_host::WasmViewer>, crate::replays::WasmContext),
    /// The set is over: how it went for this player (none: nobody's).
    Finished(#[allow(dead_code)] Option<BattleResult>),
    /// It stopped without ending: why, as a player can be told it (`UserError::of_stop`). The detail is in
    /// the log.
    Stopped(StopReason),
}

/// Request to open a legacy replay inside a sandboxed historical WASM simulation kernel behind the versus cards.
pub struct WasmWatch {
    pub ctx: crate::replays::WasmContext,
    pub roms: saito_extract::RomSource,
    pub replay_bytes: Vec<u8>,
    pub view: Option<u8>,
    pub lang: String,
    pub enhancements: saito_frontend::game::Enhancements,
}

/// The battle on screen.
pub struct Battle {
    pub stage: Stage,
    pub owner: ScreenId,
    pub kind: BattleKind,
    pub game: String,
    pub full: bool,
    /// Its music: with none, the menus' music goes on under it.
    pub music: BattleMusic,
    /// The side whose console is shown.
    pub viewer: u8,
    /// saito's menu is over it.
    menu: bool,
    /// Something of its owner's is over it, which has the keys (a match's result: [`Shell::cover_battle`]).
    covered: bool,
    /// The owner has heard how it ended.
    over: bool,
    /// Its owner keeps the keys from it while it shows something over it that they move (a match's builds while
    /// Tab is held: [`Shell::keep_keys`]): no button reaches the battle, and the moves are the owner's to scroll.
    kept: bool,
    /// Under the menu it is held where it stands, its sound and its scenery going on, if it can stop (not an
    /// online match): `battle/hold.rs`.
    hold: hold::Hold,
    /// Online: the round trip's recent past, for the link panel (`battle/link.rs`).
    link: link::LinkHistory,
    /// A party battle's party beside it: the switches asked, and what the window shows (`battle/party.rs`).
    party: party::PartyState,
    /// Danger-gated microphone input monitor for EXE5DS Crisis Shout (idle & closed outside Danger state).
    mic: saito_audio::MicMonitor,
    /// Whether the current Danger window's microphone open/permission error has already been logged.
    mic_error_logged: bool,
    /// Whether the Quick-Shout key/pad binding was held on the previous frame (for rising-edge detection).
    shout_held: bool,
    /// Persistent ABD usage logging context (Online & Practice EXE4/EXE5 battles).
    pub abd_log: Option<crate::abd_stats::AbdLogContext>,
    /// Recorded ABD high-class chip rounds for the current set (shown on MatchResult).
    pub abd_records: Vec<crate::abd_stats::AbdRoundRecord>,
    /// Rolling local-player command input history in Practice (`S-236`).
    input_history: history::InputHistory,
    /// Last input display visibility pushed to `Shell.battle-inputs-shown`.
    input_shown: bool,
    /// Last local live GBA button mask pushed to `Shell.battle-held` in Online matches (`S-247`).
    last_battle_held: u16,
    /// Locked Modern Mode command preset for the local player (`None` = Classic).
    modern_preset: Option<&'static saito_frontend::modern::Preset>,
    /// Live pointer/touch hold state of the on-screen Modern command pill.
    touch_modern: bool,
    /// Live pointer/touch hold state of the on-screen `B+←` shortcut pill.
    touch_back_special: bool,
}

/// The keys of a phone's pad held sideways that are over the custom screen's window, by bit: SELECT, the four
/// directions, R and L (A, B and START stay).
#[cfg(test)]
pub(crate) const PAD_OVER_WINDOW: u16 = 1 << 2 | 0xF << 4 | 1 << 8 | 1 << 9;

/// Whether the battle input display starts expanded (`true` on desktop, `false` on mobile so touch pads stay clear, `S-256`).
pub(crate) fn default_inputs_expanded(handheld: bool, phone_app: bool) -> bool {
    !(handheld || phone_app)
}

impl Battle {
    /// Update local input display state for the current battle frame (`S-236`, `S-247`).
    ///
    /// Practice updates both visibility and command-input history; Online matches update
    /// local live button highlighting only and never record command history or frame counts.
    fn step_input_display(&mut self, show_inputs: bool, has_keys: bool, buttons: u16, ran: u32) -> (Option<bool>, Option<u16>, bool) {
        let shown_change = (self.input_shown != show_inputs).then(|| {
            self.input_shown = show_inputs;
            show_inputs
        });
        let live_mask = if has_keys { buttons & self.stage.player.battle().button_mask() } else { 0 };
        match self.kind {
            BattleKind::Practice => {
                if ran > 0 {
                    self.input_history.push(live_mask, ran);
                }
                (shown_change, None, self.input_history.take_dirty())
            }
            BattleKind::Online => {
                let shown_held = if show_inputs { live_mask } else { 0 };
                let held_change = (self.last_battle_held != shown_held).then(|| {
                    self.last_battle_held = shown_held;
                    shown_held
                });
                (shown_change, held_change, false)
            }
            _ => (shown_change, None, false),
        }
    }

    /// Whether the battle has the keys: it runs, and nothing is over it.
    pub fn playing(&self) -> bool {
        !self.menu && !self.over && !self.covered
    }

    pub fn menu_open(&self) -> bool {
        self.menu
    }

    /// Start what it plays over from its beginning (a set from its first round), if it can stop (not an online
    /// match): it runs again, and its owner will hear of its end again (a practice set that ended starts over).
    /// False, and nothing changes, in real time.
    pub fn restart(&mut self) -> bool {
        if !self.stage.player.restart() {
            return false;
        }
        self.mic.set_armed(false);
        self.shout_held = false;
        self.input_history.clear();
        self.flush_abd_rounds(false);
        self.abd_records.clear();
        self.hold.reset(&mut self.stage.player);
        self.over = false;
        self.stage.hold();
        self.stage.surface.stale = true;
        true
    }

    /// Drain completed (and optionally the active unfinished) round ABD usage records into `abd-stats.jsonl`.
    pub fn flush_abd_rounds(&mut self, include_current: bool) {
        let Some(ctx) = self.abd_log.as_ref() else { return };
        let content = self.stage.player.battle().content.clone();
        for usage in self.stage.player.take_abd_rounds() {
            if let Some(rec) = crate::abd_stats::record_round(&content, ctx, &usage) {
                self.abd_records.push(rec);
            }
        }
        if include_current
            && let Some(usage) = self.stage.player.flush_current_abd_round()
            && let Some(rec) = crate::abd_stats::record_round(&content, ctx, &usage)
        {
            self.abd_records.push(rec);
        }
    }
}

/// A battle being made ready.
pub enum Loading {
    Native {
        start: BattleStart,
        began: Instant,
        /// Made on the first frame after the cards are up.
        preload: Option<Preload>,
    },
    Wasm {
        owner: ScreenId,
        began: Instant,
        req: Option<Box<WasmWatch>>,
        ready: Option<std::sync::mpsc::Receiver<Result<(Box<saito_sim_host::WasmViewer>, crate::replays::WasmContext), String>>>,
        opened: Option<(Box<saito_sim_host::WasmViewer>, crate::replays::WasmContext)>,
    },
}

impl Loading {
    pub(crate) fn owner(&self) -> ScreenId {
        match self {
            Loading::Native { start, .. } => start.owner,
            Loading::Wasm { owner, .. } => *owner,
        }
    }

    pub(crate) fn music(&self) -> BattleMusic {
        match self {
            Loading::Native { start, .. } => start.music,
            Loading::Wasm { .. } => BattleMusic::Background,
        }
    }

    pub(crate) fn is_fullscreen_battle(&self) -> bool {
        match self {
            Loading::Native { start, .. } => start.full || start.kind == BattleKind::Replay,
            Loading::Wasm { .. } => true,
        }
    }
}

// OSS uses the same on-screen control for its separately enabled native Y shield.
fn back_special_visible(game: &str, show: bool, shield: bool) -> bool {
    shield || (show && saito_match::capabilities::for_game(game).back_special)
}

fn shield_shortcut(battle: &saito_battle::battle::Battle, viewer: u8, enabled: bool) -> bool {
    enabled && battle.round.mode != saito_battle::battle::mode::CUSTOM
        && battle.game_rules().extra_buttons() && !battle.form(viewer as usize & 1).base
}

impl Shell {
    /// Start a battle: the two cards while it is made ready, then the battle. The battle before it, if there
    /// is one, ends unheard.
    pub fn start_battle(&mut self, start: BattleStart) {
        if let Some(mut old) = self.battle.take() {
            old.mic.set_armed(false);
        }
        self.nav.close("menu.");
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_shout_available(false);
        shell.set_mic_listening(false);
        shell.set_battle_inputs_shown(false);
        shell.set_battle_held(0);
        shell.set_battle_inputs_expanded(self.default_battle_inputs_expanded());
        shell.set_battle_input_history(slint::ModelRc::default());
        shell.set_modern_available(false);
        shell.set_modern_active(false);
        shell.set_back_special_available(false);
        shell.set_back_special_charges(saito_frontend::modern::BACK_SPECIAL_MAX_CHARGES as i32);
        shell.set_back_special_recharge(0);
        if let Some([left, right]) = &start.cards {
            shell.set_versus_left(left.clone());
            shell.set_versus_right(right.clone());
            shell.set_versus(true);
            // (The field's hexagons rush as a battle is entered.)
            shell.set_rush_seq(shell.get_rush_seq() + 1);
        }
        shell.set_extra_buttons(false);
        shell.set_battle(BattleKind::None);
        shell.set_battle_menu(false);
        self.loading = Some(Loading::Native { start, began: Instant::now(), preload: None });
        self.apply_orientation();
    }

    /// Open a legacy replay inside a sandboxed historical WASM simulation kernel behind the versus cards.
    pub fn start_wasm_replay(&mut self, owner: ScreenId, cards: [VersusCard; 2], req: WasmWatch) {
        if let Some(mut old) = self.battle.take() {
            old.mic.set_armed(false);
        }
        self.nav.close("menu.");
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_shout_available(false);
        shell.set_mic_listening(false);
        shell.set_battle_inputs_shown(false);
        shell.set_battle_held(0);
        shell.set_battle_inputs_expanded(false);
        shell.set_battle_input_history(slint::ModelRc::default());
        let [left, right] = cards;
        shell.set_versus_left(left);
        shell.set_versus_right(right);
        shell.set_versus(true);
        shell.set_rush_seq(shell.get_rush_seq() + 1);
        shell.set_extra_buttons(false);
        shell.set_battle(BattleKind::None);
        shell.set_battle_menu(false);
        self.loading = Some(Loading::Wasm { owner, began: Instant::now(), req: Some(Box::new(req)), ready: None, opened: None });
        self.apply_orientation();
    }

    /// A frame of the cards: the match made ready a few steps at a time, and the battle begun once it is, the
    /// other side is, and the cards were up long enough to be seen. What its owner hears, once it is ready.
    pub(crate) fn load_battle(&mut self, now: Instant) -> Option<(ScreenId, BattleEvent)> {
        let loading = self.loading.take()?;
        let (mut start, began, mut preload) = match loading {
            Loading::Native { start, began, preload, .. } => (start, began, preload),
            Loading::Wasm { owner, began, mut req, mut ready, mut opened } => {
                let ui = self.ui();
                let shell = ui.global::<saito_ui::Shell>();
                if let Some(req) = req.take() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let started = saito_threads::spawn("wasm-viewer", move || {
                        let res = crate::kernels::open_viewer(
                            &req.ctx.kernel,
                            &req.ctx.game,
                            &req.ctx.content_dir,
                            &req.ctx.pool,
                            &req.roms,
                            req.view,
                            &req.lang,
                            req.enhancements,
                            true,
                            &req.replay_bytes,
                        )
                        .map(|v| (Box::new(v), req.ctx));
                        let _ = tx.send(res);
                    });
                    if let Err(why) = started {
                        crate::errors::log("opening a legacy replay kernel", &why);
                        self.loading_failed();
                        return None;
                    }
                    ready = Some(rx);
                }
                if opened.is_none()
                    && let Some(rx) = &ready
                {
                    match rx.try_recv() {
                        Ok(Ok(pair)) => opened = Some(pair),
                        Ok(Err(why)) => {
                            crate::errors::log("opening a legacy replay kernel", &why);
                            self.loading_failed();
                            return None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            crate::errors::log("opening a legacy replay kernel", &"worker thread ended");
                            self.loading_failed();
                            return None;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
                let progress = if opened.is_some() {
                    1.0
                } else {
                    (now.saturating_duration_since(began).as_secs_f32() / 1.5).min(0.95)
                };
                let (mut left, mut right) = (shell.get_versus_left(), shell.get_versus_right());
                (left.progress, right.progress) = (progress, progress);
                shell.set_versus_left(left);
                shell.set_versus_right(right);
                let seen = now.saturating_duration_since(began) >= CARDS_SHOWN;
                if let Some((viewer, ctx)) = opened.take().filter(|_| seen && !self.hold_cards) {
                    shell.set_versus(false);
                    self.jack_in();
                    return Some((owner, BattleEvent::WatchingWasm(viewer, ctx)));
                }
                self.loading = Some(Loading::Wasm { owner, began, req, ready, opened });
                return None;
            }
        };
        let Some(ready) = start.ready.clone().or_else(|| self.games.ready(&start.game)) else {
            crate::errors::log("starting a battle", &format_args!("{} isn't ready", start.game));
            self.loading_failed();
            return None;
        };
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        match &mut preload {
            // (The first frame shows the cards; the work starts on the next.)
            None => {
                // The picture's size as the battle will show it: the text is laid out at it.
                let size = ui.window().size();
                let fit = self.fit(size.width as f32, size.height as f32);
                let size = fit.presented();
                let enhancements = self.effective_enhancements();
                let graphics = ready.graphics(self.i18n.code);
                let font = ready.loaded.font_in(self.i18n.code).filter(|_| enhancements.wants_font());
                let mut renderer = graphics.renderer(enhancements, font.clone());
                renderer.set_player_names(start.player_names.clone());
                let pres = start.presentation.take();
                let (music, rounds) = if pres.is_some() {
                    let bg_music = crate::music::Music::Background;
                    (crate::music::sound(&self.games, &ready, &bg_music), None)
                } else {
                    // (The music the player picked, the backgrounds' or a theme, where the battle plays the pick; else
                    // the backgrounds': `crate::music`.)
                    let music = if start.music == BattleMusic::Picked { self.battle_music() } else { crate::music::Music::Background };
                    (crate::music::sound(&self.games, &ready, &music), crate::music::round_music(&self.games, &ready, &music))
                };
                let ds_voices = ready.loaded.sound.as_ref().and_then(|s| s.ds_voices.clone());
                if let Some(pres) = pres {
                    renderer.set_background_override(pres.first_background);
                    preload = Some(
                        Preload::with(renderer, font.map(TextRenderer::new), music, &start.set, start.viewer, size)
                            .ds_voices(ds_voices)
                            .extra_backgrounds(pres.extra_backgrounds)
                            .round_presentation(Some(pres.resolver)),
                    );
                } else {
                    preload = Some(
                        Preload::with(renderer, font.map(TextRenderer::new), music, &start.set, start.viewer, size)
                            .ds_voices(ds_voices)
                            .round_music(rounds),
                    );
                }
            }
            Some(preload) => {
                let began_step = Instant::now();
                while preload.step() && began_step.elapsed() < STEP_BUDGET {}
                if let Some(why) = preload.stopped() {
                    crate::errors::log("making a battle ready", &why);
                    self.loading_failed();
                    return None;
                }
            }
        }
        let preload_ref = preload.as_ref().expect("made above");
        let mine = preload_ref.fraction();
        let theirs = match &mut start.gate {
            Some(gate) => gate(mine),
            None => mine,
        };
        if start.cards.is_some() {
            // A bar a card: online each is its machine's; alone both are this one's, each side's own steps
            // with the match's.
            let side = |n: u8| (preload_ref.fraction_of(Part::Match) + preload_ref.fraction_of(Part::Side(n))) / 2.0;
            let bars = if start.gate.is_some() { [mine, theirs] } else { [side(0), side(1)] };
            let bars = if start.viewer == 1 && start.gate.is_none() { [bars[1], bars[0]] } else { bars };
            let (mut left, mut right) = (shell.get_versus_left(), shell.get_versus_right());
            (left.progress, right.progress) = (bars[0], bars[1]);
            shell.set_versus_left(left);
            shell.set_versus_right(right);
        }
        let seen = start.cards.is_none() || now.saturating_duration_since(began) >= CARDS_SHOWN;
        if !preload_ref.done() || theirs < 1.0 || !seen || self.hold_cards {
            self.loading = Some(Loading::Native { start, began, preload });
            return None;
        }
        // The battle.
        let preload = preload.expect("made above");
        for missing in preload.missing() {
            crate::errors::log("the game's assets lack something this battle draws", &missing);
        }
        let driver = match start.play {
            Play::Drive(driver) => driver,
            Play::Make(make) => match make() {
                Some(driver) => driver,
                None => {
                    crate::errors::log("starting a battle", &"its driver wasn't made");
                    self.loading_failed();
                    return None;
                }
            },
            // A replay's viewer is its screen's: the cards go, and the screen shows it.
            // (Its set is started again there: an engine that stops is a failure, not a crash.)
            Play::Watch(replay, side, compat) => {
                shell.set_versus(false);
                self.jack_in();
                return match saito_frontend::session::in_engine(|| preload.viewer_compat(&replay, side, compat)) {
                    Ok(Ok(viewer)) => Some((start.owner, BattleEvent::Watching(Box::new(viewer)))),
                    Ok(Err(refused)) => {
                        self.fail(UserError::of_refusal("opening a replay", &refused));
                        None
                    }
                    Err(panic) => {
                        crate::errors::log("opening a replay", &format_args!("the engine stopped starting its set: {}", saito_frontend::session::panic_message(panic.as_ref())));
                        self.fail(UserError::Other);
                        None
                    }
                };
            }
        };
        let mut player = preload.player(driver);
        player.set_modern_preset(start.modern_preset);
        if let Some(recorder) = start.recorder
            && let Err(why) = player.record(recorder)
        {
            crate::errors::log("recording the battle", &why);
        }
        let mut stage = Stage::new(player);
        let (music, effects) = self.sound.battle_levels();
        stage.player.set_sound_levels(if start.music == BattleMusic::None { 0.0 } else { music }, effects);
        stage.hold();
        shell.set_versus(false);
        if start.cards.is_some() {
            self.jack_in();
        }
        shell.set_extra_buttons(stage.player.battle().game_rules().extra_buttons());
        shell.set_battle(start.kind);
        shell.set_battle_full(start.full);
        shell.set_battle_menu(false);
        shell.set_connection_shown(false);
        shell.set_connection_open(false);
        shell.set_shout_available(false);
        shell.set_mic_listening(false);
        shell.set_battle_inputs_shown(false);
        shell.set_battle_held(0);
        shell.set_battle_inputs_expanded(self.default_battle_inputs_expanded());
        shell.set_battle_input_history(slint::ModelRc::default());
        shell.set_modern_available(false);
        shell.set_modern_active(false);
        shell.set_back_special_available(false);
        shell.set_back_special_charges(saito_frontend::modern::BACK_SPECIAL_MAX_CHARGES as i32);
        shell.set_back_special_recharge(0);
        self.keys.pressed.clear();
        self.battle = Some(Battle { stage, owner: start.owner, kind: start.kind, game: start.game, full: start.full, music: start.music, viewer: start.viewer, menu: false, covered: false, over: false, kept: false, hold: Default::default(), link: Default::default(), party: Default::default(), mic: saito_audio::MicMonitor::new(), mic_error_logged: false, shout_held: false, abd_log: start.abd_log, abd_records: Vec::new(), input_history: history::InputHistory::new(), input_shown: false, last_battle_held: 0, modern_preset: start.modern_preset, touch_modern: false, touch_back_special: false });
        self.apply_orientation();
        Some((start.owner, BattleEvent::Started))
    }

    /// A battle that had its cards begins: it jacks in (docs/design/app-ui.md §4, "Motion"), the set piece drawn
    /// over its first frames, the field rushing again, and the game's own encounter sound. The battle starts
    /// when it would have all the same: the set piece is the UI's alone, and nothing waits on it.
    fn jack_in(&mut self) {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_jack_in_seq(shell.get_jack_in_seq() + 1);
        shell.set_rush_seq(shell.get_rush_seq() + 1);
        self.sound.play(crate::sound::Cue::JackIn);
    }

    fn loading_failed(&mut self) {
        self.loading = None;
        self.ui().global::<saito_ui::Shell>().set_versus(false);
        self.apply_orientation();
        self.fail(UserError::Other);
    }

    /// Whether a battle is being made ready (the cards show).
    pub fn loading_battle(&self) -> bool {
        self.loading.is_some()
    }

    /// Whether the battle being made ready is `owner`'s.
    pub fn loading_of(&self, owner: ScreenId) -> bool {
        self.loading.as_ref().is_some_and(|l| l.owner() == owner)
    }

    /// Give up the battle being made ready (its owner asks: an invite canceled).
    pub fn cancel_loading(&mut self) {
        if self.loading.take().is_some() {
            self.ui().global::<saito_ui::Shell>().set_versus(false);
            self.apply_orientation();
        }
    }

    /// The battle's owner keeps the keys from it, or gives them back ([`Battle::kept`]).
    pub fn keep_keys(&mut self, kept: bool) {
        if let Some(b) = &mut self.battle {
            b.kept = kept;
        }
    }

    /// Whether the battle's owner keeps the keys from it now (its moves are the owner's to scroll).
    pub fn keys_kept(&self) -> bool {
        self.battle.as_ref().is_some_and(|b| b.kept)
    }

    /// Whether the battle has the keys now.
    pub fn battle_has_keys(&self) -> bool {
        self.battle.as_ref().is_some_and(Battle::playing) && self.dialog.is_none()
    }

    /// Whether the global battle input display (`Settings::input_display`) should show right now (`S-236`, `S-247`).
    pub fn battle_input_display_active(&self) -> bool {
        match self.settings.input_display {
            crate::settings::InputDisplayPref::Off => false,
            crate::settings::InputDisplayPref::Gamepad => self.pad.active(),
            crate::settings::InputDisplayPref::On => true,
        }
    }

    /// Whether the battle input display starts expanded (`true` on desktop, `false` on mobile so touch pads stay clear, `S-256`).
    fn default_battle_inputs_expanded(&self) -> bool {
        default_inputs_expanded(self.scale.handheld(), cfg!(any(target_os = "ios", target_os = "android")))
    }

    /// Open saito's menu over the battle. A battle that can stop (practice) is held under it from the next
    /// frame, its sound and its scenery going on (`battle/hold.rs`); an online match keeps running.
    pub fn open_menu(&mut self) {
        let Some(b) = &mut self.battle else { return };
        if b.menu || b.over {
            return;
        }
        b.menu = true;
        b.mic.set_armed(false);
        b.shout_held = false;
        b.touch_modern = false;
        b.touch_back_special = false;
        self.keys.release();
        self.nav.open("menu.", Key::new("menu.resume", 0));
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_battle_menu(true);
        shell.set_shout_available(false);
        shell.set_mic_listening(false);
        shell.set_modern_available(false);
        shell.set_back_special_available(false);
    }

    /// Put something of the battle's owner's over it, or take it away (a match's result, its controls' names
    /// beginning `scope`, `focus` focused): while it is there the keys are its own, not the battle's.
    pub fn cover_battle(&mut self, scope: &str, focus: Option<Key>) {
        let Some(b) = &mut self.battle else { return };
        b.covered = focus.is_some();
        if b.covered {
            b.mic.set_armed(false);
            b.shout_held = false;
            b.touch_modern = false;
            b.touch_back_special = false;
        }
        self.keys.release();
        match focus {
            Some(focus) => self.nav.open(scope, focus),
            None => self.nav.close(scope),
        }
        if b.covered {
            let ui = self.ui();
            let shell = ui.global::<saito_ui::Shell>();
            shell.set_shout_available(false);
            shell.set_mic_listening(false);
            shell.set_modern_available(false);
            shell.set_back_special_available(false);
        }
    }

    /// Close the menu: the battle has the keys again.
    pub fn close_menu(&mut self) {
        let Some(b) = &mut self.battle else { return };
        if !b.menu {
            return;
        }
        b.menu = false;
        b.touch_modern = false;
        b.touch_back_special = false;
        b.stage.hold();
        self.keys.release();
        self.nav.close("menu.");
        self.ui().global::<saito_ui::Shell>().set_battle_menu(false);
    }

    /// End the battle: the owner's screen shows again.
    pub fn end_battle(&mut self) {
        let Some(mut b) = self.battle.take() else { return };
        b.mic.set_armed(false);
        b.flush_abd_rounds(b.kind == BattleKind::Practice);
        // The loading screens' check: a battle made ready loads no runtime and reads nothing while it plays.
        let late = b.stage.player.late();
        if late.runtimes > 0 || late.reads > 0 {
            crate::errors::log("a battle loaded late", &format_args!("{} runtimes, {} parts read from disk, while it played", late.runtimes, late.reads));
        }
        self.nav.close("menu.");
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        // Its picture is nobody's now: taken away at once (a screen that leaves next keeps what it showed).
        self.showing.reset();
        if let Some(shown) = self.showing.tell() {
            shell.set_picture_shown(shown);
        }
        shell.set_extra_buttons(false);
        shell.set_battle(BattleKind::None);
        shell.set_battle_menu(false);
        shell.set_picture_hand(false);
        shell.set_connection_shown(false);
        shell.set_connection_open(false);
        shell.set_shout_available(false);
        shell.set_mic_listening(false);
        shell.set_battle_inputs_shown(false);
        shell.set_battle_held(0);
        shell.set_battle_inputs_expanded(false);
        shell.set_battle_input_history(slint::ModelRc::default());
        shell.set_modern_available(false);
        shell.set_modern_active(false);
        shell.set_back_special_available(false);
        shell.set_back_special_charges(saito_frontend::modern::BACK_SPECIAL_MAX_CHARGES as i32);
        shell.set_back_special_recharge(0);
        shell.set_party(Default::default());
        self.keys.release();
        self.apply_orientation();
    }

    /// Trigger an EXE5DS Quick-Shout from the on-screen HUD button (desktop click or mobile touch).
    pub fn quick_shout(&mut self) {
        let dialog = self.dialog.is_some();
        let tier = self.settings.quick_shout_tier;
        let Some(b) = self.battle.as_mut() else { return };
        if b.kind != BattleKind::Replay && b.playing() && !b.kept && !dialog && b.stage.player.can_shout() {
            b.stage.player.ask_shout(tier);
        }
    }

    /// Update the live pointer/touch hold state of the on-screen Modern command HUD button.
    pub fn set_touch_modern(&mut self, down: bool) {
        if let Some(b) = self.battle.as_mut() {
            b.touch_modern = down;
        }
    }

    /// Update the live pointer/touch hold state of the on-screen standalone `B+←` shortcut HUD button.
    pub fn set_touch_back_special(&mut self, down: bool) {
        if let Some(b) = self.battle.as_mut() {
            b.touch_back_special = down;
        }
    }

    /// Update the active Modern Mode preset for a live Practice battle.
    pub fn set_battle_modern_preset(&mut self, preset: Option<&'static saito_frontend::modern::Preset>) {
        if let Some(b) = self.battle.as_mut() {
            b.modern_preset = preset;
            b.touch_modern = false;
            b.stage.player.set_modern_preset(preset);
        }
    }

    /// A frame of the battle: the ticks due with the buttons held, its picture, its samples (into `samples`).
    /// The ticks that ran, for the menus' sound to keep time with (a battle held under the menu runs its ticks
    /// for its sound and its scenery); and what its owner should hear.
    pub(crate) fn run_battle(&mut self, now: Instant, samples: &mut Vec<[f32; 2]>) -> (Option<u32>, Option<(ScreenId, BattleEvent)>) {
        let Some(mut b) = self.battle.take() else { return (None, None) };
        b.hold.before(b.menu, &mut b.stage.player);
        let custom_open = b.stage.player.battle().round.mode == saito_battle::battle::mode::CUSTOM;
        if custom_open {
            self.keys.release_mouse();
        }
        let mouse_held = if custom_open { 0 } else { self.keys.mouse_held };
        let has_keys = b.playing() && !b.kept && self.dialog.is_none();
        let pad_held = self.pad.held(&self.bindings);
        if has_keys && pad_held == 0 && ((self.keys.held | self.touch.held()) & b.stage.player.battle().button_mask() != 0) {
            self.pad.deactivate();
        }
        let held = if has_keys { self.keys.held | mouse_held | pad_held | self.touch.held() } else { 0 };
        // EXE5DS Crisis Shout (live play / practice ONLY; NEVER during replay playback).
        let live_play = b.kind != BattleKind::Replay && has_keys;
        let modern_down = live_play && ((held & crate::input::MODERN != 0) || b.touch_modern);
        let back_down = live_play && ((held & crate::input::BACK_SPECIAL != 0) || b.touch_back_special);
        // Send native Y through the same recording and input-delay path as
        // the physical key. Never synthesize B+Back alongside it.
        let shield = shield_shortcut(b.stage.player.battle(), b.viewer, self.settings.oss_shield_shortcut);
        b.stage.player.set_assist_buttons(modern_down, back_down && !shield);
        let can_shout_before = live_play && b.stage.player.can_shout();
        let shout_down = live_play && (held & crate::input::SHOUT != 0);
        if shout_down && !b.shout_held && can_shout_before {
            b.stage.player.ask_shout(self.settings.quick_shout_tier);
        }
        b.shout_held = shout_down;
        if can_shout_before && self.settings.mic_shout_enabled {
            b.mic.set_armed(true);
            let tier = b.mic.poll_tier(self.settings.mic_sensitivity);
            if tier > 0 {
                b.stage.player.ask_shout(tier);
            }
            if let Some(err) = b.mic.error() && !b.mic_error_logged {
                b.mic_error_logged = true;
                crate::errors::log("arming crisis microphone", &err);
            }
        } else {
            b.mic.set_armed(false);
            b.mic_error_logged = false;
        }
        // (A party battle's switches, Quick-Shout, Modern, and B+← are handled before advancing; the game's held buttons go on.)
        let game_held = held & !(crate::input::SHOUT | crate::input::MODERN | crate::input::BACK_SPECIAL);
        let game_held = if shield && back_down { game_held | saito_battle::input::keys::Y } else { game_held };
        let buttons = b.party.take_switches(&mut b.stage.player, b.viewer, game_held);
        let ran = b.stage.advance(now, buttons, &mut self.keys.pressed);
        b.flush_abd_rounds(false);
        let ticks = Some(ran);
        // START in the fight: the game's pause is saito's menu (asked of the host: the game's own never runs).
        let asked = b.stage.player.take_pause_requests()[b.viewer.min(1) as usize] && b.playing();
        std::mem::swap(samples, &mut b.stage.samples);
        b.stage.samples.clear();
        self.show(&mut b.stage);
        b.stage.report(now);
        if let Some(s) = b.stage.stats.as_mut() {
            s.audio_queued = s.audio_queued.max(self.sound.queued());
        }
        // The connection's corner, and the party beside the battle.
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        if matches!(b.kind, BattleKind::Practice | BattleKind::Online) {
            let show_inputs = self.battle_input_display_active();
            let display_buttons = if ran > 0 { b.stage.player.last_effective_buttons() } else { buttons };
            let (shown_change, held_change, history_dirty) = b.step_input_display(show_inputs, has_keys, display_buttons, ran);
            if let Some(shown) = shown_change {
                shell.set_battle_inputs_shown(shown);
            }
            if let Some(held) = held_change {
                shell.set_battle_held(held as i32);
            }
            if history_dirty {
                shell.set_battle_input_history(slint::ModelRc::new(slint::VecModel::from(b.input_history.ui_items())));
            }
        }
        let kit = self.games.ready(&b.game).and_then(|ready| crate::builds::kit_of(&b.game, &ready));
        let keys = [crate::input::SWITCH_LEFT, crate::input::SWITCH_RIGHT].map(|bit| saito_ui::Hint {
            key: crate::input::bind_cap(self.bindings.key(bit)).into(),
            pad: crate::input::pad_face(self.bindings.pad_button(bit)),
            ..Default::default()
        });
        let faces = |n| kit.as_ref().map(|k| k.pictures.navi(n)).unwrap_or_default();
        b.party.show(&shell, b.stage.player.battle(), &b.game, b.viewer, faces, keys);
        // Refresh Danger mic arming & assist HUD state after advancing the frame so leaving Danger/Match updates immediately.
        // Only push changed values into Slint to avoid redundant property invalidations at 60 Hz.
        let can_shout = live_play && !b.over && b.stage.player.can_shout();
        b.mic.set_armed(can_shout && self.settings.mic_shout_enabled);
        if !can_shout {
            b.mic_error_logged = false;
        }
        let mic_active = b.mic.is_active();
        if shell.get_shout_available() != can_shout {
            shell.set_shout_available(can_shout);
        }
        if can_shout {
            let key = crate::input::bind_cap(self.bindings.key(crate::input::SHOUT));
            let pad = crate::input::pad_face(self.bindings.pad_button(crate::input::SHOUT));
            let cur = shell.get_shout_key();
            if cur.key.as_str() != key || cur.pad != pad {
                shell.set_shout_key(saito_ui::Hint { key: key.into(), pad, ..Default::default() });
            }
        }
        if shell.get_mic_listening() != mic_active {
            shell.set_mic_listening(mic_active);
        }
        let assist_visible = b.kind != BattleKind::Replay && !b.over && !b.covered && !b.kept && self.dialog.is_none();
        let modern_avail = assist_visible && b.modern_preset.is_some();
        let modern_active = modern_avail && b.stage.player.modern_sequence_active();
        if shell.get_modern_available() != modern_avail {
            shell.set_modern_available(modern_avail);
        }
        if modern_avail {
            let key = crate::input::bind_cap(self.bindings.key(crate::input::MODERN));
            let pad = crate::input::pad_face(self.bindings.pad_button(crate::input::MODERN));
            let cur = shell.get_modern_key();
            if cur.key.as_str() != key || cur.pad != pad {
                shell.set_modern_key(saito_ui::Hint { key: key.into(), pad, ..Default::default() });
            }
        }
        if shell.get_modern_active() != modern_active {
            shell.set_modern_active(modern_active);
        }
        // A tick can enter or leave OSS's custom screen. Match the HUD to the new frame.
        let shield = shield_shortcut(b.stage.player.battle(), b.viewer, self.settings.oss_shield_shortcut);
        if shell.get_back_special_shield() != shield {
            shell.set_back_special_shield(shield);
        }
        let back_available = assist_visible && back_special_visible(&b.game, self.settings.show_back_special, shield);
        if shell.get_back_special_available() != back_available {
            shell.set_back_special_available(back_available);
        }
        if !back_available {
            b.touch_back_special = false;
        } else {
            let charges = b.stage.player.back_special_charges() as i32;
            if shell.get_back_special_charges() != charges {
                shell.set_back_special_charges(charges);
            }
            let recharge = b.stage.player.back_special_recharge() as i32;
            if shell.get_back_special_recharge() != recharge {
                shell.set_back_special_recharge(recharge);
            }
            let key = crate::input::bind_cap(self.bindings.key(crate::input::BACK_SPECIAL));
            let pad = crate::input::pad_face(self.bindings.pad_button(crate::input::BACK_SPECIAL));
            let cur = shell.get_back_special_key();
            if cur.key.as_str() != key || cur.pad != pad {
                shell.set_back_special_key(saito_ui::Hint { key: key.into(), pad, ..Default::default() });
            }
        }
        // The custom screen by pointer: the picture takes it while the battle has the keys, pure keyboard mode is
        // off, and its screen has something to point at; keep the landscape touch pad active while open (S-016).
        let pointer = has_keys && !self.settings.keyboard_only_custom && b.stage.player.takes_pointer();
        if shell.get_screen_pointer() != pointer {
            shell.set_screen_pointer(pointer);
        }
        let hand = pointer && b.stage.player.pointer_on_target();
        if shell.get_picture_hand() != hand {
            shell.set_picture_hand(hand);
        }
        if shell.get_pad_gives_way() {
            shell.set_pad_gives_way(false);
        }
        self.touch.give_way(0);
        if let Some(net) = b.stage.player.net_status() {
            // (The bars are the library's quality, from the round trip and how steady it is; while the link
            // is down, the seconds until it gives up, or those it has been down where it never does.)
            if !shell.get_connection_shown() {
                shell.set_connection_shown(true);
            }
            let level = net.quality.map_or(0, |q| q.bars() as i32);
            if shell.get_connection_level() != level {
                shell.set_connection_level(level);
            }
            let ping = net.ping_ms.map_or(-1, |ms| ms.round() as i32);
            if shell.get_connection_ping() != ping {
                shell.set_connection_ping(ping);
            }
            let down = net.reconnecting.map_or(-1, |r| r.gives_up_in.unwrap_or(r.elapsed).as_secs() as i32);
            if shell.get_connection_down() != down {
                shell.set_connection_down(down);
            }
            // The link panel's figures, while it is open, at each sample of the round trip.
            if b.link.sample(now, &net) && shell.get_connection_open() {
                shell.set_link(b.link.figures(&net));
            }
        }
        // How it ended, told once.
        let mut event = None;
        if !b.over {
            if b.stage.player.finished() {
                b.over = true;
                event = Some(BattleEvent::Finished(b.stage.player.result()));
            } else if let Some(why) = b.stage.player.stopped() {
                let reason = b.stage.player.stop_reason().unwrap_or(StopReason::Internal);
                crate::errors::log("the battle stopped", &format_args!("{reason:?}: {why}"));
                b.over = true;
                event = Some(if reason == StopReason::Finished { BattleEvent::Finished(b.stage.player.result()) } else { BattleEvent::Stopped(reason) });
            }
            if b.over {
                b.mic.set_armed(false);
                b.shout_held = false;
                shell.set_shout_available(false);
                shell.set_mic_listening(false);
            }
        }
        let owner = b.owner;
        self.battle = Some(b);
        if asked && event.is_none() {
            self.open_menu();
        }
        (ticks, event.map(|e| (owner, e)))
    }

    /// The pointer on the battle's picture (`Shell.picture-pointer`: its kind, its button, its place in the
    /// picture in logical pixels; the mouse's and a finger's alike), to the battle's player in the frame's pixels:
    /// the local player's custom screen's (`Player::point`), while the battle has the keys and pure keyboard mode is off.
    pub fn picture_pointer(&mut self, kind: i32, button: i32, x: f32, y: f32) {
        if self.settings.keyboard_only_custom {
            return;
        }
        use saito_frontend::pointer::{PointerButton, PointerEvent, PointerKind};
        let ui = self.ui();
        let phone_app = ui.global::<saito_ui::Theme>().get_phone_app();
        let shell = ui.global::<saito_ui::Shell>();
        let (width, height) = (shell.get_picture_width(), shell.get_picture_height());
        let dialog = self.dialog.is_some();
        let Some(b) = self.battle.as_mut().filter(|b| b.playing() && !b.kept && !dialog) else { return };
        b.stage.player.set_touch_drag(phone_app);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let size = b.stage.player.renderer().frame_size();
        let kind = match kind {
            0 => PointerKind::Down,
            1 => PointerKind::Up,
            2 => PointerKind::Moved,
            3 => PointerKind::Cancel,
            _ => PointerKind::Left,
        };
        let button = match button {
            0 => PointerButton::Primary,
            1 => PointerButton::Secondary,
            2 => PointerButton::Middle,
            _ => PointerButton::Other,
        };
        let (x, y) = (x / width * size.width as f32, y / height * size.height as f32);
        b.stage.player.point(PointerEvent { kind, button, x, y });
    }

    /// Wheel or trackpad scroll on the battle's picture (`Shell.picture-scroll`),
    /// forwarded to the local player's active Tactics target list.
    pub fn picture_scroll(&mut self, x: f32, y: f32, delta_y: f32) {
        if self.settings.keyboard_only_custom {
            return;
        }
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let (width, height) = (shell.get_picture_width(), shell.get_picture_height());
        let dialog = self.dialog.is_some();
        let Some(b) = self.battle.as_mut().filter(|b| b.playing() && !b.kept && !dialog) else { return };
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let size = b.stage.player.renderer().frame_size();
        let (x, y) = (x / width * size.width as f32, y / height * size.height as f32);
        b.stage.player.scroll(x, y, delta_y);
    }

    fn fill_mobile_aspect(&self, fit: stage::Fit) -> bool {
        if self.settings.fill_window {
            return false;
        }
        let limit = self.settings.picture_size;
        if limit == 0 {
            return cfg!(any(target_os = "ios", target_os = "android"));
        }
        // A status bar can leave a landscape battle just short of the next
        // whole multiple. Use the remaining space only below the selected cap.
        if !self.scale.sideways || fit.scale >= limit {
            return false;
        }
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.get_battle_full() && shell.get_battle() != BattleKind::None
    }

    /// How the picture fits a room of `width` by `height` display pixels: `stage::fit`, held to the settings'
    /// picture size (with the window filled, the frame as wide and as tall as the room at the multiple held to).
    pub fn fit(&self, width: f32, height: f32) -> stage::Fit {
        let enhancements = self.effective_enhancements();
        let mut fit = stage::fit(width, height, self.scale.os, self.sharp, enhancements);
        if self.settings.picture_size > 0 && fit.scale > self.settings.picture_size {
            fit.scale = self.settings.picture_size;
            fit.density = fit.density.min(fit.scale);
            fit.columns = stage::columns(width, fit.scale, enhancements.fill);
            fit.rows = stage::rows(height, fit.scale, enhancements.fill);
        } else if self.fill_mobile_aspect(fit) && enhancements.fine() {
            fit.density = stage::mobile_density(width, height, self.scale.os, self.sharp, enhancements, fit);
        }
        if let Some(cap) = self.density_cap() {
            fit = stage::cap_density(fit, cap);
        }
        fit
    }

    /// Show `stage`'s picture in the room the screen's `Picture` has: presented if a tick ran or the room
    /// changed, or if another surface's picture was shown last.
    pub fn show(&mut self, stage: &mut Stage) {
        // (A frame the window doesn't draw shows nothing: the picture stays out of date for the next it does.)
        if !self.drawing {
            return;
        }
        let Some(fit) = self.room_fit(&mut stage.surface) else { return };
        let shown = stage.picture(fit);
        self.place_picture(fit, shown);
    }

    /// Show a picture of a screen's own in the room its `Picture` has (a replay's viewer): `present` draws it
    /// into the buffer it is given, a frame as large as it is given (the original's 240 by 160 but where
    /// `large`, a battle's picture: with the window filled as large as the room), when `surface` is out of date (the
    /// screen sets `surface.stale` as its picture changes) or the room changed.
    pub fn show_surface(&mut self, surface: &mut Surface, large: bool, present: impl FnOnce(saito_render::compose::Size, &mut [u32], usize, usize)) {
        if !self.drawing {
            return;
        }
        let Some(fit) = self.room_fit(surface) else { return };
        let fit = if large { fit } else { fit.original() };
        let shown = surface.picture(fit, present);
        self.place_picture(fit, shown);
    }

    /// Show a side-by-side 480×160 (two 240×160 consoles) preview in the picture room (`S-321`).
    pub fn show_surface_side_by_side(&mut self, surface: &mut Surface, present: impl FnOnce(saito_render::compose::Size, &mut [u32], usize, usize)) {
        if !self.drawing {
            return;
        }
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let factor = ui.window().scale_factor();
        let (width, height) = (shell.get_picture_room_width() * factor, shell.get_picture_room_height() * factor);
        if width < 1.0 || height < 1.0 || self.leaving() {
            return;
        }
        self.showing.show(surface);
        let enhancements = self.effective_enhancements();
        let mut fit = stage::fit_side_by_side(width, height, self.scale.os, self.sharp, enhancements);
        if self.fill_mobile_aspect(fit) && enhancements.fine() {
            fit.density = stage::mobile_density(width, height, self.scale.os, self.sharp, enhancements, fit);
        }
        if let Some(cap) = self.density_cap() {
            fit = stage::cap_density(fit, cap);
        }
        let shown = surface.picture(fit, present);
        self.place_picture(fit, shown);
    }

    /// A second, small picture over the window's one (the replay viewer's other console): `multiple` times the
    /// frame in the display's pixels, presented at the window's density as the picture is (`stage::fit`), as an
    /// image of its own, when `surface` is out of date or its size changed. Its image when there is a new one to
    /// show, and its size in the window's logical pixels; none in a frame the window doesn't draw.
    pub fn show_inset(&mut self, surface: &mut Surface, multiple: u32, present: impl FnOnce(saito_render::compose::Size, &mut [u32], usize, usize)) -> Option<(Option<slint::Image>, f32, f32)> {
        if !self.drawing {
            return None;
        }
        let factor = self.ui().window().scale_factor();
        let (width, height) = ((saito_render::compose::WIDTH as u32 * multiple) as f32, (saito_render::compose::HEIGHT as u32 * multiple) as f32);
        let mut fit = stage::fit(width, height, self.scale.os, self.sharp, self.effective_enhancements()).original();
        if let Some(cap) = self.density_cap() {
            fit = stage::cap_density(fit, cap);
        }
        let image = surface.picture(fit, present);
        Some((image, width / factor, height / factor))
    }

    /// Play samples of a screen's own this frame (a replay's viewer's: 32768 Hz, stereo), which ran `ticks` of
    /// what made them. They are mixed with the menus' sounds, as a battle's are.
    pub fn play_samples(&mut self, samples: &mut Vec<[f32; 2]>, ticks: u32) {
        self.own_samples.append(samples);
        self.own_ticks = Some(self.own_ticks.unwrap_or(0) + ticks);
    }

    /// How the picture fits the room the screen's `Picture` has, if there is one; `surface` is shown this frame
    /// (`stage::Showing`), and is to be presented anew if the window's picture is another's. None
    /// while a screen leaves: the room is still the leaving one's, and its `Picture` keeps what it showed.
    fn room_fit(&mut self, surface: &mut Surface) -> Option<stage::Fit> {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let factor = ui.window().scale_factor();
        let (width, height) = (shell.get_picture_room_width() * factor, shell.get_picture_room_height() * factor);
        if width < 1.0 || height < 1.0 || self.leaving() {
            return None;
        }
        self.showing.show(surface);
        Some(self.fit(width, height))
    }

    /// The picture's image (a new one), its size and its place in its room.
    fn place_picture(&mut self, fit: stage::Fit, shown: Option<slint::Image>) {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let factor = ui.window().scale_factor();
        let (width, height) = (shell.get_picture_room_width() * factor, shell.get_picture_room_height() * factor);
        if let Some(image) = shown {
            shell.set_picture(image);
        }
        let size = stage::display_size(fit, width, height, self.fill_mobile_aspect(fit));
        let pw = size.0 / factor;
        let ph = size.1 / factor;
        let rows = fit.rows as i32;
        if (shell.get_picture_width() - pw).abs() > 1e-3 {
            shell.set_picture_width(pw);
        }
        if (shell.get_picture_height() - ph).abs() > 1e-3 {
            shell.set_picture_height(ph);
        }
        if shell.get_picture_rows() != rows {
            shell.set_picture_rows(rows);
        }
        // In the room's middle, on the display's pixels: each of the game's pixels is one square of them. (The room
        // is placed from the safe area's corner, which is on the display's pixels: a phone's insets are whole ones.)
        let room = (shell.get_picture_room_x() * factor, shell.get_picture_room_y() * factor);
        let px = ((room.0 + (width - size.0) / 2.0).round() - room.0) / factor;
        let py = ((room.1 + (height - size.1) / 2.0).round() - room.1) / factor;
        if (shell.get_picture_x() - px).abs() > 1e-3 {
            shell.set_picture_x(px);
        }
        if (shell.get_picture_y() - py).abs() > 1e-3 {
            shell.set_picture_y(py);
        }
    }

    /// A recorder of an offline set to a new file in the replays folder, this player on `side`, both players'
    /// names by side. None if the file can't be made (why is in the log). (An online match is recorded from
    /// its agreement: the library's `Recorder::of_agreement`.)
    #[allow(dead_code)]
    pub fn recorder(&self, content: &std::sync::Arc<saito_battle::Content>, m: &saito_match::Match, seed: u32, game: &str, side: u8, names: [String; 2]) -> Option<Recorder> {
        use saito_frontend::replay::Info;
        let dir = crate::paths::replays();
        let made = (|| -> Result<Recorder, String> {
            saito_files::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let when = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let stamp = chrono::DateTime::from_timestamp(when as i64, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y%m%d-%H%M%S").to_string()).unwrap_or_default();
            let path = dir.join(format!("{stamp}-{game}.{}", saito_frontend::replay::EXTENSION));
            let file = saito_files::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let info = Info { when, names, ..Info::of(saito_frontend::replay::MatchKind::Offline, side) };
            let m = saito_match::Match { seed: Some(seed), ..m.clone() };
            Recorder::new(Box::new(std::io::BufWriter::new(file)), content, &m, &info)
        })();
        made.map_err(|why| crate::errors::log("making a replay's file", &why)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_frontend::driver::LivePlayer;
    use saito_frontend::game::Enhancements;
    use saito_frontend::player::Player;
    use saito_frontend::testing::{graphics, short_set};

    #[test]
    fn back_special_button_respects_game_controls_and_visibility_setting() {
        for game in ["exe2", "exe3", "exe4", "exe5", "exe6"] {
            assert!(back_special_visible(game, true, false), "{game}");
            assert!(!back_special_visible(game, false, false), "{game}");
        }
        for game in ["exe1", "exe45", "oss", "unknown"] {
            assert!(!back_special_visible(game, true, false), "{game}");
        }
        assert!(back_special_visible("oss", true, true));
        assert!(back_special_visible("oss", false, true));
    }

    #[test]
    fn oss_shield_shortcut_only_applies_to_the_star_player_in_battle() {
        use saito_battle::battle::mode;
        let content = saito_match::testing::oss_content();
        let builds = saito_match::build::Builds::of(&content, "oss").unwrap();
        let mut m = saito_match::Match::empty(&content, "oss").unwrap();
        m.sides = std::array::from_fn(|_| builds.new_build(&content, "").unwrap());
        builds.take_preset(&content, &mut m.sides[1], "character", "star").unwrap();
        let mut battle = saito_battle::battle::Battle::new(m.round(&content, 9), content.clone());
        battle.round.mode = mode::FIGHTING;
        assert!(!shield_shortcut(&battle, 0, true));
        assert!(!shield_shortcut(&battle, 1, false));
        assert!(shield_shortcut(&battle, 1, true));
        battle.round.mode = mode::CUSTOM;
        assert!(!shield_shortcut(&battle, 1, true));
    }

    /// A battle whose set was played to its end starts over (practice has no end): it has the keys again,
    /// from the set's first tick, and plays on; its owner will hear of its next end.
    #[test]
    fn a_set_that_ended_starts_over() {
        let content = saito_match::testing::exe6_content();
        // (A set a shot decides: the dummy has 1 HP.)
        let m = short_set::of(&content, "exe6", 7);
        let driver = LivePlayer::new(Set::of(&content, &m, 7));
        let player = Player::with(graphics(&content, 0x7FFF).renderer(Enhancements::NONE, None), None, None, Box::new(driver));
        let mut b = Battle { stage: Stage::new(player), owner: ScreenId::Practice, kind: BattleKind::Practice, game: "exe6".into(), full: true, music: BattleMusic::Picked, viewer: 0, menu: false, covered: false, over: false, kept: false, hold: Default::default(), link: Default::default(), party: Default::default(), abd_log: None, abd_records: Vec::new(), mic: saito_audio::MicMonitor::new(), mic_error_logged: false, shout_held: false, input_history: history::InputHistory::new(), input_shown: false, last_battle_held: 0, modern_preset: None, touch_modern: false, touch_back_special: false };
        let play_out = |b: &mut Battle| {
            while {
                let input = short_set::shooter(b.stage.player.battle(), 0, b.stage.player.ticks() as u32);
                if let Some(choice) = input.choice {
                    b.stage.player.choose(choice);
                }
                b.stage.player.tick(input.held)
            } {
                assert!(b.stage.player.ticks() < 30_000, "the set doesn't end");
            }
            assert!(b.stage.player.finished());
            b.stage.player.ticks()
        };
        let ticks = play_out(&mut b);
        // (As the shell leaves it once its owner has heard.)
        b.over = true;
        assert!(!b.playing());
        assert!(b.restart());
        assert!(b.playing() && !b.stage.player.finished());
        assert_eq!((b.stage.player.ticks(), b.stage.player.stopped()), (0, None));
        // The same set again, to the same end.
        assert_eq!(play_out(&mut b), ticks);
    }

    /// A frame of the shell's, as `Shell::run_battle` runs one, a tick in it: the player's `keys` (none under
    /// the menu). Whether the menu is to open (the player's START in the fight, asked of the host).
    fn frame(b: &mut Battle, keys: u16) -> bool {
        b.hold.before(b.menu, &mut b.stage.player);
        let buttons = if b.playing() { keys } else { 0 };
        b.stage.player.tick(buttons);
        b.stage.player.take_pause_requests()[b.viewer as usize] && b.playing()
    }

    /// [`frame`] with a whole input: its custom screen choice made first, as a pointer makes it.
    fn frame_input(b: &mut Battle, input: saito_battle::PlayerTick) -> bool {
        if let Some(choice) = input.choice.filter(|_| b.playing()) {
            b.stage.player.choose(choice);
        }
        frame(b, input.held)
    }

    /// Whether the fight runs, START there the menu's.
    fn fighting(b: &Battle) -> bool {
        use saito_battle::battle::{fight, mode};
        let battle = b.stage.player.battle();
        battle.round.mode == mode::FIGHTING && battle.fight.state == fight::FIGHTING && !battle.is_battle_over() && !battle.is_dimmed()
    }

    /// The clock its stage's scenery is drawn on.
    fn scenery(b: &Battle) -> saito_render::stage::StageClock {
        b.stage.player.stage_clock()
    }

    /// The menu open over `b` for `frames` frames, the player's `keys` going to the menu: the battle stands
    /// where it is (its ticks and its digest the same: no tick, no button and no cue reaches it, and the game's
    /// own pause never runs), its sound comes every frame, and its scenery moves on a frame each, the
    /// background drawn anew. The ticks it is held at.
    fn hold_for(b: &mut Battle, frames: u32, keys: u16) -> u64 {
        b.menu = true;
        made(b);
        let (ticks, digest, clock) = (b.stage.player.ticks(), b.stage.player.battle().digest(), scenery(b));
        let running = (b.stage.player.battle().round.top == saito_battle::battle::top::RUNNING) as u32;
        let (mut last, mut drawn_anew) = (b.stage.player.frame().pixels, 0);
        for n in 1..=frames {
            frame(b, keys);
            assert!((548..=549).contains(&made(b)), "frame {n}: the sound goes on");
            assert_eq!((b.stage.player.ticks(), b.stage.player.battle().digest()), (ticks, digest), "frame {n}: held");
            let moved = saito_render::stage::StageClock { background: n, field: n * running };
            assert_eq!(scenery(b), clock.ahead(moved), "frame {n}: the scenery a frame on");
            if n <= 60 {
                let now = b.stage.player.frame().pixels;
                drawn_anew += (now != last) as u32;
                last = now;
            }
        }
        assert!(b.stage.player.battle().paused_by().is_none(), "the game's own pause never runs");
        assert!(drawn_anew >= frames.min(60) / 3, "the background drawn anew ({drawn_anew} of {} frames, mode {:#x})", frames.min(60), b.stage.player.battle().round.mode);
        ticks
    }

    /// RESUME after [`hold_for`]: the battle goes on from the tick it was held at, and its background a frame
    /// on from where the hold left it, no jump back.
    fn resume(b: &mut Battle) {
        b.menu = false;
        let (ticks, clock) = (b.stage.player.ticks(), scenery(b));
        frame(b, 0);
        assert_eq!(b.stage.player.ticks(), ticks + 1, "on from the tick it was held at");
        assert_eq!(scenery(b).background, clock.background + 1, "the background on from where the hold left it");
    }

    /// The practice menu holds its battle wherever it opens. On the custom screen: no tick steps it, nothing
    /// is chosen (neither side's), its sound goes on and its scenery moves. Mid-fight the same: the player's
    /// own START (the host's, the game's own pause never running) asks for the menu, and under it nothing of the
    /// fight moves while the sound and the scenery go on; RESUME goes on where it was. Starting over leaves
    /// nothing held.
    #[test]
    fn a_battle_held_under_the_menu_on_the_custom_screen_and_mid_fight() {
        let content = saito_match::testing::exe6_content();
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        let opponent = saito_frontend::driver::Opponent { in_fight: saito_frontend::driver::InFight::AttacksAtRandom, ..Default::default() };
        use saito_battle::battle::mode;
        let mut b = practice(&content, &m, 11, opponent);
        // Onto the custom screen, a chip picked; the menu opened there: held, both screens' cursors and choices
        // as they were (the dummy's presses held too).
        let choosing = |b: &Battle| {
            let battle = b.stage.player.battle();
            battle.round.mode == mode::CUSTOM && battle.custom.sides.iter().all(|s| s.screen.as_ref().is_some_and(|s| s.phase == saito_battle::custom::Phase::Choosing))
        };
        while !choosing(&b) {
            assert!(!frame(&mut b, 0) && b.stage.player.ticks() < 3000);
        }
        // (A chip picked, as the player's screen takes it, and the menu opened on the frame it shows: the dummy
        // chooses its own chip and OK a choice every other tick, so it is still choosing then.)
        let picked = |b: &Battle| b.stage.player.battle().custom.sides[0].screen.as_ref().is_some_and(|s| s.selected > 0);
        frame(&mut b, saito_battle::input::keys::A);
        while !picked(&b) {
            assert!(!frame(&mut b, 0) && b.stage.player.ticks() < 3000);
        }
        let chosen = |b: &Battle| {
            let (battle, layers) = (b.stage.player.battle(), b.stage.player.layers());
            [0, 1].map(|side| {
                let cursor = layers[side].map(|l| l.cursor);
                battle.custom.sides[side].screen.as_ref().map(|s| (cursor, s.selected, s.slots.iter().map(|slot| slot.state).collect::<Vec<_>>()))
            })
        };
        let before = chosen(&b);
        // (The player's buttons are the menu's.)
        hold_for(&mut b, 240, saito_battle::input::keys::A | saito_battle::input::keys::START);
        assert!(choosing(&b), "held on the custom screen");
        assert_eq!(chosen(&b), before, "nothing chosen, neither side");
        resume(&mut b);
        assert!(!b.stage.player.held());
        while !fighting(&b) {
            let input = saito_frontend::driver::bot_tick(b.stage.player.battle(), 0, b.stage.player.ticks() as u32);
            assert!(!frame_input(&mut b, input) && b.stage.player.ticks() < 3000);
        }
        for _ in 0..90 {
            let keys = saito_battle::input::keys::B * (b.stage.player.ticks() % 2 == 0) as u16;
            frame(&mut b, keys);
        }
        // (A dimming chip the dummy used is let run out: START is asked for in the fight itself.)
        while !fighting(&b) {
            assert!(!frame(&mut b, 0) && b.stage.player.ticks() < 3000);
        }
        // The player's own START asks for the menu: the host's, nothing of the game's paused.
        let fight = |b: &Battle| {
            let battle = b.stage.player.battle();
            // (The two navis as they stand, to the field.)
            let navis = [0, 1].map(|side| {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                battle.player_actor(side).map(|a| battle.actors.get(a).hash(&mut h));
                h.finish()
            });
            (battle.sides.map(|s| s.gauge), battle.round.battle_time, navis)
        };
        let asked = (0..3).map(|_| frame(&mut b, saito_battle::input::keys::START)).any(|asked| asked);
        assert!(asked && b.stage.player.battle().paused_by().is_none() && fighting(&b));
        let held = fight(&b);
        hold_for(&mut b, 300, saito_battle::input::keys::A);
        assert_eq!(fight(&b), held, "nothing of the fight moved");
        // RESUME: the fight goes on from where it was.
        resume(&mut b);
        for _ in 0..60 {
            frame(&mut b, 0);
        }
        assert_ne!(fight(&b), held, "the fight runs again");
        // Starting over from the menu: from its start, nothing held.
        b.menu = true;
        frame(&mut b, 0);
        assert!(b.stage.player.held());
        b.menu = false;
        assert!(b.restart());
        assert_eq!((b.stage.player.held(), b.stage.player.ticks()), (false, 0));
        assert!(!frame(&mut b, 0) && b.stage.player.ticks() == 1);
    }

    /// A practice set put in place of the one playing (Practice's Arena or Background row changed:
    /// `LivePlayer::play_set`) starts over on its place under the open menu, as RESTART starts a set: the
    /// battle steps through the round's opening with no buttons, its sound going on, and waits on the custom
    /// screen; every round of it is on that place.
    #[test]
    fn under_the_menu_a_set_starts_over_on_another_place() {
        use saito_battle::battle::mode;
        let content = saito_match::testing::exe6_content();
        let mut m = short_set::of(&content, "exe6", 7);
        let mut b = practice(&content, &m, 7, Default::default());
        for _ in 0..400 {
            frame(&mut b, 0);
        }
        b.menu = true;
        frame(&mut b, 0);
        let stage = *saito_match::link_battle_stages(&content, "exe6").last().unwrap();
        let background = saito_match::ids::backgrounds(&content, "exe6").last().unwrap().to_string();
        let place = saito_match::RoundSettings { stage: Some(stage), background: Some(background.clone()) };
        m.rounds.iter_mut().for_each(|r| *r = place.clone());
        let first = m.round(&content, 7);
        let folders = [0, 1].map(|side| m.sides[side].folder(&content).saved().unwrap());
        assert_ne!(b.stage.player.battle().setup.settings.stage, stage, "(another place before)");
        b.stage.player.live_mut().unwrap().play_set(Set::new(content.clone(), first, folders));
        assert!(b.restart());
        let background = saito_match::ids::background(&content, "exe6", &background).unwrap();
        let setup = &b.stage.player.battle().setup;
        assert_eq!((setup.settings.stage, setup.settings.background, b.stage.player.ticks()), (stage, background, 0));
        assert!(setup.later_stages.iter().all(|s| (s.stage, s.background) == (stage, background)), "every round there");
        made(&mut b);
        let mut frames = 0;
        while b.stage.player.battle().round.mode != mode::CUSTOM {
            frame(&mut b, saito_battle::input::keys::A);
            assert!((548..=549).contains(&made(&mut b)), "frame {frames}: the sound goes on");
            frames += 1;
            assert!(frames < 1000, "the custom screen never came");
        }
        held_from_its_custom_screen(&mut b);
    }

    /// Under the menu, a practice battle in its round's opening steps on to its custom screen, and is held as
    /// the screen begins: for ten seconds of frames no tick steps it (its ticks and its digest the same), while
    /// its sound comes every frame and its scenery moves. Then the menu closes, and it goes on from the tick it
    /// was held at: the screen comes in. The ticks it was held at, and the battle as it was held.
    fn held_from_its_custom_screen(b: &mut Battle) -> (u64, saito_battle::battle::Battle) {
        use saito_battle::battle::mode;
        let up = |b: &Battle| b.stage.player.battle().round.mode == mode::CUSTOM;
        let mut frames = 0;
        while !up(b) {
            frame(b, saito_battle::input::keys::A);
            frames += 1;
            assert!(frames < 1000, "the custom screen never came");
        }
        // (The frame it began on, and the next, which finds it begun.)
        frame(b, 0);
        let screen = |b: &Battle| b.stage.player.battle().custom.sides[0].screen.as_ref().map(|s| s.phase.chooses());
        assert_ne!(screen(b), Some(true), "held before the screen is in");
        let was = b.stage.player.battle().clone();
        // (The player's buttons are the menu's.)
        let ticks = hold_for(b, 600, saito_battle::input::keys::A | saito_battle::input::keys::START);
        assert!(up(b), "on the custom screen");
        // RESUME: on from there, the screen coming in.
        resume(b);
        for _ in 0..30 {
            frame(b, 0);
        }
        assert_eq!(screen(b), Some(true), "the screen in");
        (ticks, was)
    }

    /// A practice set of `m`'s whose first round `edit` changes (a NaviCust bug given), with sound.
    fn practice_edited(content: &std::sync::Arc<saito_battle::Content>, m: &saito_match::Match, seed: u32, edit: impl FnOnce(&mut saito_battle::setup::RoundSetup)) -> Battle {
        let mut first = m.round(content, seed);
        edit(&mut first);
        let folders = [0, 1].map(|side| m.sides[side].folder(content).saved().unwrap());
        let driver = LivePlayer::against(Set::new(content.clone(), first, folders), Default::default(), seed as u64);
        battle_of(content, driver)
    }

    /// A practice battle of what `driver` plays, as the shell has one, with sound, drawn on a background that
    /// scrolls (`testing::scrolling_background`).
    fn battle_of(content: &std::sync::Arc<saito_battle::Content>, driver: LivePlayer) -> Battle {
        let mut graphics = graphics(content, 0x7FFF);
        saito_frontend::testing::scrolling_background(&mut graphics);
        let audio = saito_frontend::testing::audio(content);
        let player = Player::with(graphics.renderer(Enhancements::NONE, None), None, Some(audio), Box::new(driver));
        Battle { stage: Stage::new(player), owner: ScreenId::Practice, kind: BattleKind::Practice, game: content.game().into(), full: true, music: BattleMusic::Picked, viewer: 0, menu: false, covered: false, over: false, kept: false, hold: Default::default(), link: Default::default(), party: Default::default(), abd_log: None, abd_records: Vec::new(), mic: saito_audio::MicMonitor::new(), mic_error_logged: false, shout_held: false, input_history: history::InputHistory::new(), input_shown: false, last_battle_held: 0, modern_preset: None, touch_modern: false, touch_back_special: false }
    }

    #[test]
    fn exe45_practice_preview_keeps_the_tactics_window_off_the_field_until_resume() {
        use saito_battle::tactics::TacticsPhase;

        let content = saito_match::testing::exe45_content();
        let m = saito_match::pick::live(&content, "exe45", 11, None).unwrap();
        let mut b = practice(&content, &m, 11, Default::default());
        // A distinctive solid header makes even the first sliver of the opening window visible.
        let mut graphics = graphics(&content, 0x7FFF);
        let window = std::sync::Arc::make_mut(&mut graphics.bundle).hud.tactics.get_or_insert_default();
        window.window_tiles.pixels = vec![1; 64];
        window.window_palette[1] = 0x51AF;
        window.header_map = vec![Default::default(); 18];
        b.stage.player.renderer().set_graphics(graphics.game_graphics());
        let visible = |b: &mut Battle| b.stage.player.frame().pixels.contains(&0x51AF);
        b.menu = true;
        for start in 0..2 {
            if start == 1 {
                assert!(b.restart());
            }
            for _ in 0..400 {
                frame(&mut b, 0);
                if b.stage.player.battle().tactics.is_some() {
                    break;
                }
            }
            assert!(b.stage.player.battle().tactics.is_some());
            assert!(!visible(&mut b), "first frame before the hold");
            let tick = b.stage.player.ticks();
            frame(&mut b, 0);
            assert_eq!(b.stage.player.ticks(), tick);
            assert!(!visible(&mut b), "held preview");
            resume(&mut b);
            assert!(visible(&mut b), "opening animation after resume");
            for _ in 0..10 {
                frame(&mut b, 0);
            }
            assert_eq!(b.stage.player.battle().tactics.as_ref().unwrap().sides[0].phase, TacticsPhase::Target);
            assert!(visible(&mut b));
            assert!(!b.stage.player.renderer().tactics_targets().is_empty());
            b.menu = true;
            frame(&mut b, 0);
            assert!(visible(&mut b), "pausing a running session preserves the window");
        }
    }

    /// A practice session of Practice's own, as the editor's PRACTICE starts one: the menu open before the battle's
    /// first tick (`BattleEvent::Started`). The battle steps through its round's opening (at its first tick the
    /// field isn't drawn yet and no music plays) and is held from its custom screen: no tick steps it while the
    /// menu is open, so the custom screen's HP drain (the user: "pause at start doesn't seem to stop custom hp
    /// drain") takes nothing; RESUME goes on from there, and the drain drains again. The same after EDIT's
    /// return (a session started again, the menu open as it starts) and a Dummy's build changed under the menu
    /// (the set started over: `under_the_menu_a_set_starts_over_on_another_place` for an arena).
    #[test]
    fn a_practice_opened_with_its_menu_is_held_from_its_custom_screen() {
        let content = saito_match::testing::exe6_content();
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        // (The custom screen's HP bug at its quickest: a point every 2 ticks.)
        let mut b = practice_edited(&content, &m, 11, |first| first.navi_stats[0].bugs.custom_drain = 7);
        let hp = |b: &Battle| {
            let battle = b.stage.player.battle();
            battle.player(0).map(|r| battle.objects.get(r).hp)
        };
        b.menu = true;
        assert_eq!(b.stage.player.ticks(), 0);
        let (ticks, was) = held_from_its_custom_screen(&mut b);
        let full = was.player(0).map(|r| (was.objects.get(r).hp, was.objects.get(r).max_hp));
        assert!(ticks > 0 && full.is_some_and(|(hp, max)| hp == max), "(it stepped through the opening, and nothing drained there: {full:?})");
        assert!(hp(&b) < full.map(|(hp, _)| hp), "the drain drains once the menu closes: {:?} of {full:?}", hp(&b));
        // Started over under the menu (a Dummy's build changed): the same again.
        b.menu = true;
        frame(&mut b, 0);
        assert!(b.restart());
        assert_eq!(held_from_its_custom_screen(&mut b).0, ticks, "the same opening, held at the same tick");
    }

    /// Mid-fight, START opens the menu and the NaviCust's HP bug takes nothing under it, in EXE6 and in EXE4
    /// alike (EXE4's own pause drains it: the game's pause no longer holds a practice battle).
    #[test]
    fn under_the_menu_mid_fight_the_hp_bug_waits() {
        use saito_frontend::driver::bot_tick;
        for content in [saito_match::testing::exe6_content(), saito_match::testing::exe4_content()] {
            let game = content.game().to_string();
            let m = saito_match::pick::live(&content, &game, 11, None).unwrap();
            let mut b = practice_edited(&content, &m, 11, |first| first.navi_stats[0].bugs.hp_drain = 7);
            let hp = |b: &Battle| {
                let battle = b.stage.player.battle();
                battle.player(0).map(|r| battle.objects.get(r).hp)
            };
            while !fighting(&b) {
                let input = bot_tick(b.stage.player.battle(), 0, b.stage.player.ticks() as u32);
                frame_input(&mut b, input);
                assert!(b.stage.player.ticks() < 3000, "{game}");
            }
            let fought = hp(&b);
            for _ in 0..60 {
                frame(&mut b, 0);
            }
            assert!(hp(&b) < fought, "{game}: (it drains in the fight)");
            // The player's own START: the menu.
            let asked = (0..3).map(|_| frame(&mut b, saito_battle::input::keys::START)).any(|asked| asked);
            assert!(asked, "{game}: START asks for the menu");
            let held = hp(&b);
            hold_for(&mut b, 600, saito_battle::input::keys::A);
            assert_eq!(hp(&b), held, "{game}: nothing drained under the menu");
            resume(&mut b);
            for _ in 0..120 {
                frame(&mut b, 0);
            }
            assert!(hp(&b) < held, "{game}: and drains again after");
        }
    }

    /// A practice set put on another background (Practice's Background row changed: `Player::set_backgrounds`)
    /// goes on where it is: no start over, the arena the same, the battle drawn on the new background; and
    /// since no tick reads a round's background, it steps as the battle without the change does, its digest
    /// the same but for the background its setup says (and the rounds after on it too). The same with another
    /// game's background (the background pool's).
    #[test]
    fn on_another_background_the_battle_goes_on() {
        let content = saito_match::testing::exe6_content();
        // (The last of the game's, and one of another game's.)
        let own = saito_match::ids::backgrounds(&content, "exe6").last().unwrap().to_string();
        for background in [own, "exe4:acdc-area".to_string()] {
            on_another_background(&content, &background);
        }
    }

    fn on_another_background(content: &std::sync::Arc<saito_battle::Content>, background: &str) {
        let content = content.clone();
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        let opponent = saito_frontend::driver::Opponent { in_fight: saito_frontend::driver::InFight::AttacksAtRandom, ..Default::default() };
        let (mut a, mut b) = (practice(&content, &m, 11, opponent), practice(&content, &m, 11, opponent));
        let keys = |tick: u64| if tick % 37 < 3 { saito_battle::input::keys::A } else if tick % 11 == 0 { saito_battle::input::keys::B } else { 0 };
        let step = |x: &mut Battle| {
            let t = x.stage.player.ticks();
            x.stage.player.tick(keys(t));
        };
        for _ in 0..900 {
            step(&mut a);
            step(&mut b);
        }
        let (was, ticks) = (b.stage.player.battle().setup.clone(), b.stage.player.ticks());
        // The set on another background, named by every round.
        let mut other = m.clone();
        other.rounds.iter_mut().for_each(|r| r.background = Some(background.to_string()));
        let first = other.round(&content, 11);
        let folders = [0, 1].map(|side| other.sides[side].folder(&content).saved().unwrap());
        assert!(b.stage.player.set_backgrounds(Set::new(content.clone(), first, folders)));
        let id = saito_match::ids::background(&content, "exe6", background).unwrap();
        let now = &b.stage.player.battle().setup;
        assert_ne!(was.settings.background, id, "(another background before)");
        assert_eq!((now.settings.stage, now.settings.background, b.stage.player.ticks()), (was.settings.stage, id, ticks), "no start over, the arena the same");
        assert!(now.later_stages.iter().zip(&was.later_stages).all(|(n, w)| n.stage == w.stage && n.background == id), "the rounds after on it");
        for _ in 0..1200 {
            step(&mut a);
            step(&mut b);
        }
        let mut seen = b.stage.player.battle().clone();
        assert_ne!(seen.digest(), a.stage.player.battle().digest(), "(the setup says the new background)");
        seen.setup.settings.background = a.stage.player.battle().setup.settings.background;
        seen.setup.later_stages.clone_from(&a.stage.player.battle().setup.later_stages);
        assert_eq!(seen.digest(), a.stage.player.battle().digest(), "stepped as the battle without the change");
    }

    /// A practice battle of `m`'s (its START the host's, as Practice's set has it), with sound, the dummy as
    /// given.
    fn practice(content: &std::sync::Arc<saito_battle::Content>, m: &saito_match::Match, seed: u32, opponent: saito_frontend::driver::Opponent) -> Battle {
        let first = m.round(content, seed);
        let folders = [0, 1].map(|side| m.sides[side].folder(content).saved().unwrap());
        battle_of(content, LivePlayer::against(Set::new(content.clone(), first, folders), opponent, seed as u64))
    }

    /// The dummy that fights, plugged in as Practice plugs it (its Action Fights at Hard, its custom screen the AI's,
    /// on the weights `SAITO_AI_WEIGHTS` names: those to publish, the publishing step's check, `saito_ai.publish`):
    /// against a player who only gets through their custom screen, it takes HP away, the battle stepped as the shell
    /// steps a practice battle once its chips' fingerprints are made (made here on threads of their own, kept
    /// nowhere). Not run unless asked (`--ignored`): no trained weights are in the repository.
    #[cfg(feature = "ai")]
    #[test]
    #[ignore]
    fn the_dummy_that_fights_takes_hp_away() {
        use saito_battle::battle::mode;
        use saito_frontend::driver::{InFight, OnCustomScreen, Opponent, bot_tick};
        let content = saito_match::testing::exe6_content();
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        let opponent = Opponent { in_fight: InFight::Ai, on_custom_screen: OnCustomScreen::Ai };
        let mut b = practice(&content, &m, 11, opponent);
        let live = b.stage.player.live_mut().expect("live play");
        let plugged = crate::screens::practice::ai::plug(live, opponent, 2, 11, None, None, || {
            let path = std::env::var("SAITO_AI_WEIGHTS").expect("SAITO_AI_WEIGHTS: the weights to check");
            saito_training::ai::Arriving::arrived(saito_training::net::Net::from_safetensors(&std::fs::read(path).unwrap()).map(std::sync::Arc::new))
        })
        .expect("plugged in");
        assert_eq!(plugged.level, 2);
        // (The fingerprints of both folders' chips, made before the battle steps: the shell's frames go on while
        // they are made, the dummy waiting on its custom screen.)
        let net = plugged.net.as_ref().expect("EXE6 network-backed AI");
        let fingerprints = &net.fingerprints;
        let made = std::time::Instant::now();
        while fingerprints.status() != saito_training::ai::Status::Ready {
            assert!(!matches!(fingerprints.status(), saito_training::ai::Status::Failed(_)), "{:?}", fingerprints.status());
            assert!(made.elapsed().as_secs() < 300, "the fingerprints weren't made: {:?}", fingerprints.status());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let hp = |b: &Battle| {
            let battle = b.stage.player.battle();
            battle.player(0).map(|r| (battle.objects.get(r).hp, battle.objects.get(r).max_hp))
        };
        for _ in 0..3600 {
            let battle = b.stage.player.battle();
            let input = if battle.round.mode == mode::CUSTOM { bot_tick(battle, 0, b.stage.player.ticks() as u32) } else { Default::default() };
            frame_input(&mut b, input);
            assert_eq!(net.stopped.why(), None);
            if hp(&b).is_some_and(|(hp, max)| hp < max) {
                return;
            }
        }
        panic!("in 60 seconds the dummy took no HP away: {:?}", hp(&b));
    }

    /// The samples a frame made.
    fn made(b: &mut Battle) -> usize {
        let mut samples = Vec::new();
        b.stage.player.take_samples(&mut samples);
        samples.len()
    }

    /// The menu opened in a dimming: the battle is held where it stands as anywhere, nothing of it changing
    /// while its sound comes every frame and its scenery moves, and goes on from there as the menu closes; the
    /// same at a round's end, after which the next round's custom screen comes.
    #[test]
    fn held_in_a_dimming_and_at_a_rounds_end() {
        use saito_battle::battle::{fight, mode};
        use saito_frontend::driver::{InFight, OnCustomScreen, Opponent, bot_tick};
        let content = saito_match::testing::exe6_content();
        let opponent = Opponent { in_fight: InFight::AttacksAtRandom, on_custom_screen: OnCustomScreen::PicksFirst };
        // A dimming: play until one begins (the player shooting and using a chip now and then, the dummy at
        // random).
        let m = saito_match::pick::live(&content, "exe6", 11, None).unwrap();
        let mut b = practice(&content, &m, 11, opponent);
        let pressed = |tick: u32| match tick % 41 {
            0 | 1 => saito_battle::input::keys::A,
            n if n % 9 < 2 => saito_battle::input::keys::B,
            _ => 0,
        };
        let dimmed = |b: &Battle| {
            let battle = b.stage.player.battle();
            battle.round.mode == mode::FIGHTING && battle.fight.state == fight::FIGHTING && battle.is_dimmed()
        };
        while !dimmed(&b) {
            let battle = b.stage.player.battle();
            let tick = b.stage.player.ticks() as u32;
            let input = if battle.round.mode == mode::CUSTOM { bot_tick(battle, 0, tick) } else { saito_battle::PlayerTick::buttons(pressed(tick)) };
            assert!(!frame_input(&mut b, input) && tick < 30_000, "no dimming came");
        }
        hold_for(&mut b, 300, saito_battle::input::keys::A);
        assert!(dimmed(&b), "held in the dimming");
        resume(&mut b);
        let ticks = b.stage.player.ticks();
        let mut frames = 0;
        while dimmed(&b) {
            frame(&mut b, 0);
            frames += 1;
            assert!(frames < 1500, "the dimming never ended");
        }
        assert_eq!(b.stage.player.ticks(), ticks + frames, "on from where it was held");

        // A round's end: a set a shot decides, the menu opened as the round is decided.
        let m = saito_frontend::testing::short_set::of(&content, "exe6", 7);
        let mut b = practice(&content, &m, 7, Opponent::default());
        let decided = |b: &Battle| {
            let battle = b.stage.player.battle();
            battle.round.mode == mode::FIGHTING && battle.is_battle_over()
        };
        while !decided(&b) {
            let input = saito_frontend::testing::short_set::shooter(b.stage.player.battle(), 0, b.stage.player.ticks() as u32);
            assert!(!frame_input(&mut b, input) && b.stage.player.ticks() < 5000, "the round wasn't decided");
        }
        hold_for(&mut b, 300, saito_battle::input::keys::START);
        resume(&mut b);
        let mut frames = 0;
        while b.stage.player.battle().round.mode != mode::CUSTOM {
            frame(&mut b, 0);
            frames += 1;
            let battle = b.stage.player.battle();
            assert!(frames < 2000, "the next round's custom screen never came: mode {:#x} fight {:#x} round {} top {:#x} ticks {} stopped {:?}", battle.round.mode, battle.fight.state, battle.round.round, battle.round.top, b.stage.player.ticks(), b.stage.player.stopped());
        }
        assert_eq!(b.stage.player.battle().round.round, 2, "the next round's");
    }

    #[test]
    fn online_input_display_shows_live_buttons_only_without_history() {
        use saito_battle::input::keys;
        let content = saito_match::testing::exe6_content();
        let m = saito_frontend::testing::short_set::of(&content, "exe6", 7);
        let mut b = practice(&content, &m, 7, saito_frontend::driver::Opponent::default());
        b.kind = BattleKind::Online;

        // First frame with display on and B+Down held: updates shown + held, keeps history empty.
        assert_eq!(b.step_input_display(true, true, keys::B | keys::DOWN, 3), (Some(true), Some(keys::B | keys::DOWN), false));
        assert!(b.input_history.ui_items().is_empty());

        // Same inputs next frame: no redundant held update, still no history.
        assert_eq!(b.step_input_display(true, true, keys::B | keys::DOWN, 1), (None, None, false));
        assert!(b.input_history.ui_items().is_empty());

        // Menu/dialog covers keys: clears held mask cleanly.
        assert_eq!(b.step_input_display(true, false, keys::A, 1), (None, Some(0), false));
        assert!(b.input_history.ui_items().is_empty());

        // Preference turns Off while keys are held: hides display and keeps held cleared.
        assert_eq!(b.step_input_display(false, true, keys::A, 1), (Some(false), None, false));
        assert_eq!(b.step_input_display(true, true, keys::A, 1), (Some(true), Some(keys::A), false));
        assert_eq!(b.step_input_display(false, true, keys::A, 1), (Some(false), Some(0), false));
        assert!(b.input_history.ui_items().is_empty());
    }

    #[test]
    fn practice_input_display_records_history_and_mobile_defaults_collapsed() {
        use saito_battle::input::keys;
        let content = saito_match::testing::exe6_content();
        let m = saito_frontend::testing::short_set::of(&content, "exe6", 7);
        let mut b = practice(&content, &m, 7, saito_frontend::driver::Opponent::default());
        b.kind = BattleKind::Practice;

        assert_eq!(b.step_input_display(true, true, keys::B | keys::DOWN, 4), (Some(true), None, true));
        let items = b.input_history.ui_items();
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].dir.as_str(), items[0].buttons.as_str(), items[0].frames), ("↓", "B", 4));

        assert!(default_inputs_expanded(false, false));
        assert!(!default_inputs_expanded(true, false));
        assert!(!default_inputs_expanded(false, true));
        assert!(!default_inputs_expanded(true, true));
    }
}
