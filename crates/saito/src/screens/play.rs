//! Play (docs/design/app-ui.md §6: "Play", "In an online match", "After a match"): the player's builds, and
//! online play.
//!
//! The player's builds of the selected game are here (`list`: + NEW BUILD over them, whose dialog also starts one
//! from a save file; the chosen one's overview beside them with EDIT, which opens it in Builds' editor, and ⋯, its
//! menu of DUPLICATE, RENAME and DELETE). The player picks one and practices with it (the editor's PRACTICE), or
//! makes a link with it: HOST makes an invite (a room of the signaling server, whose code the server picks), JOIN
//! joins one by the code typed, and DIRECT CONNECT's dialog hosts directly (this machine listening on a UDP port)
//! or joins a direct host by its address. From the moment an invite is out (or this machine hosts) Play shows the
//! lobby: while the host waits for the other player, the other player's place has the invite's code, a practice
//! session runs in the player's own (`crate::screens::practice`'s, with this screen's rows in its menu), and the
//! match's settings are already the host's to set (`Play::waiting`, which the lobby starts on). Once the link is
//! open the two are in the lobby proper (`session`: one `Lobby` a link, for as long as they stay together): the
//! match's shared settings, the host's to change, each one's ready mark, the connection's quality. Both ready,
//! the match is agreed and made ready behind the shell's two cards, each side saying how far it is; both loaded,
//! it starts. When its set is over, saito's
//! result shows over the picture (`MatchResult`) until the player goes on; when it is, or one of them leaves the
//! match, both are back in the lobby on the same link, neither waiting on the other's result.
//!
//! What goes wrong is said as its typed kind's sentence (`crate::errors`): a field's problem in the space
//! reserved beside it, a failure that ends what the player was doing as the shell's dialog. A build's name is
//! this machine's alone: nothing here sends it.

mod list;
mod session;
mod spectate;
pub(crate) mod stage;
// (The screenshot pass's second player is the `tour` feature's; without it Play hears nothing of it.)
#[cfg(any(test, feature = "tour"))]
#[cfg_attr(not(feature = "tour"), allow(dead_code, unused_imports))]
pub mod tour;
#[cfg(not(any(test, feature = "tour")))]
mod tour {
    //! A build without the screenshot pass: nothing of it is there (`tour.rs` is the pass's).
    use super::session::Net;
    use crate::shell::Shell;
    use saito_battle::Content;
    use saito_match::Side;
    use std::sync::Arc;
    use web_time::Instant;

    pub fn net() -> Option<Net> {
        None
    }

    pub fn builds(_still: bool, _content: &Arc<Content>, _game: &str) -> Option<Vec<(String, Side)>> {
        None
    }

    pub fn entropy() -> Option<u64> {
        None
    }

    pub fn steady_ping(_still: bool) -> Option<(i32, i32)> {
        None
    }

    pub fn frame(_shell: &mut Shell, _now: Instant) {}

    pub fn heard(_now: Instant, _datagrams: usize, _down: bool) {}
}

use crate::battle::{BattleEvent, BattleStart, Play as Played};
use crate::builds::{self, overview, shelf, words};
use crate::rulesets::page::{self as rules_page, Outcome, Page as RulesPage};
use crate::rulesets::{self, Pickable};
use list::{MenuAction, Naming};
use crate::errors::UserError;
use crate::games::Names;
use i_slint_backend_winit::winit::event::MouseButton;
use i_slint_backend_winit::winit::keyboard::KeyCode;
use crate::input::{Action, KeyPress, Scroll, bind_cap, button_index, pad_cap, pad_face};
use crate::nav::Key;
use crate::screens::{Screen, ScreenId, practice, settings};
use crate::shell::{Dialog, Shell};
use crate::sound::Cue;
use saito_gamepad::Button;
use saito_battle::{BattleResult, ContentHash};
use saito_battle::input::keys;
use saito_frontend::driver::{Driver, StopReason};
use saito_frontend::lobby::{Agreement, Settings};
use saito_frontend::netplay::{NetOptions, NetPlayer};
use saito_frontend::player::FRAME_RATE;
use saito_frontend::replay::Recorder;
use saito_match::Side;
use saito_match::check::Problem;
use saito_match::ruleset::Rulesets;
use saito_signaling::spectate::{RoomMeta, RoomStage, RoomSummary, Visibility};
use saito_signaling::{ALPHABET, CODE_LENGTH};
use saito_ui::{BattleKind, BuildSheet, Hint, LobbyNote, MatchOutcome, MatchPage, PadButton, PlayBuild, PlayControl, PlayPart, PlayView, RoomEntry, StageRoundEntry, VersusCard};
use session::{Net, Session, Stands, Way};
use spectate::{DELAY_PRESETS, DirectoryClient, HostPublisher, WatchSession, WatchUpdate};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

/// How long a match stays on screen once its set is over, before the player is back in the lobby, where saito
/// shows no result of its own (a set that ended some other way than won, lost or drawn). The game shows the
/// result itself, in its own way, before the set is over for the engine: the picture has faded out by then, so
/// this is a beat, not the time the result is read in.
const RESULT_SHOWN: Duration = Duration::from_millis(500);

/// How long saito's result stays, once its set is over, before the player goes on to the lobby by themselves.
const RESULT_STAYS: Duration = Duration::from_secs(6);

/// The result's numbers tick with the game's cursor sound, at most this often (the time's hundredths tick
/// every frame).
const TICK_SPACING: Duration = Duration::from_millis(45);

/// The round wins a match's set may be first to: 1 (a single battle) to `saito_match::MAX_FIRST_TO`, 2 (the
/// original's triple battle) unless the player last played another.
const FIRST_TO: std::ops::RangeInclusive<u8> = 1..=saito_match::MAX_FIRST_TO;

/// The tag this screen hears of its rows in the practice menu by (`Screen::answered`).
const WAIT_ROWS: &str = "play.wait";

/// The tag of the question Esc in the lobby asks (`Screen::answered`: 1 is LEAVE).
const LEAVE_LOBBY: &str = "play.leave";

/// What the settings remember for Play: the match's settings as this player last set them hosting (the user: "the
/// host should remember their last match settings"; the ruleset is the one their build is made for, §2.73), and
/// the build last chosen, by game.
const REMEMBERED_FIRST_TO: &str = "play.first-to";
const REMEMBERED_OPEN_SETUPS: &str = "play.open-setups";
/// The Custom timer's seconds, or "unlimited".
const REMEMBERED_CUSTOM_TIME: &str = "play.custom-time";
const REMEMBERED_SPECTATE_VISIBILITY: &str = "play.spectate-visibility";
const REMEMBERED_SPECTATE_DELAY: &str = "play.spectate-delay";
const REMEMBERED_WATCH_INPUTS: &str = "play.watch-inputs";
const REMEMBERED_RANDOM_BATTLE: &str = "play.random-battle";
const REMEMBERED_SUN_ENABLED: &str = "play.sun-enabled";
const REMEMBERED_DS_SHOUT_MAX_ONLY: &str = "play.ds-shout-max-only";
const REMEMBERED_CUT_IN_ENABLED: &str = "play.cut-in-enabled";
const REMEMBERED_PRISM_FLASH: &str = "play.prism-flash";
const REMEMBERED_BALLOON_999: &str = "play.balloon-999";
const REMEMBERED_DIMMING_COUNTER: &str = "play.dimming-counter";
const REMEMBERED_STAGE_WEIGHT_CLASS: &str = "play.stage-weight-class";
const REMEMBERED_TOURNAMENT_INTRO: &str = "play.tournament-intro";
const UNLIMITED: &str = "unlimited";

fn remembered_abd_mode(game: &str) -> String {
    format!("play.abd-mode.{game}")
}

fn remembered_abd_cap(game: &str) -> String {
    format!("play.abd-cap.{game}")
}

/// Build the `CsProbEntry` model for `game`'s ChargeShot Addition probability fix dialog.
pub(crate) fn cs_prob_items(shell: &Shell, game: &str, fix: saito_match::CsProbFix) -> ModelRc<saito_ui::CsProbEntry> {
    let entries = saito_match::cs_prob_fix::effects(game);
    let ready = shell.games.ready(game);
    let graphics = ready.as_ref().map(|r| r.graphics(shell.i18n.code));
    let names = ready.as_ref().zip(graphics.as_ref()).map(|(r, g)| Names::of(r.content(), g));
    let items: Vec<saito_ui::CsProbEntry> = entries
        .iter()
        .map(|e| {
            let key = e.locale_key();
            let name = names
                .as_ref()
                .and_then(|n| n.text(crate::builds::cards::TABLE, &key))
                .unwrap_or_else(|| e.variant_id.to_string());
            saito_ui::CsProbEntry {
                name: name.into(),
                prob: (if e.rare { "12.5%" } else { "50%" }).into(),
                fixed: fix.has(e.bit),
            }
        })
        .collect();
    ModelRc::new(VecModel::from(items))
}

fn remembered_build(game: &str) -> String {
    format!("play.build.{game}")
}

/// The name of `game`'s build Play last had chosen, if it remembers one (what Practice opens on where it is
/// shown with none from Play).
pub(crate) fn remembered(shell: &Shell, game: &str) -> Option<String> {
    shell.settings.remembered.get(&remembered_build(game)).cloned()
}

/// `game`'s build `from` was renamed `to` (in the editor's header): Play remembers it, and the visit to Practice
/// keeps it, by its new name.
pub(crate) fn follow_rename(shell: &mut Shell, game: &str, from: &str, to: &str) {
    let key = remembered_build(game);
    if shell.settings.remembered.get(&key).is_some_and(|name| name == from) {
        shell.settings.remembered.insert(key, to.to_string());
        shell.save_settings();
    }
    shell.practice.visit.renamed(game, from, to);
}

/// The selected game's builds (`builds::shelf`: its builds folder's files), each checked under the ruleset it is
/// made for (`rulesets::made_for`; a lobby checks them again under the host's: `Play::check_builds`), as Play lists
/// them and Practice's Dummy's build offers them. The screenshot pass lists builds of its own, which
/// have no file: its pictures don't depend on what the player keeps.
pub(crate) fn shelved(shell: &Shell, kit: &builds::Kit) -> Vec<shelf::Shelved> {
    let Some(made) = tour::builds(shell.still, kit.content(), &kit.game) else { return shelf::load(shell, kit) };
    let ui = shell.ui();
    let graphics = kit.ready.graphics(shell.i18n.code);
    let names = Names::of(kit.content(), &graphics);
    let words = words::Words { ui: &ui, kit, names: &names, i18n: &shell.i18n };
    let own = shelf::Own::of(kit);
    made.into_iter()
        .map(|(name, side)| {
            let listed = builds::store::Listed { path: Default::default(), name: name.clone(), text: String::new() };
            shelf::shelved(&words, listed, Some(builds::store::Build::new(kit.content(), &name, side)), own.as_ref())
        })
        .collect()
}

/// The settings a lobby of `game` opens with: a set first to `wins` round wins, each place picked from the match's
/// seed, its background from the background pool's backgrounds of the game alone (the user: "in actual pvp mode,
/// don't choose from the entire background pool, only choose from the background pool for that game"; docs/app.md
/// §1, "The battle's background"), shared by both players as the round's settings are, under `ruleset` (the one the player's build is made for).
pub(crate) fn settings(game: &str, wins: u8, ruleset: saito_match::ruleset::Ruleset) -> Settings {
    Settings { backgrounds: saito_match::BackgroundPick::GamePool, ..Settings::new(game, wins, ruleset) }
}

/// A direct connection's dialog.
#[derive(Default)]
struct Direct {
    host_address: String,
    address: String,
    host_problem: Option<UserError>,
    join_problem: Option<UserError>,
}

/// What the match's loading says across the shell's gate: how far this side is, how far the other, and the
/// match's driver once the lobby says it starts (the battle begins when it is there).
#[derive(Default)]
struct Gate {
    mine: Cell<f32>,
    theirs: Cell<f32>,
    driver: RefCell<Option<Box<dyn Driver>>>,
    go: Cell<bool>,
}

/// Where Play is.
enum Stage {
    /// No link.
    Idle,
    /// A link is being made (the server reached, a room joined, a host dialed): the space beside the control
    /// that asked says so.
    Meeting,
    /// An invite is out, or this machine hosts: the other player hasn't come, and a practice battle runs.
    Waiting,
    /// The two players are in the lobby.
    Lobby,
    /// EXE6 Random Battle pre-battle prep: stats check, 30-chip folder check, and Regular/Tag selection.
    RandomPrep,
    /// A match is agreed and is being made ready behind the two cards.
    Loading { seed: u32, gate: Rc<Gate>, presentation: String },
    /// The match is on: how its set ended, once it has.
    Match { result: Option<Ended> },
    /// Spectating another room live.
    Spectating,
}

/// What is done about the other player's content, where it isn't this side's (docs/design/content-deployment.md
/// §5, "Netplay"). Where its hash isn't this side's, both play the newer revision, the side without it downloading
/// it: those states are of the other's content's hash. Where its background pool isn't this side's, both take
/// every game's newest content: those are of the other's pool's identity.
enum Switch {
    /// Their revision is looked for: their game's index read again; done once it has been.
    Finding(ContentHash, Rc<Cell<bool>>),
    /// Theirs is newer: it is being downloaded (what came of it, once it has), then the game loaded again on it.
    Fetching(ContentHash, Rc<RefCell<Option<Result<(), String>>>>),
    Reloading(ContentHash),
    /// Theirs is older: this side waits for them to take its own.
    Waiting(ContentHash),
    /// Every game's newest content is being taken (what came of it, once it has), the catalog and the indexes read
    /// again.
    Updating(u64, Rc<RefCell<Option<crate::contents::Updated>>>),
    /// Then the game is loaded again on it, with the pool as it is now; what couldn't be had is said once it is.
    Rebuilding(u64, Option<String>),
}

/// A match's set is over: since when, and whether saito's result is over the picture (`MatchResult`).
#[derive(Clone, Copy)]
struct Ended {
    since: Instant,
    shown: bool,
}

/// What the result's sounds have played: the numbers' ticks the UI had counted, when the last one played, and
/// the confirm sound as the last number came to its value.
#[derive(Default)]
struct ResultHeard {
    ticks: i32,
    at: Option<Instant>,
    done: bool,
}

/// What the lobby shows that changes by itself: told to the UI when it does.
#[derive(Clone, PartialEq, Default)]
struct Live {
    their_present: bool,
    their_name: String,
    ready: bool,
    their_ready: bool,
    first_to: i32,
    /// The match's ruleset, and whether this player is the host, who chooses it.
    ruleset: Option<saito_match::ruleset::Ruleset>,
    host: bool,
    /// What is wrong with this player's build under the settings (the line says the first and how many more).
    problems: Vec<saito_match::check::Problem>,
    open: bool,
    /// The custom screen's time limit in seconds, none for none.
    custom_time: Option<u16>,
    /// Official EXE6 Random Battle rank, or none for normal play.
    random_battle: Option<saito_match::RandomRank>,
    /// EXE4 / EXE5 Dark Soul AI (Auto Battle Data) rule mode.
    abd_mode: saito_match::AbdMode,
    /// EXE4 / EXE5 per-round ABD Mega/Giga/Dark/PA chip repeat hard cap (`None` = Off).
    abd_chip_cap: Option<u8>,
    /// EXE5 / EXE6 per-effect ChargeShot Addition probability fix bitmask.
    cs_prob_fix: saito_match::CsProbFix,
    /// EXE4 Legacy Collection All Guard patch card restriction.
    all_guard_disabled: bool,
    /// EXE5 Legacy Collection Light MegaMan dimming dark chip cut-in fix.
    dark_cut_in_fix: bool,
    /// EXE2 screen-dimming Cut-In rule (`false` = Original, `true` = Cut-In).
    cut_in_enabled: bool,
    /// EXE2 Prism splash mercy-flashing rule (`false` = Original GBA, `true` = Legacy Collection).
    prism_flash: bool,
    /// EXE2 Balloon 999 rule (`false` = Off, `true` = SonicBoom lingers on Balloons only).
    balloon_999: bool,
    /// EXE3 screen-dimming counter rule (Timing Guard / Cut-In / Both).
    dimming_counter: saito_match::DimmingCounterMode,
    /// EXE3 NetBattle stage weight-class pool (Tri-Battle / Light / Middle / Heavy / All).
    stage_weight_class: saito_match::StageWeightClass,
    /// EXE5 outdoor sunlight state (`true` = Outdoor/Sunny default, `false` = Indoor/Shade).
    sun_enabled: bool,
    /// EXE5DS rule: force any Shout trigger to Tier 3 / Full Synchro (`false` = Real 3-Tier, `true` = Always Max).
    ds_shout_max_only: bool,
    /// EXE4 tournament hologram-grid battle intro mode (`Off` / `Auto` / `On`).
    tournament_intro: saito_battle::setup::TournamentIntroMode,
    /// Host Modern Mode lobby switch (`false` = Classic Only, never remembered across rooms).
    modern_mode: bool,
    /// Whether this player has Modern Mode active in this room.
    my_modern_active: bool,
    /// Whether the opponent has Modern Mode active (boolean badge only; preset stays private).
    their_modern_active: bool,
    /// Localized summary of this player's selected Modern Mode preset for the active game.
    my_modern_preset: String,
    bars: i32,
    ping: i32,
    auto_delay_frames: Option<u32>,
    note: Option<LobbyNote>,
    seconds: i32,
}

/// Cached last-pushed spectator HUD fields so steady-state frames skip redundant
/// string formatting and Slint property writes.
#[derive(Clone, PartialEq, Eq)]
struct WatchViewCache {
    lang: &'static str,
    code: String,
    connected: bool,
    game: String,
    names: [String; 2],
    stage: RoomStage,
    spectators: u32,
    delay_secs: u16,
    in_battle: bool,
    live_state: i32,
    view: i32,
    problem: Option<String>,
    save_state: i32,
}

pub struct Play {
    /// The builds listed, the game they are of, and the UI language their rows were formatted in.
    builds: Vec<shelf::Shelved>,
    builds_of: Option<String>,
    builds_lang: Option<&'static str>,
    /// True if a custom ruleset was edited, renamed, or deleted while inside the current room.
    rulesets_changed_in_room: bool,
    /// One-shot hint set by `leave()` / `ended()` so `show()` reuses `self.builds` instead of
    /// synchronously re-reading every build file and external saves folder from disk.
    reuse_builds_once: bool,
    chosen: usize,
    /// Plan C collapsible build list search state (S-296).
    build_search: String,
    build_search_open: bool,
    visible_builds: Vec<usize>,
    /// Search state for the lobby "Change build" dialog (S-296).
    change_search: String,
    change_visible: Vec<usize>,
    /// The dialog for a build's name open (`list`), and what the last import made, where that is worth saying
    /// (quietly, in the space beside JOIN).
    naming: Option<Naming>,
    /// Actions of the currently open build menu (`⋯` overflow on upright phone, or row right-click on desktop).
    menu_actions: Vec<MenuAction>,
    notice: String,
    /// The code typed (its characters alone), and what the reserved line under the row says.
    code: String,
    problem: Option<UserError>,
    direct: Option<Direct>,
    /// The code's six boxes are open (a pad can't type): the character each is on, by its place in the
    /// alphabet codes are written in.
    boxes: Option<[usize; CODE_LENGTH]>,
    /// The lobby's list of builds is open.
    changing: bool,
    /// The ruleset's page is open over the lobby.
    rules: Option<RulesPage>,
    session: Option<Session>,
    /// What is done about the other player's content, where it isn't this side's.
    switch: Option<Switch>,
    /// The match's settings the host holds while it waits for the other player (the user: "the host should be
    /// able to change settings before the joiner joins"): the lobby starts on them, and the joiner takes them.
    waiting: Option<Settings>,
    /// This player's build checked under the settings it holds while it waits (made again when they change): the
    /// settings, the game's rulesets, the problems.
    wait_checked: Option<(Settings, Arc<Rulesets>, Vec<Problem>)>,
    stage: Stage,
    /// The match agreed last: what the match's panels show.
    agreed: Option<Agreement>,
    /// Why the match before ended, for the lobby's line.
    ended: Option<UserError>,
    live: Live,
    page: MatchPage,
    /// The match menu's Controls page changing a binding.
    binding: settings::Binding,
    peek: bool,
    /// Counted for the UI: each player's turns to ready, the copies.
    ready_seq: i32,
    their_ready_seq: i32,
    copied_seq: i32,
    /// The build the overview beside the list was made of (its name and side), and in which language.
    sheet_of: Option<(String, Option<Side>, &'static str)>,
    /// The screen is shown anew (from another): the focus starts on the chosen build.
    fresh: bool,
    /// The result's sounds.
    heard: ResultHeard,
    /// Host-side spectator publisher (active while hosting an invite room).
    host_spectate: Option<HostPublisher>,
    /// Public room list browser state (shared by joining and spectating).
    spectate_dir: DirectoryClient,
    room_error: String,
    room_filter_current: bool,
    /// Active spectator watch session (when `stage == Stage::Spectating`).
    watching: Option<WatchSession>,
    /// Last spectator HUD state pushed to Slint (avoids per-frame string churn).
    watch_view_cache: Option<WatchViewCache>,
    /// Selected game before spectating started, restored on leave if still loaded.
    watch_return_game: Option<String>,
    /// Live settings/pause menu overlay open while spectating (`PlayView.watch-menu`).
    watch_menu: bool,
    /// Overlay opened directly onto `MatchPage::Settings` from the HUD button.
    watch_menu_direct: bool,
    /// Spectator two-player live input display toggle (off by default, remembered across sessions).
    watch_inputs: bool,
    /// Last spectator input bitmasks pushed to `PlayView.watch-held-top/bottom`.
    watch_held: [u16; 2],
    /// Client-local online Stage & BGM preset configuration and dialog state.
    stage_config: stage::StageConfig,
    stage_loaded: bool,
    stage_dialog: bool,
    /// Per-effect ChargeShot Addition probability fix dialog state (EXE5 / EXE6).
    cs_prob_dialog: bool,
    /// Dark Soul AI (ABD) version mechanics reference dialog state (EXE4 / EXE5).
    abd_guide_dialog: bool,
    /// EXE6 Random Battle pre-battle prep UI state.
    prep: RandomPrepUi,
    /// Local replay file currently being recorded for the active online set, plus its final outcome once finished.
    recorded_replay: Option<(std::path::PathBuf, Option<crate::replays::feed::UploadOutcome>)>,
    /// Session cache of online moderation verdicts for incoming P2P opponent names.
    their_name_verdicts: std::collections::HashMap<String, bool>,
    /// In-flight online moderation check for the current opponent's P2P name.
    their_name_check: Option<(String, std::rc::Rc<std::cell::RefCell<Option<crate::moderation::NameCheckOutcome>>>)>,
    /// In-flight pre-room moderation gate `(way, result_slot)` before Host/Join opens a room.
    pending_connect: Option<(Way, std::rc::Rc<std::cell::RefCell<Option<crate::moderation::NameCheckOutcome>>>)>,
    /// Deferred cross-game public room join `(target_game, room_code)` waiting for `target_game` to finish loading (`S-320`).
    pending_room_join: Option<(String, String)>,
    /// In-flight moderation gate `(name, version, result_slot)` before creating a custom-named build.
    pending_create: Option<(String, usize, std::rc::Rc<std::cell::RefCell<Option<crate::moderation::NameCheckOutcome>>>)>,
}

/// Local UI state during EXE6 Random Battle pre-battle prep.
#[derive(Default)]
struct RandomPrepUi {
    slot: usize,
    tagging: Option<u8>,
    notice: String,
    last: Option<saito_frontend::lobby::RandomPrepState>,
}

impl Default for Play {
    fn default() -> Play {
        Play {
            builds: Vec::new(),
            builds_of: None,
            builds_lang: None,
            rulesets_changed_in_room: false,
            reuse_builds_once: false,
            chosen: 0,
            build_search: String::new(),
            build_search_open: false,
            visible_builds: Vec::new(),
            change_search: String::new(),
            change_visible: Vec::new(),
            naming: None,
            menu_actions: Vec::new(),
            notice: String::new(),
            code: String::new(),
            problem: None,
            direct: None,
            boxes: None,
            changing: false,
            rules: None,
            session: None,
            switch: None,
            waiting: None,
            wait_checked: None,
            stage: Stage::Idle,
            agreed: None,
            ended: None,
            live: Live::default(),
            page: MatchPage::Menu,
            binding: Default::default(),
            peek: false,
            ready_seq: 0,
            their_ready_seq: 0,
            copied_seq: 0,
            sheet_of: None,
            fresh: true,
            heard: ResultHeard::default(),
            host_spectate: None,
            spectate_dir: DirectoryClient::default(),
            room_error: String::new(),
            room_filter_current: false,
            watching: None,
            watch_view_cache: None,
            watch_return_game: None,
            watch_menu: false,
            watch_menu_direct: false,
            watch_inputs: false,
            watch_held: [0, 0],
            stage_config: stage::StageConfig::default(),
            stage_loaded: false,
            stage_dialog: false,
            cs_prob_dialog: false,
            abd_guide_dialog: false,
            prep: RandomPrepUi::default(),
            recorded_replay: None,
            their_name_verdicts: std::collections::HashMap::new(),
            their_name_check: None,
            pending_connect: None,
            pending_room_join: None,
            pending_create: None,
        }
    }
}

/// A box of the code's six, by its place: its control's name.
fn code_box(at: usize) -> String {
    format!("boxes.{at}")
}

/// What the direct connection's address field keeps of what was typed: the text without spaces or control
/// characters, at most 80 characters.
fn address_typed(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() && !c.is_whitespace()).take(80).collect()
}

/// The direct connection's address, as its CONNECT takes it: a host or an IP and a port, an IPv6 one in
/// brackets (`[::1]:47474`). One without a port is no address, whatever it resolves to.
fn direct_address(text: &str) -> Result<String, UserError> {
    let text = text.trim();
    let (host, port) = match text.strip_prefix('[') {
        Some(rest) => rest.split_once("]:").ok_or(UserError::BadAddress)?,
        None => text.rsplit_once(':').filter(|(host, _)| !host.contains(':')).ok_or(UserError::BadAddress)?,
    };
    match !host.is_empty() && port.parse::<u16>().is_ok_and(|p| p > 0) {
        true => Ok(text.to_string()),
        false => Err(UserError::BadAddress),
    }
}

/// A code as it is kept for its room, and for the pad's six boxes: its letters in capitals and its digits, at
/// most a code's six; whatever else was typed (spaces, hyphens) left out.
fn code_typed(text: &str) -> String {
    text.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).take(CODE_LENGTH).collect()
}

/// A code as it is shown: in threes.
fn code_shown(code: &str) -> String {
    match code.char_indices().nth(3) {
        Some((at, _)) => format!("{}-{}", &code[..at], &code[at..]),
        None => code.to_string(),
    }
}

impl Play {
    /// The part shown: the builds, or the lobby (the wait for the other player its start).
    fn part(&self) -> PlayPart {
        match self.stage {
            Stage::Idle | Stage::Meeting => PlayPart::Builds,
            Stage::Waiting | Stage::Lobby | Stage::RandomPrep | Stage::Loading { .. } | Stage::Match { .. } => PlayPart::Lobby,
            Stage::Spectating => PlayPart::Spectate,
        }
    }

    /// The part's name for the focus's memory, and its main control.
    fn view(&self) -> (&'static str, &'static str) {
        match (self.part(), &self.stage) {
            (PlayPart::Builds, _) => ("play", "builds"),
            (PlayPart::Spectate, _) => ("play.spectate", "watch.leave"),
            (_, Stage::Waiting) => ("play.waiting", "wait.copy"),
            _ => ("play.lobby", "lobby.ready"),
        }
    }

    fn build(&self) -> Option<&shelf::Shelved> {
        self.builds.get(self.chosen)
    }

    /// Where links are made: as the environment or settings say (the screenshot pass has a server of its own,
    /// in the process).
    fn net(shell: &Shell) -> Net {
        tour::net().unwrap_or_else(|| Net::resolve(&shell.settings.signaling_server))
    }

    // ---- The builds --------------------------------------------------------------------------------------

    /// Read the selected game's builds ([`shelved`]): the one chosen before chosen again (preferring its exact file
    /// path so duplicate names across subfolders stay distinct), else the one remembered (the one chosen before,
    /// renamed in the editor: [`follow_rename`]).
    fn read_builds(&mut self, shell: &Shell, game: &str) {
        let before_path = self.build().map(|b| b.listed.path.clone()).filter(|p| !p.as_os_str().is_empty());
        let before = self.build().map(|b| b.name().to_string());
        let Some(kit) = builds::kit(shell) else {
            self.builds = Vec::new();
            return;
        };
        self.builds = shelved(shell, &kit);
        self.builds_of = Some(game.to_string());
        self.builds_lang = Some(shell.i18n.code);
        self.chosen = before_path
            .and_then(|path| self.builds.iter().position(|b| b.listed.path == path))
            .or_else(|| [before, remembered(shell, game)].into_iter().flatten().find_map(|name| self.builds.iter().position(|b| b.name() == name)))
            .unwrap_or(0);
    }

    /// The builds checked again under `under` (a lobby's ruleset: the host's) and `abd_mode`, and the rows shown
    /// with them. Their files aren't read again.
    fn check_builds_for(&mut self, shell: &Shell, under: Option<shelf::Under>, abd_mode: saito_match::AbdMode) {
        let Some(kit) = builds::kit(shell) else { return };
        let ui = shell.ui();
        let graphics = kit.ready.graphics(shell.i18n.code);
        let names = Names::of(kit.content(), &graphics);
        let words = words::Words { ui: &ui, kit: &kit, names: &names, i18n: &shell.i18n };
        for build in &mut self.builds {
            build.check_under_abd(&words, under, abd_mode);
        }
        self.sync_build_list(shell);
        if self.changing {
            self.sync_change_list(shell);
        }
    }

    /// The visible row index of `self.chosen` inside `self.visible_builds`, if not filtered out.
    pub(super) fn visible_chosen(&self) -> Option<usize> {
        self.visible_builds.iter().position(|&idx| idx == self.chosen)
    }

    /// The visible row index of `self.chosen` inside `self.change_visible`, if not filtered out.
    fn change_visible_chosen(&self) -> Option<usize> {
        self.change_visible.iter().position(|&idx| idx == self.chosen)
    }

    /// Recompute `self.visible_builds` from `self.build_search` and push the filtered list to `PlayView`.
    pub(super) fn sync_build_list(&mut self, shell: &Shell) {
        self.visible_builds = list::filter_build_indices(&self.builds, &self.build_search, shell.settings.search_fuzzy_multilang);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_builds(ModelRc::new(VecModel::from(
            self.visible_builds.iter().map(|&i| self.builds[i].row.clone()).collect::<Vec<_>>(),
        )));
        view.set_total_builds(self.builds.len() as i32);
        view.set_chosen(self.visible_chosen().map_or(-1, |i| i as i32));
        view.set_has_chosen(self.build().is_some());
        view.set_search_open(self.build_search_open);
        view.set_search(self.build_search.as_str().into());
        view.set_build(self.build().map(|b| b.row.clone()).unwrap_or_default());
    }

    /// Recompute `self.change_visible` from `self.change_search` and push the filtered lobby list to `PlayView`.
    fn sync_change_list(&mut self, shell: &Shell) {
        self.change_visible = list::filter_build_indices(&self.builds, &self.change_search, shell.settings.search_fuzzy_multilang);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_change_builds(ModelRc::new(VecModel::from(
            self.change_visible.iter().map(|&i| self.builds[i].row.clone()).collect::<Vec<_>>(),
        )));
        view.set_change_chosen(self.change_visible_chosen().map_or(-1, |i| i as i32));
        view.set_change_search(self.change_search.as_str().into());
    }

    /// Expand the Plan C build list search field and enter edit mode once it is enabled and laid out.
    fn open_build_search(&mut self, shell: &mut Shell) {
        if self.builds.is_empty() || shell.scale.phone {
            return;
        }
        self.build_search_open = true;
        self.sync_build_list(shell);
        let ui = shell.ui();
        shell.nav.focus_editing(&ui, "search", 0);
    }

    /// Clear the build search query and collapse the search bar back into the compact Search button.
    fn close_build_search(&mut self, shell: &mut Shell) {
        if !self.build_search_open && self.build_search.is_empty() {
            return;
        }
        self.build_search_open = false;
        self.build_search.clear();
        self.sync_build_list(shell);
        if let Some(row) = self.visible_chosen() {
            shell.nav.focus("builds", row as i32);
        } else if !self.visible_builds.is_empty() {
            shell.nav.focus("builds", 0);
        } else {
            shell.nav.focus("new", 0);
        }
    }

    /// Clear the active search text while keeping the search bar open and ready for a new query.
    fn clear_build_search(&mut self, shell: &mut Shell) {
        self.build_search.clear();
        self.sync_build_list(shell);
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "builds");
        if self.build_search_open {
            shell.nav.focus_editing(&ui, "search", 0);
        }
    }

    /// The chosen build's overview, beside the list (made again only when the build or the language shown
    /// changed: the builds are read each time the screen is shown), and whether it reads as one.
    fn show_sheet(&mut self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_readable(self.build().is_some_and(|b| b.build.is_some()));
        let key = self.build().map(|b| (b.name().to_string(), b.side().cloned(), shell.i18n.code));
        if key == self.sheet_of {
            return;
        }
        self.sheet_of = key;
        let sheet = match (builds::kit(shell), self.build().and_then(|b| Some((b.name(), b.side()?)))) {
            (Some(kit), Some((name, side))) => overview::sheet(shell, &kit, "", name, side),
            _ => BuildSheet::default(),
        };
        view.set_sheet(sheet);
    }

    /// This player's card in the lobby: the build they bring, as the match plays it (while the host waits for the
    /// other player, the chosen build). In EXE6 Random Battle, shows the Rank's fixed MegaMan performance summary.
    fn show_card(&mut self, shell: &Shell) {
        if let Some(rank) = self.live.random_battle
            && let Some((_, ready)) = shell.ready()
        {
            let content = ready.content();
            let graphics = ready.graphics(shell.i18n.code);
            let names = Names::of(content, &graphics);
            let ability_keys: &[&str] = match rank {
                saito_match::RandomRank::Rank1 => &["suprarmr", "undersht"],
                saito_match::RandomRank::Rank2 => &["suprarmr", "airshoes"],
                saito_match::RandomRank::Rank3 => &["chpshufl", "shield"],
            };
            let abilities: Vec<String> = ability_keys
                .iter()
                .filter_map(|key| saito_match::ids::entry(content, content.game(), "navicust", key))
                .map(|entry| names.entry(entry))
                .collect();
            let b = rank.buster_level();
            let summary = format!(
                "HP {} · {b}/{b}/{b} · Cust {} · {}",
                rank.hp(),
                rank.custom_level(),
                shell.i18n.list(&abilities),
            );
            let card = PlayBuild {
                name: format!("Random Battle · Rank {}", rank.as_u8()).into(),
                navi: summary.into(),
            };
            shell.ui().global::<PlayView>().set_card(card);
            return;
        }
        let side = self.session.as_mut().and_then(Session::lobby).map(|lobby| lobby.side().clone()).or_else(|| self.side(shell, false).ok());
        let (Some(side), Some((_, ready)), Some(build)) = (side, shell.ready(), self.build()) else { return };
        let graphics = ready.graphics(shell.i18n.code);
        let names = Names::of(ready.content(), &graphics);
        let card = PlayBuild { name: build.name().into(), navi: names.navi(side.navi(ready.content())).into() };
        shell.ui().global::<PlayView>().set_card(card);
    }

    /// Choose a build: the one a link brings, and the one the overview shows and its buttons act on.
    fn choose_build(&mut self, shell: &mut Shell, index: usize) {
        if index >= self.builds.len() || index == self.chosen {
            return;
        }
        self.chosen = index;
        self.remember_chosen(shell);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_chosen(self.visible_chosen().map_or(-1, |i| i as i32));
        view.set_has_chosen(true);
        if self.changing {
            view.set_change_chosen(self.change_visible_chosen().map_or(-1, |i| i as i32));
        }
        view.set_build(self.builds[index].row.clone());
        view.set_chosen_external(self.builds[index].is_external());
        self.show_sheet(shell);
        // (What was wrong with the build before is no more.)
        if matches!(self.problem, Some(UserError::BuildUnusable { .. })) {
            self.problem = None;
            view.set_message(self.notice.as_str().into());
            view.set_message_quiet(true);
        }
    }

    /// The chosen build is remembered for its game: the one chosen when Play is next shown.
    fn remember_chosen(&self, shell: &mut Shell) {
        if let (Some(game), Some(build)) = (&self.builds_of, self.build()) {
            shell.settings.remembered.insert(remembered_build(game), build.name().to_string());
            shell.save_settings();
        }
    }

    /// The chosen build's side, if it can be played; else the space beside the control says it can't (or that
    /// there is no build), and nothing is made. It is played under the ruleset the list checked it under (the one
    /// it is made for, what a lobby they host starts on); `joining` another player's lobby, by the game's rules
    /// alone, as that lobby's ruleset is the host's and the lobby checks the build under it.
    fn side(&self, shell: &Shell, joining: bool) -> Result<Side, UserError> {
        match self.build() {
            None => Err(UserError::NoBuild),
            Some(build) if build.usable() || (joining && build.playable()) => Ok(build.side().cloned().expect("a usable build has its side")),
            // (What is wrong, in the player's words: the editor's for each kind. The game's rules' problems come
            // before the ruleset's.)
            Some(build) => {
                let reason = builds::kit(shell).and_then(|kit| words::summary(shell, &kit, &build.problems));
                Err(UserError::BuildUnusable { reason: reason.filter(|r| !r.is_empty()) })
            }
        }
    }

    /// Whether the link is made by joining another player's (by a code or an address).
    fn joining(&self) -> bool {
        self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_) | Way::Address(_)))
    }

    // ---- Making a link -----------------------------------------------------------------------------------

    /// Make a link `way`, with the chosen build. What keeps it from being made is the control's problem.
    /// Runs a moderation gate on the player's name, chosen build name, and (when hosting) custom ruleset name
    /// before opening/joining an online room.
    fn connect(&mut self, shell: &mut Shell, way: Way) -> Result<(), UserError> {
        self.pending_connect = None;
        self.drop_session(shell);
        self.notice.clear();
        self.side(shell, matches!(way, Way::Code(_) | Way::Address(_)))?;

        if crate::moderation::is_locally_blocked(&shell.settings.name) {
            return Err(UserError::NameNotAllowed);
        }
        let build_name = self.build().map(|b| b.name().to_string()).unwrap_or_default();
        if crate::moderation::is_locally_blocked(&build_name) {
            return Err(UserError::NameNotAllowed);
        }
        let ruleset_name = if matches!(way, Way::Invite) {
            self.opening_settings(shell).and_then(|s| match s.ruleset.name {
                saito_match::ruleset::Name::Own(own) => {
                    let trimmed = own.trim();
                    (!trimmed.is_empty()).then(|| trimmed.to_string())
                }
                _ => None,
            })
        } else {
            None
        };
        if let Some(name) = &ruleset_name
            && crate::moderation::is_locally_blocked(name)
        {
            return Err(UserError::NameNotAllowed);
        }

        let online_room = matches!(way, Way::Invite | Way::Code(_));
        let mut checks: Vec<(String, &'static str)> = Vec::new();
        if online_room {
            if !crate::moderation::is_safe_default(&shell.settings.name) {
                checks.push((shell.settings.name.clone(), "name"));
            }
            if !build_name.trim().is_empty() {
                checks.push((build_name, "build"));
            }
            if let Some(name) = ruleset_name {
                checks.push((name, "ruleset"));
            }
        }
        if !checks.is_empty() {
            let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
                return Err(UserError::ServerUnreachable);
            };
            let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
            let slot_bg = slot.clone();
            self.pending_connect = Some((way, slot));
            let _ = slint::spawn_local(async move {
                let mut final_outcome = crate::moderation::NameCheckOutcome::Allowed(String::new());
                for (text, kind) in checks {
                    let outcome = crate::moderation::check_text_online(&base, &text, kind).await;
                    if !matches!(outcome, crate::moderation::NameCheckOutcome::Allowed(_)) {
                        final_outcome = outcome;
                        break;
                    }
                    final_outcome = outcome;
                }
                *slot_bg.borrow_mut() = Some(final_outcome);
            });
            return Ok(());
        }

        self.open_session(shell, way)
    }

    fn open_session(&mut self, shell: &mut Shell, way: Way) -> Result<(), UserError> {
        let doing = match &way {
            Way::Invite => "making an invite",
            Way::Code(_) => "joining by a code",
            Way::Host => "hosting directly",
            Way::Address(_) => "joining directly",
        };
        // (A host sets the match's settings from the start: the lobby starts on them.)
        let hosting = matches!(way, Way::Invite | Way::Host);
        let session = Session::open(way, &Play::net(shell)).map_err(|e| UserError::of_link(doing, &e))?;
        self.waiting = if hosting { self.opening_settings(shell) } else { None };
        // (A direct host waits at once: there is no server to hear from.)
        self.stage = if session.way == Way::Host { Stage::Waiting } else { Stage::Meeting };
        self.session = Some(session);
        self.ended = None;
        self.rulesets_changed_in_room = false;
        self.reuse_builds_once = false;
        shell.stay_awake = true;
        if matches!(self.stage, Stage::Waiting) {
            self.wait(shell);
        }
        Ok(())
    }

    /// The link and everything over it are given up, unsaid (the other player is told by [`Play::leave`]).
    fn drop_session(&mut self, shell: &mut Shell) {
        // (A link that ends over a match's result takes the result with it, before its battle: else it stays the
        // UI's, and the next match opens under it.)
        self.hide_result(shell);
        if let Some(mut host) = self.host_spectate.take() {
            host.close();
        }
        if let Some(mut watch) = self.watching.take() {
            watch.close();
        }
        self.watch_return_game = None;
        self.watch_held = [0, 0];
        self.close_watch_menu(shell);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_spectators(0);
        view.set_watch_held_top(0);
        view.set_watch_held_bottom(0);
        if self.session.take().is_some() || !matches!(self.stage, Stage::Idle) {
            if matches!(self.stage, Stage::Waiting) {
                practice::end(shell);
            }
            shell.cancel_loading();
            if shell.battle.as_ref().is_some_and(|b| b.owner == ScreenId::Play) {
                shell.end_battle();
            }
        }
        self.maybe_upload_replay(shell);
        self.stage = Stage::Idle;
        // (What was being done about the other player's content is the link's: a later one starts anew.)
        self.switch = None;
        self.agreed = None;
        self.waiting = None;
        self.wait_checked = None;
        self.live = Live::default();
        self.changing = false;
        shell.nav.close("change.");
        if self.stage_dialog {
            self.stage_dialog = false;
            shell.nav.close("stage.");
            shell.ui().global::<PlayView>().set_stage_dialog(false);
        }
        if self.cs_prob_dialog {
            self.cs_prob_dialog = false;
            shell.nav.close("cs-prob.");
            shell.ui().global::<PlayView>().set_cs_prob_dialog(false);
        }
        if self.abd_guide_dialog {
            self.abd_guide_dialog = false;
            shell.nav.close("abd-guide.");
            shell.ui().global::<PlayView>().set_abd_guide_dialog(false);
        }
        self.close_rules(shell);
        shell.stay_awake = false;
        self.set_peek(shell, false);
    }

    /// Leave the other player (or stop waiting for one): they are told, and the builds show again.
    fn leave(&mut self, shell: &mut Shell) {
        if let Some(session) = self.session.take() {
            session.leave();
        }
        self.drop_session(shell);
        self.reuse_builds_once = !self.rulesets_changed_in_room;
        self.show(shell);
    }

    /// The link ended by itself (its error), or the lobby did: the player is told in a dialog, and the builds
    /// show again.
    fn ended(&mut self, shell: &mut Shell, error: Option<UserError>) {
        // (What the lobby says last goes out: a refusal.)
        if let Some(session) = &mut self.session {
            let _ = session.send();
        }
        self.session = None;
        self.close_random_prep(shell);
        self.drop_session(shell);
        self.direct = None;
        shell.nav.close("direct.");
        self.close_room_browser(shell);
        self.reuse_builds_once = !self.rulesets_changed_in_room;
        self.show(shell);
        if let Some(error) = error {
            let button = shell.ui().global::<PlayView>().get_back_to_play();
            shell.fail_with(error, "play.ended", &button);
        }
    }

    /// The link failed before the other player came: the control that asked for it says why.
    fn not_met(&mut self, shell: &mut Shell, error: UserError) {
        let direct = self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Address(_)));
        let from_rooms = self.spectate_dir.is_open() && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_)));
        self.session = None;
        self.close_random_prep(shell);
        self.drop_session(shell);
        shell.sound.play(Cue::Refused);
        if direct && let Some(dialog) = &mut self.direct {
            dialog.join_problem = Some(error);
        } else if from_rooms {
            self.room_error = error.line(&shell.ui());
        } else {
            self.problem = Some(error);
        }
        self.show(shell);
    }

    // ---- Waiting -----------------------------------------------------------------------------------------

    /// The other player is waited for, in the lobby: the invite's code (or this machine's address) shows in their
    /// place, copied already (the user: "you should automatically copy the invite code when hosting starts"; COPY
    /// CODE flashes as though pressed), and a practice session starts in the player's own. (On a phone it starts
    /// when the player asks: there it fills the window.) The match's settings are the host's to set meanwhile.
    fn wait(&mut self, shell: &mut Shell) {
        self.stage = Stage::Waiting;
        self.direct = None;
        shell.nav.close("direct.");
        // (Not in the screenshot pass: it leaves the player's clipboard alone.)
        let invite = self.invite();
        if !invite.is_empty() && !shell.still {
            self.copy(shell, &invite);
        }
        self.start_host_spectate(shell);
        self.show_card(shell);
        self.show(shell);
        if !shell.scale.handheld() {
            self.train(shell);
        }
    }

    /// A practice session for the wait (Practice's own: `practice::start`): this player's build against a copy
    /// of it that stands still, with this screen's rows at the top of the practice menu. It is in the player's
    /// place in the lobby, the screen's `Picture`. On a phone a battle has its pad only where it fills the window, so
    /// there it does, and a row of the menu stops it for the invite again.
    fn train(&mut self, shell: &mut Shell) {
        let Some((game, ready)) = shell.ready() else { return };
        let abd_mode = self.waiting.as_ref().map_or_else(|| saito_match::AbdMode::default_for(&game), |s| s.abd_mode);
        let Ok(base_side) = self.side(shell, false) else { return };
        let stored = self.build().and_then(|b| b.build.clone());
        let side = stored.as_ref().map_or(base_side, |b| b.side_for(ready.content(), abd_mode));
        let name = self.builds.get(self.chosen).map(|b| b.name().to_string()).unwrap_or_default();
        // The menu's way out of the wait is in EXIT's place, CANCEL INVITE (STOP HOSTING), and the code (the
        // address) is the invite's place in the lobby to copy (the user: "the stop hosting button should be in the
        // place of the exit button on the regular practice menu. get rid of copy code"). Where the session fills the
        // window and covers the lobby, a phone, one row at the top stops it, back to the lobby.
        let full = shell.scale.handheld();
        let direct = self.session.as_ref().is_some_and(|s| s.way == Way::Host);
        let view = shell.ui();
        let view = view.global::<PlayView>();
        let rows = if full { vec![view.get_stop_practice().to_string()] } else { Vec::new() };
        let mut start = practice::Start::beside(&game, practice::Build { name, side, stored }, ScreenId::Play, WAIT_ROWS, rows);
        let caps = saito_match::capabilities::for_game(&game);
        start.sun_enabled = self.waiting.as_ref().map_or(true, |s| s.sun_enabled);
        start.ds_shout_enabled = caps.ds_shout_toggle && self.waiting.as_ref().is_some_and(|s| s.ruleset.allow_ds);
        start.ds_shout_max_only = start.ds_shout_enabled && self.waiting.as_ref().is_some_and(|s| s.ds_shout_max_only);
        start.tournament_intro = self.waiting.as_ref().map_or(saito_battle::setup::TournamentIntroMode::Off, |s| s.tournament_intro);
        start.foldrbak_once = caps.foldrbak_once_toggle && self.waiting.as_ref().is_some_and(|s| s.ruleset.foldrbak_once);
        start.pa_limit = if caps.pa_limit_toggle {
            self.waiting.as_ref().map_or(saito_battle::setup::PaLimit::Default, |s| s.ruleset.pa_limit)
        } else {
            saito_battle::setup::PaLimit::Default
        };
        start.exit = Some(view.invoke_wait_exit(direct).to_string());
        start.full = full;
        start.modern_preset = if self.waiting.as_ref().is_some_and(|w| w.modern_mode) && shell.settings.modern_enabled {
            shell.settings.modern_preset_for(&game)
        } else {
            None
        };
        if shell.still {
            start.seed = 7;
        }
        // (Why it can't start is in the log: the wait goes on without it.)
        let _ = practice::start(shell, start);
    }

    // ---- The lobby ---------------------------------------------------------------------------------------

    /// The settings a lobby opens with: First to, Open setups and the Custom timer as this player last set them
    /// hosting (else a new lobby's: [`settings`]), under the ruleset this player's build is made for, which it was
    /// checked under (else the one they last chose). What the other player adopts if this one hosts.
    fn opening_settings(&self, shell: &Shell) -> Option<Settings> {
        let game = shell.game()?;
        let made_for = self.build().and_then(|b| b.made_for()).map(|made| made.pick.clone());
        let played = made_for.or_else(|| builds::kit(shell).and_then(|kit| rulesets::chosen_last(shell, &kit)))?;
        let remembered = |key: &str| shell.settings.remembered.get(key).map(String::as_str);
        let first_to = remembered(REMEMBERED_FIRST_TO).and_then(|r| r.parse().ok()).filter(|n| FIRST_TO.contains(n)).unwrap_or(saito_match::TRIPLE_BATTLE);
        let mut settings = settings(game, first_to, played.ruleset);
        if let Some(open) = remembered(REMEMBERED_OPEN_SETUPS).and_then(|r| r.parse().ok()) {
            settings.open_setups = open;
        }
        match remembered(REMEMBERED_CUSTOM_TIME) {
            Some(UNLIMITED) => settings.custom_screen_time = None,
            Some(r) => {
                if let Some(time) = r.parse().ok().filter(|t| saito_match::CUSTOM_SCREEN_TIMES.contains(t)) {
                    settings.custom_screen_time = Some(time);
                }
            }
            None => {}
        }
        if saito_match::random_battle::supported(game) {
            settings.random_battle = remembered(REMEMBERED_RANDOM_BATTLE)
                .and_then(|r| r.parse::<u8>().ok())
                .and_then(saito_match::RandomRank::from_u8);
        }
        if saito_match::abd_mode::supported(game) {
            let key = remembered_abd_mode(game);
            settings.abd_mode = remembered(&key)
                .and_then(|r| r.parse::<u8>().ok())
                .and_then(saito_match::AbdMode::from_u8)
                .filter(|m| m.allowed_for(game))
                .unwrap_or_else(|| saito_match::AbdMode::default_for(game));
            let cap_key = remembered_abd_cap(game);
            settings.abd_chip_cap = remembered(&cap_key)
                .and_then(|r| r.parse::<u8>().ok())
                .filter(|&c| saito_match::abd_mode::chip_cap_allowed(game, Some(c)));
        }
        if saito_match::cs_prob_fix::supported(game) {
            settings.cs_prob_fix = saito_match::CsProbFix::recommended(game);
        }
        let caps = saito_match::capabilities::for_game(game);
        if caps.all_guard_toggle {
            settings.all_guard_disabled = true;
        }
        if caps.dark_cut_in_fix {
            settings.dark_cut_in_fix = true;
        }
        if caps.cut_in_toggle {
            settings.cut_in_enabled = remembered(REMEMBERED_CUT_IN_ENABLED).and_then(|r| r.parse().ok()).unwrap_or(false);
        }
        if caps.prism_flash_toggle {
            settings.prism_flash = remembered(REMEMBERED_PRISM_FLASH).and_then(|r| r.parse().ok()).unwrap_or(false);
        }
        if caps.balloon_999_toggle {
            settings.balloon_999 = remembered(REMEMBERED_BALLOON_999).and_then(|r| r.parse().ok()).unwrap_or(false);
        }
        if caps.dimming_counter_toggle {
            settings.dimming_counter = remembered(REMEMBERED_DIMMING_COUNTER)
                .and_then(|r| r.parse::<u8>().ok())
                .and_then(saito_match::DimmingCounterMode::from_u8)
                .unwrap_or(saito_match::DimmingCounterMode::TimingGuard);
        }
        if caps.stage_weight_class {
            settings.stage_weight_class = remembered(REMEMBERED_STAGE_WEIGHT_CLASS)
                .and_then(|r| r.parse::<u8>().ok())
                .and_then(saito_match::StageWeightClass::from_u8)
                .unwrap_or(saito_match::StageWeightClass::TriBattle);
        }
        if caps.ds_sun_toggle {
            settings.sun_enabled = remembered(REMEMBERED_SUN_ENABLED).and_then(|r| r.parse().ok()).unwrap_or(true);
        }
        if caps.ds_shout_toggle {
            settings.ds_shout_max_only = remembered(REMEMBERED_DS_SHOUT_MAX_ONLY).and_then(|r| r.parse().ok()).unwrap_or(false);
        }
        settings.tournament_intro = remembered(REMEMBERED_TOURNAMENT_INTRO)
            .and_then(|r| r.parse::<u8>().ok())
            .and_then(saito_battle::setup::TournamentIntroMode::from_u8)
            .unwrap_or(saito_battle::setup::TournamentIntroMode::Off);
        Some(settings)
    }

    /// The match's settings the host set, remembered for the next lobby it opens ([`Play::opening_settings`]).
    fn remember_settings(shell: &mut Shell, settings: &Settings) {
        let time = settings.custom_screen_time.map_or(UNLIMITED.to_string(), |t| t.to_string());
        let remembered = &mut shell.settings.remembered;
        remembered.insert(REMEMBERED_FIRST_TO.into(), settings.first_to().to_string());
        remembered.insert(REMEMBERED_OPEN_SETUPS.into(), settings.open_setups.to_string());
        remembered.insert(REMEMBERED_CUSTOM_TIME.into(), time);
        if saito_match::random_battle::supported(&settings.game) {
            let rank = settings.random_battle.map_or(0u8, |r| r.as_u8());
            remembered.insert(REMEMBERED_RANDOM_BATTLE.into(), rank.to_string());
        }
        if saito_match::abd_mode::supported(&settings.game) {
            remembered.insert(remembered_abd_mode(&settings.game), settings.abd_mode.as_u8().to_string());
            let cap_key = remembered_abd_cap(&settings.game);
            match settings.abd_chip_cap {
                Some(cap) => {
                    remembered.insert(cap_key, cap.to_string());
                }
                None => {
                    remembered.remove(&cap_key);
                }
            }
        }
        let caps = saito_match::capabilities::for_game(&settings.game);
        if caps.ds_sun_toggle {
            remembered.insert(REMEMBERED_SUN_ENABLED.into(), settings.sun_enabled.to_string());
        }
        if caps.ds_shout_toggle {
            remembered.insert(REMEMBERED_DS_SHOUT_MAX_ONLY.into(), settings.ds_shout_max_only.to_string());
        }
        if caps.cut_in_toggle {
            remembered.insert(REMEMBERED_CUT_IN_ENABLED.into(), settings.cut_in_enabled.to_string());
        }
        if caps.prism_flash_toggle {
            remembered.insert(REMEMBERED_PRISM_FLASH.into(), settings.prism_flash.to_string());
        }
        if caps.balloon_999_toggle {
            remembered.insert(REMEMBERED_BALLOON_999.into(), settings.balloon_999.to_string());
        }
        if caps.dimming_counter_toggle {
            remembered.insert(REMEMBERED_DIMMING_COUNTER.into(), settings.dimming_counter.as_u8().to_string());
        }
        if caps.stage_weight_class {
            remembered.insert(REMEMBERED_STAGE_WEIGHT_CLASS.into(), settings.stage_weight_class.as_u8().to_string());
        }
        remembered.insert(REMEMBERED_TOURNAMENT_INTRO.into(), settings.tournament_intro.as_u8().to_string());
        shell.save_settings();
    }

    /// The link is open: the lobby over it, the practice battle ended. A host's starts on the settings it set
    /// while it waited, which the joiner takes.
    fn enter_lobby(&mut self, shell: &mut Shell) {
        let (Some(rulesets), Some(settings)) = (builds::kit(shell).and_then(|kit| kit.rulesets()), self.waiting.take().or_else(|| self.opening_settings(shell))) else {
            return self.ended(shell, Some(UserError::Other));
        };
        let (Some((_, ready)), Some(side)) = (
            shell.ready(),
            shell.ready().and_then(|(_, r)| self.build().and_then(|b| b.side_for(r.content(), settings.abd_mode))),
        ) else {
            return self.ended(shell, Some(UserError::Other));
        };
        // (The screenshot pass's matches are the same from run to run.)
        let entropy = tour::entropy().unwrap_or_else(saito_rtc::random_u64);
        let made = self.session.as_mut().is_some_and(|s| s.make_lobby(ready.content(), rulesets, settings, side, &shell.settings.name, entropy));
        if !made {
            return;
        }
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            lobby.set_modern_active(lobby.settings().modern_mode && shell.settings.modern_enabled);
        }
        // (The wait is over: its practice session ends. The keys were its battle's, and the cursor on nothing:
        // it is the lobby's again.)
        if matches!(self.stage, Stage::Waiting) {
            practice::end(shell);
            let pad = shell.nav.pad();
            shell.nav.used_keys(pad);
        }
        self.close_random_prep(shell);
        self.stage = Stage::Lobby;
        self.direct = None;
        shell.nav.close("direct.");
        self.close_room_browser(shell);
        self.problem = None;
        self.live = Live::default();
        self.show_card(shell);
        self.show(shell);
        // (The player hosting may have gone to another window as they waited: the other player's coming calls
        // them back.)
        if !self.joining() {
            shell.call_attention();
        }
    }

    /// A match is agreed: the two cards, and the match made ready behind them; each side's bar is its own
    /// machine's.
    fn load(&mut self, shell: &mut Shell, agreed: Agreement) {
        let Some((game, ready)) = shell.ready() else { return };
        self.ensure_stage_loaded(shell);
        if self.stage_dialog {
            self.stage_dialog = false;
            shell.nav.close("stage.");
            shell.ui().global::<PlayView>().set_stage_dialog(false);
        }
        if self.cs_prob_dialog {
            self.cs_prob_dialog = false;
            shell.nav.close("cs-prob.");
            shell.ui().global::<PlayView>().set_cs_prob_dialog(false);
        }
        if self.abd_guide_dialog {
            self.abd_guide_dialog = false;
            shell.nav.close("abd-guide.");
            shell.ui().global::<PlayView>().set_abd_guide_dialog(false);
        }
        let (presentation, recorded_presentation) = self.stage_config.resolve_presentation_with_favorites(
            &shell.games,
            &ready,
            agreed.seed,
            agreed.settings.first_to(),
            stage::FavoriteBgmConfig {
                mode: shell.settings.favorite_battle_bgm,
                favorites: &shell.settings.favorite_music,
                music_backgrounds: Some(&shell.settings.music_backgrounds),
                escalating_bgms: shell.settings.escalating_bgms_for(ready.content().game()),
            },
        );
        let (me, other) = (agreed.side, 1 - agreed.side);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let mine = view.get_card();
        let their_card_name = self.moderate_their_name(shell, &agreed.names[other]);
        let cards = [
            VersusCard { role: view.get_you(), name: shell.settings.name.as_str().into(), build: mine.name.clone(), navi: mine.navi.clone(), progress: 0.0 },
            // (The other player's card carries their name alone.)
            VersusCard { role: view.get_opponent(), name: their_card_name.as_str().into(), ..VersusCard::default() },
        ];
        let gate = Rc::new(Gate::default());
        let (said, made) = (gate.clone(), gate.clone());
        let modern_preset = if agreed.settings.modern_mode && agreed.modern_players[me] {
            shell.settings.modern_preset_for(&game)
        } else {
            None
        };
        let mut player_names = [String::new(), String::new()];
        player_names[me] = shell.settings.name.clone();
        player_names[other] = their_card_name.clone();
        shell.start_battle(BattleStart {
            owner: ScreenId::Play,
            kind: BattleKind::Online,
            game: game.clone(),
            ready: None,
            set: agreed.set.clone(),
            // (Its driver is the lobby's to give: the match's channel is there once both sides have loaded.)
            play: Played::Make(Box::new(move || made.driver.borrow_mut().take())),
            viewer: me as u8,
            // (Recorded from its first tick: `Play::battle`. A match that is agreed and never starts leaves no
            // file.)
            recorder: None,
            cards: Some(cards),
            full: true,
            // (Default GBA music or per-round presentation override; BattleStart::presentation overrides music when set.)
            music: crate::battle::BattleMusic::Background,
            gate: Some(Box::new(move |mine| {
                said.mine.set(mine);
                if said.go.get() { 1.0 } else { said.theirs.get().min(0.995) }
            })),
            presentation,
            abd_log: saito_match::abd_mode::supported(&game).then(|| crate::abd_stats::AbdLogContext {
                game: game.clone(),
                mode: "online",
                abd_mode: agreed.m.abd_mode,
                abd_chip_cap: agreed.m.abd_chip_cap,
                players: agreed.names.clone(),
            }),
            modern_preset,
            player_names,
        });
        self.close_random_prep(shell);
        self.stage = Stage::Loading { seed: agreed.seed, gate, presentation: recorded_presentation };
        self.changing = false;
        shell.nav.close("change.");
        if self.stage_dialog {
            self.stage_dialog = false;
            shell.nav.close("stage.");
            shell.ui().global::<PlayView>().set_stage_dialog(false);
        }
        if self.cs_prob_dialog {
            self.cs_prob_dialog = false;
            shell.nav.close("cs-prob.");
            shell.ui().global::<PlayView>().set_cs_prob_dialog(false);
        }
        if self.abd_guide_dialog {
            self.abd_guide_dialog = false;
            shell.nav.close("abd-guide.");
            shell.ui().global::<PlayView>().set_abd_guide_dialog(false);
        }
        self.close_rules(shell);
        self.agreed = Some(agreed);
        self.show_match(shell);
    }

    /// Back in the lobby after a match (its set over, or stopped with the link still up): the match's player
    /// is dropped, and the lobby opens again, nobody ready. `why`: what ended it, if it didn't end by itself.
    fn reopen(&mut self, shell: &mut Shell, why: Option<UserError>) {
        self.hide_result(shell);
        shell.cancel_loading();
        if shell.battle.as_ref().is_some_and(|b| b.owner == ScreenId::Play) {
            shell.end_battle();
        }
        self.maybe_upload_replay(shell);
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            lobby.reopen();
            lobby.set_modern_active(lobby.settings().modern_mode && shell.settings.modern_enabled);
        }
        if let Some(host) = &mut self.host_spectate {
            host.end_set("reopen");
        }
        self.close_random_prep(shell);
        self.stage = Stage::Lobby;
        self.ended = why;
        self.page = MatchPage::Menu;
        self.set_peek(shell, false);
        self.show(shell);
    }

    /// How the match went, over the picture once its set is over (docs/design/app-ui.md §6, "After a match"): won,
    /// lost or drawn, the round wins each side has and the match's time, which the match's player already has (no
    /// state of the battle's is kept for it). The keys are the result's while it shows. False where the set ended
    /// some other way, which shows none.
    fn show_result(&mut self, shell: &mut Shell, result: BattleResult) -> bool {
        let outcome = match result {
            BattleResult::Won => MatchOutcome::Won,
            BattleResult::Lost => MatchOutcome::Lost,
            BattleResult::Drawn => MatchOutcome::Drawn,
            _ => return false,
        };
        let (wins, losses, time, abd_game, abd_records) = {
            let Some(b) = shell.battle.as_mut() else { return false };
            b.flush_abd_rounds(false);
            let (wins, losses) = b.stage.player.battle().wins_for(b.viewer);
            // Record side 0's (P1's) perspective outcome for auto-uploading finished online replays.
            if let Some((_, recorded_outcome)) = self.recorded_replay.as_mut() {
                let (p1_wins, p2_wins) = b.stage.player.battle().wins_for(0);
                let res_str = match (result, b.viewer) {
                    (BattleResult::Won, 0) | (BattleResult::Lost, 1) => "p1",
                    (BattleResult::Lost, 0) | (BattleResult::Won, 1) => "p2",
                    (BattleResult::Drawn, _) => "draw",
                    _ => "unfinished",
                };
                *recorded_outcome = Some(crate::replays::feed::UploadOutcome {
                    score: [p1_wins as u32, p2_wins as u32],
                    result: res_str,
                });
            }
            let time = b.stage.player.ticks() as f64 / FRAME_RATE;
            (wins, losses, time, b.game.clone(), b.abd_records.clone())
        };
        let (abd_header, abd_lines) = if abd_records.is_empty() {
            (String::new(), Vec::new())
        } else {
            let ready = shell.games.ready(&abd_game);
            let graphics = ready.as_ref().map(|r| r.graphics(shell.i18n.code));
            let names = ready.as_ref().zip(graphics.as_ref()).map(|(r, g)| Names::of(r.content(), g));
            crate::abd_stats::format_result_summary(&abd_records, |key, fallback| {
                if let (Some(r), Some(n)) = (ready.as_ref(), names.as_ref())
                    && let Some(chip) = saito_match::ids::chip(r.content(), &abd_game, key)
                {
                    n.chip(chip).to_string()
                } else {
                    fallback.to_string()
                }
            })
        };
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_outcome(outcome);
        view.set_result_wins(wins as i32);
        view.set_result_losses(losses as i32);
        view.set_result_time((time * 100.0).round().min(i32::MAX as f64) as i32);
        view.set_result_abd_header(abd_header.into());
        view.set_result_abd_lines(ModelRc::new(VecModel::from(
            abd_lines.into_iter().map(slint::SharedString::from).collect::<Vec<_>>(),
        )));
        view.set_result_settled(false);
        view.set_result_ticks(0);
        view.set_result_done(false);
        view.set_result_shown(true);
        self.heard = ResultHeard::default();
        self.set_peek(shell, false);
        shell.cover_battle("result.", Some(Key::new("result.go", 0)));
        true
    }

    /// Whether the match's result is over the picture.
    fn result_shown(&self) -> bool {
        matches!(self.stage, Stage::Match { result: Some(Ended { shown: true, .. }) })
    }

    /// CONTINUE: the result settles where it still moves; settled, the player goes on to the lobby.
    fn go_on(&mut self, shell: &mut Shell) {
        if !self.result_shown() {
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        if !view.get_result_done() && !view.get_result_settled() {
            view.set_result_settled(true);
            return;
        }
        self.reopen(shell, None);
    }

    fn hide_result(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        if view.get_result_shown() {
            view.set_result_shown(false);
            view.set_result_abd_header(Default::default());
            view.set_result_abd_lines(Default::default());
            shell.cover_battle("result.", None);
        }
    }

    /// The result's sounds, the game's own: its cursor's as its numbers tick (not more often than
    /// `TICK_SPACING`), its confirm as the last one comes to its value.
    fn result_sounds(&mut self, shell: &mut Shell, now: Instant) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        if self.heard.done {
            return;
        }
        if view.get_result_done() {
            self.heard.done = true;
            shell.sound.play(Cue::Pick);
            return;
        }
        let ticks = view.get_result_ticks();
        if ticks > self.heard.ticks && self.heard.at.is_none_or(|at| now.saturating_duration_since(at) >= TICK_SPACING) {
            self.heard = ResultHeard { ticks, at: Some(now), done: false };
            shell.sound.play(Cue::Cursor);
        }
    }

    /// The match's settings as they stand: the lobby's, or while the host waits for the other player its own.
    fn match_settings(&mut self) -> Option<Settings> {
        match self.session.as_mut().and_then(Session::lobby) {
            Some(lobby) => Some(lobby.settings().clone()),
            None => self.waiting.clone(),
        }
    }

    /// The match's settings as the player's controls change them: the host's alone (the user: "only the host
    /// should be able to change rules"; a joiner's lobby changes nothing, and its controls are unavailable), in
    /// the lobby or while it waits for the other player (what the lobby will start on). What the host sets is
    /// remembered for its next lobby.
    fn change_settings(&mut self, shell: &mut Shell, change: impl FnOnce(&mut Settings)) {
        let changed = if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            let mut settings = lobby.settings().clone();
            change(&mut settings);
            lobby.propose(settings.clone()).then_some(settings)
        } else if let Some(waiting) = &mut self.waiting {
            change(waiting);
            Some(waiting.clone())
        } else {
            None
        };
        if let Some(settings) = changed {
            Self::remember_settings(shell, &settings);
        }
        self.ended = None;
    }

    fn set_first_to(&mut self, shell: &mut Shell, wins: u8) {
        self.change_settings(shell, |s| s.set_first_to(wins));
    }

    fn set_open(&mut self, shell: &mut Shell, open: bool) {
        self.change_settings(shell, |s| s.open_setups = open);
    }

    fn cycle_random_battle(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let next = match self.live.random_battle {
            None => Some(saito_match::RandomRank::Rank1),
            Some(saito_match::RandomRank::Rank1) => Some(saito_match::RandomRank::Rank2),
            Some(saito_match::RandomRank::Rank2) => Some(saito_match::RandomRank::Rank3),
            Some(saito_match::RandomRank::Rank3) => None,
        };
        self.change_settings(shell, |s| {
            if saito_match::random_battle::supported(&s.game) {
                s.random_battle = next;
            }
        });
    }

    fn cycle_abd_mode(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let current = self.live.abd_mode;
        self.change_settings(shell, |s| {
            if saito_match::abd_mode::supported(&s.game) {
                s.abd_mode = current.next_for(&s.game);
            }
        });
    }

    fn pick_abd_cap(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let options: Vec<String> = {
            let ui = shell.ui();
            let view = ui.global::<PlayView>();
            (0..=9i32).map(|c| view.invoke_abd_cap_choice(c).into()).collect()
        };
        let selected = self.live.abd_chip_cap.map_or(0, |c| (c as usize).min(9));
        shell.pick("lobby.abd-cap", 0, options, selected);
    }

    fn set_abd_chip_cap(&mut self, shell: &mut Shell, cap: Option<u8>) {
        if !self.is_host() {
            return;
        }
        self.change_settings(shell, |s| {
            if saito_match::abd_mode::chip_cap_allowed(&s.game, cap) {
                s.abd_chip_cap = cap;
            }
        });
    }

    fn toggle_extra_rule(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        self.change_settings(shell, |s| {
            let caps = saito_match::capabilities::for_game(&s.game);
            if caps.all_guard_toggle {
                s.all_guard_disabled = !s.all_guard_disabled;
            } else if caps.dark_cut_in_fix {
                s.dark_cut_in_fix = !s.dark_cut_in_fix;
            } else if caps.cut_in_toggle {
                s.cut_in_enabled = !s.cut_in_enabled;
            } else if caps.dimming_counter_toggle {
                s.dimming_counter = s.dimming_counter.next();
            }
        });
    }

    fn toggle_prism_flash(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        self.change_settings(shell, |s| {
            if saito_match::capabilities::for_game(&s.game).prism_flash_toggle {
                s.prism_flash = !s.prism_flash;
            }
        });
    }

    fn toggle_balloon_999(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        self.change_settings(shell, |s| {
            if saito_match::capabilities::for_game(&s.game).balloon_999_toggle {
                s.balloon_999 = !s.balloon_999;
            }
        });
    }

    fn cycle_stage_weight_class(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        self.change_settings(shell, |s| {
            if saito_match::capabilities::for_game(&s.game).stage_weight_class {
                s.stage_weight_class = s.stage_weight_class.next();
            }
        });
    }

    fn toggle_sun_enabled(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let changed = if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            let next = !lobby.settings().sun_enabled;
            lobby.set_sun_enabled(next).then(|| lobby.settings().clone())
        } else if let Some(waiting) = &mut self.waiting {
            if saito_match::capabilities::for_game(&waiting.game).ds_sun_toggle {
                waiting.sun_enabled = !waiting.sun_enabled;
                Some(waiting.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(settings) = changed {
            Self::remember_settings(shell, &settings);
        }
        self.ended = None;
    }

    fn toggle_ds_shout_max_only(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let changed = if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            let next = !lobby.settings().ds_shout_max_only;
            lobby.set_ds_shout_max_only(next).then(|| lobby.settings().clone())
        } else if let Some(waiting) = &mut self.waiting {
            if saito_match::capabilities::for_game(&waiting.game).ds_shout_toggle && waiting.ruleset.allow_ds {
                waiting.ds_shout_max_only = !waiting.ds_shout_max_only;
                Some(waiting.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(settings) = changed {
            Self::remember_settings(shell, &settings);
        }
        self.ended = None;
    }

    fn cycle_tournament_intro(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let next_of = |cur: saito_battle::setup::TournamentIntroMode| match cur {
            saito_battle::setup::TournamentIntroMode::Off => saito_battle::setup::TournamentIntroMode::Auto,
            saito_battle::setup::TournamentIntroMode::Auto => saito_battle::setup::TournamentIntroMode::On,
            saito_battle::setup::TournamentIntroMode::On => saito_battle::setup::TournamentIntroMode::Off,
        };
        let changed = if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            let next = next_of(lobby.settings().tournament_intro);
            lobby.set_tournament_intro(next).then(|| lobby.settings().clone())
        } else if let Some(waiting) = &mut self.waiting {
            waiting.tournament_intro = next_of(waiting.tournament_intro);
            Some(waiting.clone())
        } else {
            None
        };
        if let Some(settings) = changed {
            Self::remember_settings(shell, &settings);
        }
        self.ended = None;
    }

    fn toggle_modern_mode(&mut self, shell: &mut Shell) {
        if !self.is_host() {
            return;
        }
        let my_pref = shell.settings.modern_enabled;
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            if saito_frontend::modern::presets_for_game(&lobby.settings().game).is_empty() {
                return;
            }
            let next = !lobby.settings().modern_mode;
            if lobby.set_modern_mode(next) {
                lobby.set_modern_active(next && my_pref);
            }
        } else if let Some(waiting) = &mut self.waiting {
            if saito_frontend::modern::presets_for_game(&waiting.game).is_empty() {
                return;
            }
            waiting.modern_mode = !waiting.modern_mode;
            let active_preset = if waiting.modern_mode && my_pref {
                shell.settings.modern_preset_for(&waiting.game)
            } else {
                None
            };
            shell.set_battle_modern_preset(active_preset);
        }
        // NOTE: Do NOT call `remember_settings` for `modern_mode` — new lobbies must always default to Classic.
        shell.sound.play(Cue::Pick);
        self.ended = None;
        self.show_live(shell);
    }

    fn toggle_my_modern(&mut self, shell: &mut Shell) {
        let Some(settings) = self.match_settings() else { return };
        if !settings.modern_mode || self.live.ready || saito_frontend::modern::presets_for_game(&settings.game).is_empty() {
            shell.sound.play(Cue::Refused);
            return;
        }
        shell.settings.modern_enabled = !shell.settings.modern_enabled;
        shell.save_settings();
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            lobby.set_modern_active(shell.settings.modern_enabled);
        } else if self.waiting.as_ref().is_some_and(|w| w.modern_mode) {
            let active_preset = shell.settings.modern_enabled.then(|| shell.settings.modern_preset_for(&settings.game)).flatten();
            shell.set_battle_modern_preset(active_preset);
        }
        shell.sound.play(Cue::Pick);
        self.ended = None;
        self.show_live(shell);
    }

    fn pick_my_modern_preset(&mut self, shell: &mut Shell) {
        let Some(settings) = self.match_settings() else { return };
        if !settings.modern_mode || self.live.ready {
            shell.sound.play(Cue::Refused);
            return;
        }
        let presets = saito_frontend::modern::presets_for_game(&settings.game);
        if presets.is_empty() {
            return;
        }
        let current = shell.settings.modern_preset_for(&settings.game).map(|p| p.id);
        let chosen = current.and_then(|id| presets.iter().position(|p| p.id == id)).unwrap_or(0);
        let options: Vec<String> = presets.iter().map(|p| crate::modern::preset_label(shell, p)).collect();
        shell.pick("lobby.my-modern-preset", 0, options, chosen);
    }

    fn step_my_modern_preset(&mut self, shell: &mut Shell, by: i32) {
        let Some(settings) = self.match_settings() else { return };
        if !settings.modern_mode || self.live.ready {
            return;
        }
        let presets = saito_frontend::modern::presets_for_game(&settings.game);
        if presets.is_empty() {
            return;
        }
        let current = shell.settings.modern_preset_for(&settings.game).map(|p| p.id);
        let at = current.and_then(|id| presets.iter().position(|p| p.id == id)).unwrap_or(0) as i32;
        let next = (at + by).rem_euclid(presets.len() as i32) as usize;
        let chosen_preset = presets[next];
        shell.settings.set_modern_preset_for(&settings.game, chosen_preset.id);
        shell.save_settings();
        if self.waiting.as_ref().is_some_and(|w| w.modern_mode) && shell.settings.modern_enabled {
            shell.set_battle_modern_preset(Some(chosen_preset));
        }
        self.show_live(shell);
    }

    fn choose_my_modern_preset(&mut self, shell: &mut Shell, choice: i32) {
        let Some(settings) = self.match_settings() else { return };
        if !settings.modern_mode || self.live.ready {
            return;
        }
        let presets = saito_frontend::modern::presets_for_game(&settings.game);
        if let Some(chosen_preset) = presets.get(choice.max(0) as usize) {
            shell.settings.set_modern_preset_for(&settings.game, chosen_preset.id);
            shell.save_settings();
            if self.waiting.as_ref().is_some_and(|w| w.modern_mode) && shell.settings.modern_enabled {
                shell.set_battle_modern_preset(Some(chosen_preset));
            }
            self.show_live(shell);
        }
    }

    fn set_cs_prob_fix(&mut self, shell: &mut Shell, fix: saito_match::CsProbFix) {
        if !self.is_host() {
            return;
        }
        self.change_settings(shell, |s| {
            if saito_match::cs_prob_fix::supported(&s.game) {
                s.cs_prob_fix = fix.clamp_for(&s.game);
            }
        });
        shell.sound.play(Cue::Pick);
        self.show_cs_prob(shell);
    }

    fn toggle_cs_prob_item(&mut self, shell: &mut Shell, index: i32) {
        if !self.is_host() {
            return;
        }
        let Some(game) = self.match_settings().map(|s| s.game) else { return };
        let Some(entry) = saito_match::cs_prob_fix::effects(&game).get(index.max(0) as usize) else { return };
        let next = self.live.cs_prob_fix.toggled(entry.bit);
        self.set_cs_prob_fix(shell, next);
    }

    fn show_cs_prob(&mut self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_cs_prob_dialog(self.cs_prob_dialog);
        let (game, fix) = match self.match_settings() {
            Some(s) => (s.game, s.cs_prob_fix),
            None => return,
        };
        let total = saito_match::cs_prob_fix::effects(&game).len() as i32;
        view.set_cs_prob_supported(total > 0);
        view.set_cs_prob_count(fix.count(&game) as i32);
        view.set_cs_prob_total(total);
        view.set_cs_prob_recommended(fix.is_recommended(&game));
        if self.cs_prob_dialog {
            view.set_cs_prob_items(cs_prob_items(shell, &game, fix));
        }
    }

    fn open_cs_prob_dialog(&mut self, shell: &mut Shell) {
        let Some(game) = self.match_settings().map(|s| s.game) else { return };
        if !saito_match::cs_prob_fix::supported(&game) {
            return;
        }
        if matches!(self.stage, Stage::Waiting) && practice::running(shell) {
            practice::stop(shell);
        }
        self.cs_prob_dialog = true;
        let focus = if self.is_host() { Key::new("cs-prob.list.item", 0) } else { Key::new("cs-prob.close", 0) };
        shell.nav.open("cs-prob.", focus);
        self.show_cs_prob(shell);
    }

    fn close_cs_prob_dialog(&mut self, shell: &mut Shell) {
        if !self.cs_prob_dialog {
            return;
        }
        self.cs_prob_dialog = false;
        shell.nav.close("cs-prob.");
        shell.ui().global::<PlayView>().set_cs_prob_dialog(false);
        if matches!(self.stage, Stage::Waiting) && !shell.scale.handheld() {
            self.train(shell);
        }
    }

    /// The Custom timer stepped `by`: through the match's time limits, then none (∞), and around.
    fn step_custom_time(&mut self, shell: &mut Shell, by: i32) {
        let choices: Vec<Option<u16>> = saito_match::CUSTOM_SCREEN_TIMES.into_iter().map(Some).chain([None]).collect();
        let now = choices.iter().position(|&c| c == self.live.custom_time).unwrap_or(0) as i32;
        let time = choices[(now + by).rem_euclid(choices.len() as i32) as usize];
        self.change_settings(shell, |s| s.custom_screen_time = time);
    }

    /// The host picks the match's ruleset (a joiner's lobby changes nothing): it is the one this player last chose,
    /// remembered (the one a new build is made for).
    fn set_ruleset(&mut self, shell: &mut Shell, picked: &Pickable) {
        if let Some(game) = shell.game().map(str::to_string) {
            rulesets::remember(shell, &game, &picked.ruleset.name);
        }
        self.change_settings(shell, |s| s.ruleset = picked.ruleset.clone());
    }

    /// Top-level ruleset choices for the lobby's tiered picker: built-in classes (`masters`, `senior`,
    /// `gate` when supported) followed by the player's own custom rulesets.
    fn lobby_ruleset_entries(&mut self, shell: &Shell) -> Option<(Vec<Pickable>, usize)> {
        let kit = builds::kit(shell)?;
        let settings = self.match_settings()?;
        let picks = rulesets::pickable(&kit);
        let current_tier = match &settings.ruleset.name {
            saito_match::ruleset::Name::Preset(id) => rulesets::preset_tier(id),
            _ => None,
        };
        let mut entries: Vec<Pickable> = Vec::new();
        for class in [rulesets::PresetClass::Masters, rulesets::PresetClass::Senior, rulesets::PresetClass::Gate] {
            let base = saito_match::ruleset::Name::Preset(class.base_id().to_string());
            if let Some(pick) = picks.iter().find(|p| p.ruleset.name == base) {
                entries.push(pick.clone());
            }
        }
        // Include standalone built-in presets not in the tiered Masters/Senior/Gate family (e.g. EXE3's `unrestricted`).
        for pick in &picks {
            if let saito_match::ruleset::Name::Preset(id) = &pick.ruleset.name
                && rulesets::preset_tier(id).is_none()
            {
                entries.push(pick.clone());
            }
        }
        for pick in &picks {
            if matches!(pick.ruleset.name, saito_match::ruleset::Name::Own(_)) {
                entries.push(pick.clone());
            }
        }
        let at = if let Some(tier) = current_tier {
            let base = saito_match::ruleset::Name::Preset(tier.class.base_id().to_string());
            entries.iter().position(|p| p.ruleset.name == base).unwrap_or(0)
        } else {
            entries.iter().position(|p| p.ruleset.name == settings.ruleset.name).unwrap_or(0)
        };
        Some((entries, at))
    }

    /// The lobby's top-level Ruleset stepped or chosen (the host's).
    /// Choosing a built-in class preserves compatible tier toggles (`5ds` between Masters/Senior, `mixed` across classes).
    fn pick_ruleset(&mut self, shell: &mut Shell, at: i32, by: i32) {
        let Some((entries, now)) = self.lobby_ruleset_entries(shell) else { return };
        if entries.is_empty() || !self.is_host() {
            return;
        }
        let at = if by == 0 { at } else { now as i32 + by };
        let chosen = entries[at.rem_euclid(entries.len() as i32) as usize].clone();
        if let saito_match::ruleset::Name::Preset(id) = &chosen.ruleset.name
            && let Some(target) = rulesets::preset_tier(id)
            && let Some(kit) = builds::kit(shell)
            && let Some(settings) = self.match_settings()
        {
            let current = match &settings.ruleset.name {
                saito_match::ruleset::Name::Preset(cur) => rulesets::preset_tier(cur),
                _ => None,
            };
            let (sub, mixed) = match current {
                Some(cur) => {
                    let same_sub_family = (cur.class == rulesets::PresetClass::Gate) == (target.class == rulesets::PresetClass::Gate);
                    (if same_sub_family { cur.sub } else { false }, cur.mixed)
                }
                None => (false, false),
            };
            let target_id = target.class.preset_id(&kit.game, sub, mixed);
            let picks = rulesets::pickable(&kit);
            if let Some(resolved) = picks.into_iter().find(|p| p.ruleset.name == saito_match::ruleset::Name::Preset(target_id.to_string())) {
                self.set_ruleset(shell, &resolved);
                return;
            }
        }
        self.set_ruleset(shell, &chosen);
    }

    /// Set the Level 2 built-in ruleset toggle (`5ds` for EXE5 Masters/Senior, `party` for EXE5 Gate).
    fn set_ruleset_sub(&mut self, shell: &mut Shell, sub: bool) {
        if !self.is_host() || self.live.random_battle.is_some() {
            return;
        }
        let Some(kit) = builds::kit(shell) else { return };
        if !saito_match::capabilities::for_game(&kit.game).ruleset_sub_modes {
            return;
        }
        let Some(settings) = self.match_settings() else { return };
        let saito_match::ruleset::Name::Preset(id) = &settings.ruleset.name else { return };
        let Some(tier) = rulesets::preset_tier(id) else { return };
        if tier.sub == sub {
            return;
        }
        let target_id = tier.class.preset_id(&kit.game, sub, tier.mixed);
        if let Some(resolved) = rulesets::pickable(&kit).into_iter().find(|p| p.ruleset.name == saito_match::ruleset::Name::Preset(target_id.to_string())) {
            self.set_ruleset(shell, &resolved);
        }
    }

    /// Set the Level 3 built-in ruleset toggle (`mixed` versions across EXE4/EXE5/EXE6).
    fn set_ruleset_mixed(&mut self, shell: &mut Shell, mixed: bool) {
        if !self.is_host() || self.live.random_battle.is_some() {
            return;
        }
        let Some(kit) = builds::kit(shell) else { return };
        let Some(settings) = self.match_settings() else { return };
        let saito_match::ruleset::Name::Preset(id) = &settings.ruleset.name else { return };
        let Some(tier) = rulesets::preset_tier(id) else { return };
        if tier.mixed == mixed {
            return;
        }
        let target_id = tier.class.preset_id(&kit.game, tier.sub, mixed);
        if let Some(resolved) = rulesets::pickable(&kit).into_iter().find(|p| p.ruleset.name == saito_match::ruleset::Name::Preset(target_id.to_string())) {
            self.set_ruleset(shell, &resolved);
        }
    }

    /// Whether this player hosts the lobby (and so chooses the match's settings): its lobby's role, or while it
    /// waits for the other player, an invite out or this machine hosting.
    fn is_host(&mut self) -> bool {
        match self.session.as_mut() {
            Some(session) if matches!(self.stage, Stage::Waiting) => matches!(session.way, Way::Invite | Way::Host),
            Some(session) => session.lobby().is_some_and(|l| l.role() == saito_frontend::lobby::Role::Host),
            None => false,
        }
    }

    /// EDIT (the host's) or VIEW (the joiner's): the lobby's ruleset's page, over the lobby. The host's own
    /// ruleset can be changed there, and a change is the match's at once; a preset, or the host's ruleset seen by
    /// the joiner, is read alone. (While the host waits for the other player, the practice battle stops under it,
    /// as the page takes the keys, and starts again on what its menu was left at as it closes.)
    fn open_rules(&mut self, shell: &mut Shell) {
        let host = self.is_host();
        let (Some(kit), Some(ruleset)) = (builds::kit(shell), self.match_settings().map(|s| s.ruleset)) else { return };
        if matches!(self.stage, Stage::Waiting) && practice::running(shell) {
            practice::stop(shell);
        }
        let shown = match host {
            true => rulesets::pickable(&kit).into_iter().find(|p| p.ruleset == ruleset),
            false => None,
        };
        let shown = shown.unwrap_or(Pickable { ruleset, path: None });
        let back = shell.ui().global::<saito_ui::RulesetView>().get_lobby_word().to_string();
        shell.sound.play(Cue::Pick);
        self.rules = RulesPage::open(shell, kit, shown, !host, &back);
        // (A page that didn't open gives the wait its practice battle back.)
        if self.rules.is_none() && matches!(self.stage, Stage::Waiting) && !shell.scale.handheld() {
            self.train(shell);
        }
    }

    /// The ruleset's page closed (Back), or gone with the lobby. (Waiting for the other player on a desktop, the
    /// practice battle starts again.)
    fn close_rules(&mut self, shell: &mut Shell) {
        if let Some(page) = self.rules.take() {
            page.close(shell);
            if matches!(self.stage, Stage::Waiting) && !shell.scale.handheld() {
                self.train(shell);
            }
        }
    }

    /// What the ruleset's page did: the ruleset it shows changed, or is another (a copy), and is the match's
    /// (the host's) and the one the player last chose; renamed, the builds made for it are by its new name (their
    /// files are already); or it was deleted, and the game's first preset is.
    fn ruleset_outcome(&mut self, shell: &mut Shell, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Changed(picked) => {
                self.rulesets_changed_in_room = true;
                self.set_ruleset(shell, &picked);
            }
            Outcome::Renamed { from, to } => {
                self.rulesets_changed_in_room = true;
                for build in &mut self.builds {
                    build.follow_rename(&from, &to);
                }
                self.set_ruleset(shell, &to);
            }
            Outcome::Deleted => {
                self.rulesets_changed_in_room = true;
                self.rules = None;
                if let Some(first) = builds::kit(shell).and_then(|kit| rulesets::pickable(&kit).into_iter().next()) {
                    self.set_ruleset(shell, &first);
                }
            }
        }
        self.show_live(shell);
    }

    fn set_delay(&mut self, shell: &mut Shell, by: i32) {
        shell.settings.step_input_delay(by);
        shell.save_settings();
        let in_match = matches!(self.stage, Stage::Match { .. });
        let mut auto_frames = self.live.auto_delay_frames.map_or(-1, |d| d as i32);
        if let Some(b) = &mut shell.battle {
            let next = if shell.settings.auto_input_delay && in_match {
                let live_ping = b
                    .stage
                    .player
                    .net_status()
                    .and_then(|n| n.ping_ms.map(|ms| saito_frontend::connection::Ping { ms, jitter_ms: n.jitter_ms.unwrap_or(0.0) }))
                    .or_else(|| self.session.as_ref().and_then(Session::ping));
                let resolved = shell.settings.resolved_input_delay(live_ping);
                auto_frames = resolved as i32;
                resolved
            } else {
                shell.settings.input_delay
            };
            b.stage.player.set_input_delay(next);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_auto_input_delay(shell.settings.auto_input_delay);
        view.set_input_delay(shell.settings.input_delay as i32);
        view.set_auto_input_delay_frames(auto_frames);
    }

    fn set_full_screen(&mut self, shell: &mut Shell, on: bool) {
        settings::set_full_screen(shell, on);
        self.show_match(shell);
    }

    fn set_enhancement(&mut self, shell: &mut Shell, id: &str, on: Option<bool>) {
        settings::set_enhancement(shell, id, on);
        self.show_match(shell);
    }

    fn set_exe3_hud_style(&mut self, shell: &mut Shell, style: crate::settings::Exe3HudStylePref) {
        settings::set_exe3_hud_style(shell, style);
        self.show_match(shell);
    }

    fn set_opponent_hp_position(&mut self, shell: &mut Shell, pos: crate::settings::OpponentHpPositionPref) {
        settings::set_opponent_hp_position(shell, pos);
        self.show_match(shell);
    }

    fn set_opponent_name_display(&mut self, shell: &mut Shell, mode: crate::settings::OpponentNameDisplayPref) {
        settings::set_opponent_name_display(shell, mode);
        self.show_match(shell);
    }

    fn set_keyboard_only_custom(&mut self, shell: &mut Shell, on: bool) {
        settings::set_keyboard_only_custom(shell, on);
        self.show_match(shell);
    }

    fn set_watch_inputs(&mut self, shell: &mut Shell, on: bool) {
        self.watch_inputs = on;
        if on {
            shell.settings.remembered.insert(REMEMBERED_WATCH_INPUTS.into(), "1".into());
        } else {
            shell.settings.remembered.remove(REMEMBERED_WATCH_INPUTS);
        }
        shell.save_settings();
        shell.ui().global::<PlayView>().set_watch_inputs(on);
        self.sync_watch_inputs(shell);
    }

    fn sync_watch_inputs(&mut self, shell: &Shell) {
        let held = if self.watch_inputs {
            self.watching.as_ref().and_then(WatchSession::held_inputs).unwrap_or([0, 0])
        } else {
            [0, 0]
        };
        if held != self.watch_held {
            self.watch_held = held;
            let ui = shell.ui();
            let view = ui.global::<PlayView>();
            view.set_watch_held_top(held[0] as i32);
            view.set_watch_held_bottom(held[1] as i32);
        }
    }

    fn set_levels(&mut self, shell: &mut Shell, music: u32, effects: u32) {
        (shell.settings.music, shell.settings.effects) = (music.min(100), effects.min(100));
        shell.set_sound_levels(shell.settings.effective_music(), shell.settings.effective_effects());
        shell.save_settings();
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_music(shell.settings.music as i32);
        view.set_effects(shell.settings.effects as i32);
        view.set_music_muted(shell.settings.music_muted);
        view.set_effects_muted(shell.settings.effects_muted);
    }

    fn toggle_mute(&mut self, shell: &mut Shell, music: bool) {
        if music {
            shell.settings.music_muted = !shell.settings.music_muted;
        } else {
            shell.settings.effects_muted = !shell.settings.effects_muted;
        }
        shell.set_sound_levels(shell.settings.effective_music(), shell.settings.effective_effects());
        shell.save_settings();
        if !shell.settings.effects_muted {
            shell.sound.play(Cue::Pick);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_music_muted(shell.settings.music_muted);
        view.set_effects_muted(shell.settings.effects_muted);
    }

    // ---- What is shown -----------------------------------------------------------------------------------

    /// Moderate an incoming P2P opponent name using the local custom blocklist plus a cached
    /// online check against `/api/check-name`. Masks unverified or rejected names as `"Player"`.
    fn moderate_their_name(&mut self, shell: &Shell, raw: &str) -> String {
        if let Some((checked_name, slot)) = &self.their_name_check {
            let arrived = slot.borrow_mut().take();
            if let Some(outcome) = arrived {
                let name = checked_name.clone();
                self.their_name_check = None;
                match outcome {
                    crate::moderation::NameCheckOutcome::Allowed(_) => {
                        self.their_name_verdicts.insert(name, true);
                    }
                    crate::moderation::NameCheckOutcome::Blocked => {
                        self.their_name_verdicts.insert(name, false);
                    }
                    crate::moderation::NameCheckOutcome::RateLimited | crate::moderation::NameCheckOutcome::Unavailable(_) => {
                        // Do not poison the cache on transient errors; fall back to local check below.
                    }
                }
            }
        }
        let cleaned = crate::settings::clean_name(raw);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if crate::moderation::is_safe_default(trimmed) {
            return crate::moderation::DEFAULT_PLAYER_NAME.to_string();
        }
        if crate::moderation::is_locally_blocked(trimmed) {
            return crate::moderation::DEFAULT_PLAYER_NAME.to_string();
        }
        if let Some(&allowed) = self.their_name_verdicts.get(trimmed) {
            return if allowed { trimmed.to_string() } else { crate::moderation::DEFAULT_PLAYER_NAME.to_string() };
        }
        if let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) {
            let already_checking = self.their_name_check.as_ref().is_some_and(|(n, _)| n == trimmed);
            if !already_checking {
                let candidate = trimmed.to_string();
                let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
                let slot_bg = slot.clone();
                let candidate_bg = candidate.clone();
                self.their_name_check = Some((candidate, slot));
                let _ = slint::spawn_local(async move {
                    let outcome = crate::moderation::check_name_online(&base, &candidate_bg).await;
                    *slot_bg.borrow_mut() = Some(outcome);
                });
            }
            return crate::moderation::DEFAULT_PLAYER_NAME.to_string();
        }
        trimmed.to_string()
    }

    /// The lobby's own state, told to the UI where it changed: the lobby's, or while the host waits for the other
    /// player the settings it holds, and this player's build checked under them.
    fn show_live(&mut self, shell: &mut Shell) {
        let waiting = self.waiting.clone().filter(|_| matches!(self.stage, Stage::Waiting));
        if let Some(settings) = &waiting
            && self.wait_checked.as_ref().is_none_or(|(checked, ..)| checked != settings)
            && let (Some((_, ready)), Some(rulesets)) = (shell.ready(), builds::kit(shell).and_then(|kit| kit.rulesets()))
            && let Some(side) = self.build().and_then(|b| b.side_for(ready.content(), settings.abd_mode))
        {
            let problems = if settings.random_battle.is_some() {
                Vec::new()
            } else {
                settings.checked(ready.content(), &rulesets, &side).problems
            };
            self.wait_checked = Some((settings.clone(), rulesets, problems));
        }
        let waited = waiting.and(self.wait_checked.clone());
        let Some(session) = &mut self.session else { return };
        if let Some(lobby) = session.lobby() {
            let desired = lobby.settings().modern_mode && shell.settings.modern_enabled;
            if desired != lobby.my_modern_active() && (!lobby.ready() || !lobby.settings().modern_mode) {
                lobby.set_modern_active(desired);
            }
        }
        let reconnecting = session.reconnecting();
        let ping = session.ping();
        // (The screenshot pass shows one round trip: what two players of one process measure moves about.)
        let steady = tour::steady_ping(shell.still).filter(|_| ping.is_some());
        let (settings, rulesets, problems, host, (ready, their_ready), their, (my_modern_active, their_modern_active)) = match (session.lobby(), waited) {
            (Some(lobby), _) => (
                lobby.settings().clone(),
                lobby.rulesets().clone(),
                lobby.problems().to_vec(),
                lobby.role() == saito_frontend::lobby::Role::Host,
                (lobby.ready(), lobby.their_ready()),
                lobby.their_present().then(|| lobby.their_name().unwrap_or_default().to_string()),
                (lobby.my_modern_active(), lobby.their_modern_active()),
            ),
            (None, Some((settings, rulesets, problems))) => {
                let my_modern = settings.modern_mode && shell.settings.modern_enabled;
                (settings, rulesets, problems, true, (false, false), None, (my_modern, false))
            }
            (None, None) => return,
        };
        let my_modern_preset = shell
            .settings
            .modern_preset_for(&settings.game)
            .map(|p| crate::modern::preset_short_label(shell, p))
            .unwrap_or_default();
        let their_shown = their.as_deref().map(|n| self.moderate_their_name(shell, n));
        let live = Live {
            their_present: their.is_some(),
            their_name: their_shown.unwrap_or_default(),
            ready,
            their_ready,
            first_to: settings.first_to() as i32,
            ruleset: Some(settings.ruleset.clone()),
            host,
            open: settings.open_setups,
            custom_time: settings.custom_screen_time,
            random_battle: settings.random_battle,
            abd_mode: settings.abd_mode,
            abd_chip_cap: settings.abd_chip_cap,
            cs_prob_fix: settings.cs_prob_fix,
            all_guard_disabled: settings.all_guard_disabled,
            dark_cut_in_fix: settings.dark_cut_in_fix,
            cut_in_enabled: settings.cut_in_enabled,
            prism_flash: settings.prism_flash,
            balloon_999: settings.balloon_999,
            dimming_counter: settings.dimming_counter,
            stage_weight_class: settings.stage_weight_class,
            sun_enabled: settings.sun_enabled,
            ds_shout_max_only: settings.ds_shout_max_only,
            tournament_intro: settings.tournament_intro,
            modern_mode: settings.modern_mode,
            my_modern_active,
            their_modern_active,
            my_modern_preset,
            bars: if reconnecting.is_some() { 0 } else { steady.map_or(ping.map_or(0, |p| p.quality().bars() as i32), |s| s.0) },
            ping: if reconnecting.is_some() { -1 } else { steady.map_or(ping.map_or(-1, |p| p.ms.round() as i32), |s| s.1) },
            auto_delay_frames: if reconnecting.is_some() {
                None
            } else {
                steady
                    .map(|s| saito_frontend::connection::suggested_input_delay(s.1 as f64, 0.0))
                    .or_else(|| ping.map(saito_frontend::connection::Ping::suggested_input_delay))
            },
            // (A build the settings can't play: the lobby's own check, typed; while the host waits, the same check
            // of the build it brings.)
            note: Some(match (reconnecting, ready, their_ready) {
                (Some(_), ..) => LobbyNote::Reconnecting,
                (None, ..) if !problems.is_empty() => LobbyNote::Unusable,
                (None, false, true) => LobbyNote::You,
                (None, true, false) => LobbyNote::Them,
                (None, false, false) | (None, true, true) => LobbyNote::None,
            }),
            problems,
            seconds: reconnecting.unwrap_or(0) as i32,
        };
        if live == self.live {
            return;
        }
        // A mark stamps as its player turns ready.
        if live.ready && !self.live.ready {
            self.ready_seq += 1;
        }
        if live.their_ready && !self.live.their_ready {
            self.their_ready_seq += 1;
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_their_present(live.their_present);
        view.set_their_name(live.their_name.as_str().into());
        view.set_ready(live.ready);
        view.set_their_ready(live.their_ready);
        view.set_ready_seq(self.ready_seq);
        view.set_their_ready_seq(self.their_ready_seq);
        view.set_first_to(live.first_to);
        view.set_host(live.host);
        if let (Some(ruleset), Some((_, ready))) = (&live.ruleset, shell.ready()) {
            let graphics = ready.graphics(shell.i18n.code);
            let names = Names::of(ready.content(), &graphics);
            let tier = match &ruleset.name {
                saito_match::ruleset::Name::Preset(id) => rulesets::preset_tier(id),
                _ => None,
            };
            if let Some(tier) = tier {
                let class_name = saito_match::ruleset::Name::Preset(tier.class.base_id().to_string());
                view.set_ruleset(rulesets::shown_name(&names, &class_name).into());
                view.set_ruleset_tiered(true);
                view.set_ruleset_sub_kind(if saito_match::capabilities::for_game(&settings.game).ruleset_sub_modes {
                    if tier.class == rulesets::PresetClass::Gate { 2 } else { 1 }
                } else {
                    0
                });
                view.set_ruleset_sub(tier.sub);
                view.set_ruleset_mixed(tier.mixed);
            } else {
                view.set_ruleset(rulesets::shown_name(&names, &ruleset.name).into());
                view.set_ruleset_tiered(false);
                view.set_ruleset_sub_kind(0);
                view.set_ruleset_sub(false);
                view.set_ruleset_mixed(false);
            }
        }
        // The builds CHANGE BUILD offers are checked under the lobby's ruleset and ABD mode, where either changed.
        let abd_changed = live.abd_mode != self.live.abd_mode;
        if (live.ruleset != self.live.ruleset || abd_changed)
            && let Some(ruleset) = &live.ruleset
        {
            self.check_builds_for(shell, Some(shelf::Under { rulesets: &rulesets, ruleset }), live.abd_mode);
            // (A joiner viewing the host's ruleset sees each change as it comes.)
            if live.ruleset != self.live.ruleset
                && let Some(page) = self.rules.as_mut()
            {
                page.follow(shell, ruleset);
            }
        }
        // Automatically switch the lobby's active side to this build's matching ABD profile (GBA / LC / 5DS).
        if abd_changed
            && let Some((_, ready)) = shell.ready()
            && let Some(resolved) = self.build().and_then(|b| b.side_for(ready.content(), live.abd_mode))
            && let Some(lobby) = self.session.as_mut().and_then(Session::lobby)
            && *lobby.side() != resolved
        {
            lobby.set_side(resolved);
        }
        // (The build's problems in the player's words, as the editor's header says them: the first and "+n more".)
        if live.problems != self.live.problems || live.ruleset != self.live.ruleset || live.random_battle != self.live.random_battle {
            let said = match (live.problems.is_empty(), shell.ready()) {
                (false, Some((game, ready))) => Some(words::problems(shell, &game, &ready, &live.problems)),
                _ => None,
            };
            let line = said.map(|said| UserError::BuildUnusable { reason: Some(said).filter(|s| !s.is_empty()) }.line(&ui));
            view.set_note_problem(line.unwrap_or_default().into());
            // Update `self.live.random_battle` before refreshing the card so the Rank stats preview matches immediately.
            self.live.random_battle = live.random_battle;
            self.show_card(shell);
        }
        view.set_open(live.open);
        view.set_custom_time(live.custom_time.map_or(0, i32::from));
        view.set_random_supported(saito_match::random_battle::supported(&settings.game));
        view.set_random_rank(live.random_battle.map_or(0, |r| r.as_u8() as i32));
        view.set_abd_supported(saito_match::abd_mode::supported(&settings.game));
        view.set_abd_has_ds(saito_match::AbdMode::DoubleTeamDs.allowed_for(&settings.game));
        view.set_abd_mode(live.abd_mode.as_u8() as i32);
        view.set_abd_chip_cap(live.abd_chip_cap.map_or(0, i32::from));
        let cs_total = saito_match::cs_prob_fix::effects(&settings.game).len() as i32;
        view.set_cs_prob_supported(cs_total > 0);
        view.set_cs_prob_count(live.cs_prob_fix.count(&settings.game) as i32);
        view.set_cs_prob_total(cs_total);
        view.set_cs_prob_recommended(live.cs_prob_fix.is_recommended(&settings.game));
        let caps = saito_match::capabilities::for_game(&settings.game);
        view.set_all_guard_supported(caps.all_guard_toggle);
        view.set_all_guard_disabled(live.all_guard_disabled);
        view.set_dark_cut_in_supported(caps.dark_cut_in_fix);
        view.set_dark_cut_in_fix(live.dark_cut_in_fix);
        view.set_cut_in_supported(caps.cut_in_toggle);
        view.set_cut_in_enabled(live.cut_in_enabled);
        view.set_prism_flash_supported(caps.prism_flash_toggle);
        view.set_prism_flash(live.prism_flash);
        view.set_balloon_999_supported(caps.balloon_999_toggle);
        view.set_balloon_999(live.balloon_999);
        view.set_dimming_counter_supported(caps.dimming_counter_toggle);
        view.set_dimming_counter_mode(live.dimming_counter.as_u8() as i32);
        view.set_stage_weight_class_supported(caps.stage_weight_class);
        view.set_stage_weight_class(live.stage_weight_class.as_u8() as i32);
        view.set_ds_sun_supported(caps.ds_sun_toggle);
        view.set_sun_enabled(live.sun_enabled);
        let shout_supported = caps.ds_shout_toggle && live.ruleset.as_ref().is_some_and(|r| r.allow_ds);
        view.set_ds_shout_supported(shout_supported);
        view.set_ds_shout_max_only(live.ds_shout_max_only);
        view.set_tournament_intro(live.tournament_intro.as_u8() as i32);
        let modern_supported = !saito_frontend::modern::presets_for_game(&settings.game).is_empty();
        view.set_modern_supported(modern_supported);
        view.set_modern_mode(live.modern_mode);
        view.set_my_modern_active(live.my_modern_active);
        view.set_their_modern_active(live.their_modern_active);
        view.set_my_modern_preset(live.my_modern_preset.as_str().into());
        let cs_prob_changed = live.cs_prob_fix != self.live.cs_prob_fix;
        if self.cs_prob_dialog && cs_prob_changed {
            view.set_cs_prob_items(cs_prob_items(shell, &settings.game, live.cs_prob_fix));
        }
        view.set_bars(live.bars);
        view.set_ping(live.ping);
        if !matches!(self.stage, Stage::Match { .. }) {
            view.set_auto_input_delay_frames(live.auto_delay_frames.map_or(-1, |d| d as i32));
        }
        view.set_note(live.note.unwrap_or(LobbyNote::None));
        view.set_note_seconds(live.seconds);
        let first_to_changed = live.first_to != self.live.first_to;
        self.live = live;
        if first_to_changed {
            self.show_stage(shell);
        }
    }

    // ---- Client-local Stage & BGM preset configuration ---------------------------------------------------

    fn ensure_stage_loaded(&mut self, shell: &Shell) {
        if !self.stage_loaded {
            self.stage_config = stage::StageConfig::load(&shell.settings.remembered);
            self.stage_loaded = true;
        }
    }

    fn save_stage_config(&self, shell: &mut Shell) {
        self.stage_config.save(&mut shell.settings.remembered);
        shell.save_settings();
    }

    fn lobby_first_to(&self) -> u8 {
        if self.live.first_to > 0 {
            self.live.first_to as u8
        } else if let Some(waiting) = &self.waiting {
            waiting.first_to()
        } else {
            saito_match::TRIPLE_BATTLE
        }
    }

    fn show_stage(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_stage_mode(self.stage_config.mode.to_int());
        view.set_stage_dialog(self.stage_dialog);
        let fav_count = crate::music::available_favorites(&shell.games, &shell.settings.favorite_music).len();
        view.set_stage_favorite_count(fav_count as i32);
        let first_to = self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO);
        let max_rounds = saito_match::rounds_for(first_to);
        let random_label = view.get_stage_random().to_string();
        let by_bg_label = ui.global::<saito_ui::Shell>().get_background_music().to_string();
        let entries: Vec<StageRoundEntry> = (0..max_rounds)
            .map(|i| StageRoundEntry {
                bg: stage::round_bg_label(self.stage_config.round_bg(i), &random_label).into(),
                bgm: stage::round_bgm_label(self.stage_config.round_bgm(i), &by_bg_label, &random_label).into(),
            })
            .collect();
        view.set_stage_rounds(ModelRc::new(VecModel::from(entries)));
    }

    fn open_stage_dialog(&mut self, shell: &mut Shell) {
        self.ensure_stage_loaded(shell);
        if matches!(self.stage, Stage::Waiting) && practice::running(shell) {
            practice::stop(shell);
        }
        if let Some(game) = shell.game().map(str::to_string) {
            practice::want_background_thumbs(shell, &game);
        }
        self.stage_dialog = true;
        shell.nav.open("stage.", Key::new(&format!("stage.mode-{}", self.stage_config.mode.to_int()), 0));
        self.show_stage(shell);
    }

    fn close_stage_dialog(&mut self, shell: &mut Shell) {
        if !self.stage_dialog {
            return;
        }
        self.stage_dialog = false;
        shell.nav.close("stage.");
        self.show_stage(shell);
        if matches!(self.stage, Stage::Waiting) && !shell.scale.handheld() {
            self.train(shell);
        }
    }

    fn set_stage_mode(&mut self, shell: &mut Shell, mode: stage::StageMode) {
        self.ensure_stage_loaded(shell);
        self.stage_config.mode = mode;
        self.save_stage_config(shell);
        shell.sound.play(Cue::Pick);
        self.show_stage(shell);
    }

    fn open_stage_bg_picker(&mut self, shell: &mut Shell, row: i32) {
        let Some((game, ready)) = shell.ready() else { return };
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds {
            return;
        }
        let list = practice::background_list(&ready, &game);
        let at = stage::list_index_for_round_bg(ready.content(), &game, &list, self.stage_config.round_bg(row));
        practice::open_background_grid(shell, "stage.list.bg", row as i32, &game, at);
    }

    fn choose_stage_bg(&mut self, shell: &mut Shell, row: i32, choice: i32) {
        let Some((game, ready)) = shell.ready() else { return };
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds || choice < 0 {
            return;
        }
        let list = practice::background_list(&ready, &game);
        let bg = stage::round_bg_from_list_index(ready.content(), &game, &list, choice as usize);
        self.stage_config.set_round_bg(row, bg);
        self.save_stage_config(shell);
        self.show_stage(shell);
    }

    fn step_stage_bg(&mut self, shell: &mut Shell, row: i32, by: i32) {
        let Some((game, ready)) = shell.ready() else { return };
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds {
            return;
        }
        let list = practice::background_list(&ready, &game);
        let count = 1 + list.len();
        let now = stage::list_index_for_round_bg(ready.content(), &game, &list, self.stage_config.round_bg(row));
        let next = (now as i32 + by).rem_euclid(count as i32) as usize;
        let bg = stage::round_bg_from_list_index(ready.content(), &game, &list, next);
        self.stage_config.set_round_bg(row, bg);
        self.save_stage_config(shell);
        self.show_stage(shell);
    }

    fn open_stage_bgm_picker(&mut self, shell: &mut Shell, row: i32) {
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds {
            return;
        }
        let choices = stage::bgm_choices_with_favorites(&shell.games, &shell.settings.favorite_music);
        let at = stage::bgm_choice_index(&choices, self.stage_config.round_bgm(row));
        let ui = shell.ui();
        let random_label = ui.global::<PlayView>().get_stage_random().to_string();
        let by_bg_label = ui.global::<saito_ui::Shell>().get_background_music().to_string();
        let labels: Vec<String> = choices.iter().map(|c| stage::round_bgm_label(c, &by_bg_label, &random_label)).collect();
        shell.pick("stage.list.bgm", row as i32, labels, at);
    }

    fn choose_stage_bgm(&mut self, shell: &mut Shell, row: i32, choice: i32) {
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds || choice < 0 {
            return;
        }
        let choices = stage::bgm_choices_with_favorites(&shell.games, &shell.settings.favorite_music);
        if let Some(bgm) = choices.get(choice as usize).cloned() {
            self.stage_config.set_round_bgm(row, bgm);
            self.save_stage_config(shell);
            self.show_stage(shell);
        }
    }

    fn step_stage_bgm(&mut self, shell: &mut Shell, row: i32, by: i32) {
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds {
            return;
        }
        let choices = stage::bgm_choices_with_favorites(&shell.games, &shell.settings.favorite_music);
        if choices.is_empty() {
            return;
        }
        let now = stage::bgm_choice_index(&choices, self.stage_config.round_bgm(row));
        let next = (now as i32 + by).rem_euclid(choices.len() as i32) as usize;
        self.stage_config.set_round_bgm(row, choices[next].clone());
        self.save_stage_config(shell);
        self.show_stage(shell);
    }

    fn open_stage_fav_picker(&mut self, shell: &mut Shell, row: i32) {
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds {
            return;
        }
        let favs = crate::music::available_favorites(&shell.games, &shell.settings.favorite_music);
        if favs.is_empty() {
            shell.sound.play(Cue::Refused);
            return;
        }
        let random_label = shell.ui().global::<PlayView>().get_stage_fav_random().to_string();
        let mut labels = vec![random_label];
        for (g, s) in &favs {
            let track = crate::music::track_full_name(g, s);
            let key = crate::music::track_key(g, s);
            let label = match shell.settings.bound_background(&key).and_then(|c| c.split_once(':')) {
                Some((bg_g, bg_n)) => format!("{track} · {}", crate::backgrounds::name(bg_g, bg_n)),
                None => track,
            };
            labels.push(label);
        }
        shell.pick("stage.list.fav", row as i32, labels, 0);
    }

    fn choose_stage_fav(&mut self, shell: &mut Shell, row: i32, choice: i32) {
        let row = row.max(0) as usize;
        let max_rounds = saito_match::rounds_for(self.lobby_first_to().clamp(1, saito_match::MAX_FIRST_TO));
        if row >= max_rounds || choice < 0 {
            return;
        }
        let favs = crate::music::available_favorites(&shell.games, &shell.settings.favorite_music);
        if favs.is_empty() {
            return;
        }
        let picked = if choice == 0 {
            let seed = crate::screens::menu::clock_seed() ^ crate::music::next_practice_fav_seed();
            let idx = crate::music::pick_favorite_index(crate::settings::FavoriteBgmMode::Random, favs.len(), seed, row as u32, None);
            &favs[idx]
        } else {
            let Some(item) = favs.get((choice - 1) as usize) else { return };
            item
        };
        let (g, s) = picked;
        let key = crate::music::track_key(g, s);
        let bg = match shell.settings.bound_background(&key) {
            Some(canonical) => stage::RoundBg::Named(canonical.to_string()),
            None => stage::RoundBg::Random,
        };
        self.stage_config.set_round_bg(row, bg);
        self.stage_config.set_round_bgm(row, stage::RoundBgm::Theme { game: g.clone(), song: s.clone() });
        self.save_stage_config(shell);
        shell.sound.play(Cue::Pick);
        self.show_stage(shell);
    }

    fn open_abd_guide_dialog(&mut self, shell: &mut Shell) {
        if matches!(self.stage, Stage::Waiting) && practice::running(shell) {
            practice::stop(shell);
        }
        self.abd_guide_dialog = true;
        shell.ui().global::<PlayView>().set_abd_guide_dialog(true);
        shell.nav.open("abd-guide.", Key::new("abd-guide.close", 0));
        shell.sound.play(Cue::Pick);
    }

    fn close_abd_guide_dialog(&mut self, shell: &mut Shell) {
        if !self.abd_guide_dialog {
            return;
        }
        self.abd_guide_dialog = false;
        shell.nav.close("abd-guide.");
        shell.ui().global::<PlayView>().set_abd_guide_dialog(false);
        shell.sound.play(Cue::Back);
        if matches!(self.stage, Stage::Waiting) && !shell.scale.handheld() {
            self.train(shell);
        }
    }

    // ---- EXE6 Random Battle pre-battle prep (stats check, 30-chip folder check, Regular 30MB / Tag 60MB) ---

    fn enter_random_prep(&mut self, shell: &mut Shell) {
        self.changing = false;
        shell.nav.close("change.");
        if self.stage_dialog {
            self.stage_dialog = false;
            shell.nav.close("stage.");
            shell.ui().global::<PlayView>().set_stage_dialog(false);
        }
        if self.cs_prob_dialog {
            self.cs_prob_dialog = false;
            shell.nav.close("cs-prob.");
            shell.ui().global::<PlayView>().set_cs_prob_dialog(false);
        }
        if self.abd_guide_dialog {
            self.abd_guide_dialog = false;
            shell.nav.close("abd-guide.");
            shell.ui().global::<PlayView>().set_abd_guide_dialog(false);
        }
        self.close_rules(shell);
        self.stage = Stage::RandomPrep;
        self.prep = RandomPrepUi::default();
        shell.ui().global::<PlayView>().set_random_prep(true);
        shell.nav.open("prep.", Key::new("prep.slot", 0));
        self.sync_random_prep(shell, true);
    }

    fn close_random_prep(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        if view.get_random_prep() {
            view.set_random_prep(false);
            shell.nav.close("prep.");
        }
        self.prep = RandomPrepUi::default();
    }

    fn sync_random_prep(&mut self, shell: &Shell, force: bool) {
        let Some(state) = self.session.as_mut().and_then(Session::lobby).and_then(|l| l.random_prep()) else { return };
        if !force && self.prep.last.as_ref() == Some(&state) {
            return;
        }
        self.prep.last = Some(state.clone());
        self.show_random_prep(shell, &state);
    }

    fn show_random_prep(&self, shell: &Shell, state: &saito_frontend::lobby::RandomPrepState) {
        let Some(kit) = builds::kit(shell) else { return };
        let content = kit.content();
        let mut folder = saito_match::random_battle::apply_marks(&state.folder, state.my_marks);
        // Visually highlight the first chip being tagged while picking its pair.
        if let Some(first) = self.prep.tagging {
            folder.tags = Some((first, first));
        }
        let Ok(side) = saito_match::random_battle::build_side(content, &folder) else { return };
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let mut sheet = overview::sheet_for(shell, &kit, &view.get_you(), &shell.settings.name, &side, Some(state.rank));
        // If mid-tag, mark only the pending slot as Tag1 without showing Tag2.
        if let Some(first) = self.prep.tagging {
            let mut chips: Vec<saito_ui::ChipCell> = slint::Model::iter(&sheet.chips).collect();
            for (i, c) in chips.iter_mut().enumerate() {
                if c.mark == saito_ui::ChipMark::Tag1 || c.mark == saito_ui::ChipMark::Tag2 {
                    c.mark = saito_ui::ChipMark::None;
                }
                if i == first as usize {
                    c.mark = saito_ui::ChipMark::Tag1;
                }
            }
            sheet.chips = ModelRc::new(VecModel::from(chips));
        }
        let mb_of = |slot: u8| folder.chips.get(slot as usize).copied().flatten().map_or(0, |c| content.chip(c.id).mb as i32);
        let reg_mb = state.my_marks.regular.map_or(0, mb_of);
        let tag_mb = state.my_marks.tags.map_or(0, |(a, b)| mb_of(a) + mb_of(b));
        let detail = folder
            .chips
            .get(self.prep.slot)
            .copied()
            .flatten()
            .map(|c| {
                let graphics = kit.ready.graphics(shell.i18n.code);
                let names = Names::of(content, &graphics);
                let rec = content.chip(c.id);
                if let Some(attack) = saito_match::build::chip_attack(content, None, c.id).display() {
                    format!("{} {} · {} MB · ATK {}", names.chip(c.id), c.code.letter(), rec.mb, attack)
                } else {
                    format!("{} {} · {} MB", names.chip(c.id), c.code.letter(), rec.mb)
                }
            })
            .unwrap_or_default();
        view.set_prep_rank(state.rank.as_u8() as i32);
        view.set_prep_sheet(sheet);
        view.set_prep_slot(self.prep.slot as i32);
        view.set_prep_reg_mb(reg_mb);
        view.set_prep_tag_mb(tag_mb);
        view.set_prep_tagging(self.prep.tagging.is_some());
        view.set_prep_notice(self.prep.notice.as_str().into());
        view.set_prep_ready(state.my_ready);
        view.set_prep_their_ready(state.their_ready);
        view.set_prep_detail(detail.into());
    }

    fn prep_toggle_regular(&mut self, shell: &mut Shell) {
        let Some(state) = self.session.as_mut().and_then(Session::lobby).and_then(|l| l.random_prep()) else { return };
        if state.my_ready {
            return;
        }
        let slot = self.prep.slot as u8;
        let mut marks = state.my_marks;
        self.prep.tagging = None;
        if marks.regular == Some(slot) {
            marks.regular = None;
        } else {
            // If this slot was part of Tag, clear Tag so it can become Regular cleanly.
            if marks.tags.is_some_and(|(a, b)| a == slot || b == slot) {
                marks.tags = None;
            }
            marks.regular = Some(slot);
        }
        let res = self.session.as_mut().and_then(Session::lobby).map(|l| l.set_random_marks(marks));
        match res {
            Some(Ok(())) => {
                self.prep.notice.clear();
                shell.sound.play(Cue::Pick);
                self.sync_random_prep(shell, true);
            }
            Some(Err(why)) => {
                self.prep.notice = why;
                shell.sound.play(Cue::Refused);
                self.sync_random_prep(shell, true);
            }
            None => {}
        }
    }

    fn prep_toggle_tag(&mut self, shell: &mut Shell) {
        let Some(state) = self.session.as_mut().and_then(Session::lobby).and_then(|l| l.random_prep()) else { return };
        if state.my_ready {
            return;
        }
        let slot = self.prep.slot as u8;
        if state.my_marks.regular == Some(slot) {
            self.prep.notice = "Regular chip cannot also be tagged.".into();
            shell.sound.play(Cue::Refused);
            self.sync_random_prep(shell, true);
            return;
        }
        match self.prep.tagging {
            None => {
                // If clicking an already-tagged slot, untag the pair.
                if state.my_marks.tags.is_some_and(|(a, b)| a == slot || b == slot) {
                    let marks = saito_match::random_battle::RandomMarks { regular: state.my_marks.regular, tags: None };
                    if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
                        let _ = lobby.set_random_marks(marks);
                    }
                    self.prep.notice.clear();
                    shell.sound.play(Cue::Pick);
                } else {
                    self.prep.tagging = Some(slot);
                    self.prep.notice.clear();
                    shell.sound.play(Cue::Pick);
                }
                self.sync_random_prep(shell, true);
            }
            Some(first) if first == slot => {
                self.prep.tagging = None;
                self.prep.notice.clear();
                shell.sound.play(Cue::Back);
                self.sync_random_prep(shell, true);
            }
            Some(first) => {
                let marks = saito_match::random_battle::RandomMarks {
                    regular: state.my_marks.regular,
                    tags: Some((first, slot)),
                };
                let res = self.session.as_mut().and_then(Session::lobby).map(|l| l.set_random_marks(marks));
                match res {
                    Some(Ok(())) => {
                        self.prep.tagging = None;
                        self.prep.notice.clear();
                        shell.sound.play(Cue::Pick);
                        self.sync_random_prep(shell, true);
                    }
                    Some(Err(why)) => {
                        self.prep.notice = why;
                        shell.sound.play(Cue::Refused);
                        self.sync_random_prep(shell, true);
                    }
                    None => {}
                }
            }
        }
    }

    fn prep_clear_marks(&mut self, shell: &mut Shell) {
        let Some(state) = self.session.as_mut().and_then(Session::lobby).and_then(|l| l.random_prep()) else { return };
        if state.my_ready {
            return;
        }
        self.prep.tagging = None;
        self.prep.notice.clear();
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            let _ = lobby.set_random_marks(saito_match::random_battle::RandomMarks::default());
        }
        shell.sound.play(Cue::Back);
        self.sync_random_prep(shell, true);
    }

    fn prep_toggle_ready(&mut self, shell: &mut Shell) {
        let Some(state) = self.session.as_mut().and_then(Session::lobby).and_then(|l| l.random_prep()) else { return };
        self.prep.tagging = None;
        self.prep.notice.clear();
        let next = !state.my_ready;
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            lobby.set_random_ready(next);
        }
        shell.sound.play(if next { Cue::Pick } else { Cue::Back });
        self.sync_random_prep(shell, true);
    }

    // ---- What the match's menu and panels show -----------------------------------------------------------
    /// ever sent), whether the setups are open, the controls (and the footer's of them), the levels.
    fn show_match(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_watch_menu(self.watch_menu);
        if let (Some(agreed), Some(kit)) = (&self.agreed, builds::kit(shell)) {
            // (The agreement's sides are as the match plays them: without their patch cards where those are off.
            // Where the setups aren't open the other player's isn't shown, and isn't made.)
            let (me, other) = (agreed.side, 1 - agreed.side);
            view.set_mine(overview::sheet_for(shell, &kit, &view.get_you(), &shell.settings.name, &agreed.sides[me], agreed.m.random_battle));
            view.set_theirs(match agreed.open_setups() {
                true => overview::sheet_for(shell, &kit, &view.get_opponent(), &agreed.names[other], &agreed.sides[other], agreed.m.random_battle),
                false => BuildSheet::default(),
            });
            view.set_open_match(agreed.open_setups());
            let controls: Vec<PlayControl> = shell
                .bindings
                .keys
                .iter()
                .zip(&shell.bindings.pad)
                .map(|(key, button)| {
                    let face = match button {
                        Button::South => PadButton::South,
                        Button::East => PadButton::East,
                        Button::West => PadButton::West,
                        Button::North => PadButton::North,
                        _ => PadButton::None,
                    };
                    PlayControl { key: bind_cap(*key).into(), face, pad: pad_cap(*button).into() }
                })
                .collect();
            view.set_controls(ModelRc::new(VecModel::from(controls)));
            view.set_match_keys(ModelRc::new(VecModel::from(match_keys(shell, &view))));
        } else {
            view.set_match_keys(ModelRc::new(VecModel::default()));
        }
        view.set_music(shell.settings.music as i32);
        view.set_effects(shell.settings.effects as i32);
        view.set_music_muted(shell.settings.music_muted);
        view.set_effects_muted(shell.settings.effects_muted);
        view.set_auto_input_delay(shell.settings.auto_input_delay);
        view.set_input_delay(shell.settings.input_delay as i32);
        if matches!(self.stage, Stage::Match { .. }) {
            let active = shell
                .battle
                .as_ref()
                .and_then(|b| b.stage.player.net_status())
                .map(|n| n.input_delay as i32)
                .or_else(|| self.live.auto_delay_frames.map(|d| d as i32))
                .unwrap_or(-1);
            view.set_auto_input_delay_frames(active);
        }
        settings::show_values(shell, &self.binding);
        view.set_page(self.page);
    }

    fn open_watch_menu(&mut self, shell: &mut Shell, page: MatchPage) {
        self.watch_menu = true;
        self.watch_menu_direct = page == MatchPage::Settings;
        self.page = page;
        self.show_match(shell);
        shell.nav.open("menu.", Key::new(if page == MatchPage::Menu { "menu.resume" } else { "menu.back" }, 0));
    }

    fn close_watch_menu(&mut self, shell: &mut Shell) {
        if !self.watch_menu {
            return;
        }
        self.watch_menu = false;
        self.watch_menu_direct = false;
        self.page = MatchPage::Menu;
        self.binding.stop(shell);
        shell.nav.close("menu.");
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_watch_menu(false);
        view.set_page(MatchPage::Menu);
    }

    fn set_page(&mut self, shell: &mut Shell, page: MatchPage) {
        self.page = page;
        self.binding.stop(shell);
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_page(page);
        // (The page's main control: the menu's first item, a page's Back.)
        shell.nav.focus(if page == MatchPage::Menu { "menu.resume" } else { "menu.back" }, 0);
    }

    /// The builds show over the match (Tab or Select held), to be scrolled.
    fn peeking(&self) -> bool {
        self.peek && matches!(self.stage, Stage::Match { .. })
    }

    /// The builds shown over the match scrolled by `by`, both by the same: whether they moved.
    fn scroll_peek(shell: &Shell, by: Scroll) -> bool {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let at = -view.get_peek_y();
        let to = by.to(at, view.get_peek_span(), view.get_peek_view());
        if (to - at).abs() < 0.01 {
            return false;
        }
        view.set_peek_y(-to);
        true
    }

    /// Show the builds or put them away; they show from their tops. While they show over the match, the match's keys
    /// are theirs to scroll with, and none reaches the battle (the user: "holding tab should allow you to scroll
    /// the build instead of passing input to the game").
    fn set_peek(&mut self, shell: &mut Shell, peek: bool) {
        if peek != self.peek {
            self.peek = peek;
            shell.keep_keys(peek);
            let ui = shell.ui();
            let view = ui.global::<PlayView>();
            view.set_peek_y(0.0);
            view.set_peek(peek);
        }
    }

    /// Copy what the other player needs (the invite's code, this machine's address): it flashes.
    fn copy(&mut self, shell: &Shell, text: &str) {
        shell.copy(text);
        self.copied_seq += 1;
        shell.ui().global::<PlayView>().set_copied_seq(self.copied_seq);
    }

    /// What the other player is given: the invite's code in threes, or this machine's address.
    fn invite(&self) -> String {
        match &self.session {
            Some(session) if session.way == Way::Host => session::host_address(session.port().unwrap_or(session::DIRECT_PORT)),
            Some(session) => session.code().map(code_shown).unwrap_or_default(),
            None => String::new(),
        }
    }

    // ---- The code's six boxes ----------------------------------------------------------------------------

    /// Open the code's boxes, each on the character the field has there (the first of the alphabet where it
    /// has none, or one no code is written in).
    fn open_boxes(&mut self, shell: &mut Shell) {
        let mut rows = [0; CODE_LENGTH];
        for (row, c) in rows.iter_mut().zip(self.code.chars()) {
            *row = ALPHABET.find(c).unwrap_or(0);
        }
        // (The focus comes to each box on the character it shows, not the one it last left it on.)
        for (at, row) in rows.iter().enumerate() {
            shell.nav.set_row(&code_box(at), *row as i32);
        }
        self.boxes = Some(rows);
        self.problem = None;
        shell.nav.open("boxes.", Key::new(&code_box(0), rows[0] as i32));
        self.show(shell);
    }

    fn close_boxes(&mut self, shell: &mut Shell) {
        // (What the boxes say is the code now.)
        if let Some(rows) = self.boxes.take() {
            self.code = rows.iter().filter_map(|row| ALPHABET.chars().nth(*row)).collect();
        }
        shell.nav.close("boxes.");
        self.show(shell);
    }

    /// Put box `at` on the character at `row`.
    fn set_box(&mut self, shell: &Shell, at: usize, row: usize) {
        let Some(rows) = &mut self.boxes else { return };
        if at >= CODE_LENGTH || row >= ALPHABET.len() {
            return;
        }
        rows[at] = row;
        self.show_boxes(shell);
    }

    fn show_boxes(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_boxes(self.boxes.is_some());
        view.set_code_set(ALPHABET.len() as i32);
        let characters: Vec<slint::SharedString> = self.boxes.iter().flatten().map(|row| ALPHABET[*row..*row + 1].into()).collect();
        view.set_box_characters(ModelRc::new(VecModel::from(characters)));
    }

    /// The box the focus is on.
    fn box_focused(shell: &Shell) -> Option<usize> {
        shell.nav.focused().and_then(|k| k.id.strip_prefix("boxes.")).and_then(|at| at.parse().ok())
    }

    // ---- The direct connection's dialog ------------------------------------------------------------------

    fn open_direct(&mut self, shell: &mut Shell) {
        self.direct = Some(Direct { host_address: session::host_address(session::DIRECT_PORT), ..Direct::default() });
        self.problem = None;
        shell.nav.open_editing("direct.", Key::new("direct.address", 0));
        self.show(shell);
    }

    fn close_direct(&mut self, shell: &mut Shell) {
        // (A join under way is given up with its dialog.)
        if matches!(self.stage, Stage::Meeting) && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Address(_))) {
            self.session = None;
            self.drop_session(shell);
        }
        self.direct = None;
        shell.nav.close("direct.");
        self.show(shell);
    }
}

/// A recorder of the match the lobby agreed, to a new file in the replays folder: its info is the agreement's
/// (an online match, from this player's side, by the names the lobby had, open setups where they were
/// agreed). None if the file can't be made (why is in the log).
fn recorder(content: &std::sync::Arc<saito_battle::Content>, agreed: &Agreement, game: &str, presentation: String) -> Option<(Recorder, std::path::PathBuf)> {
    let dir = crate::paths::replays();
    let made = (|| -> Result<(Recorder, std::path::PathBuf), String> {
        saito_files::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let when = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let stamp = chrono::DateTime::from_timestamp(when as i64, 0).map(|t| t.with_timezone(&chrono::Local).format("%Y%m%d-%H%M%S").to_string()).unwrap_or_default();
        let path = dir.join(format!("{stamp}-{game}.{}", saito_frontend::replay::EXTENSION));
        let file = saito_files::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rec = Recorder::of_agreement_with_presentation(Box::new(std::io::BufWriter::new(file)), content, agreed, when, presentation)?;
        Ok((rec, path))
    })();
    made.map_err(|why| crate::errors::log("making a match's replay file", &why)).ok()
}

impl Play {
    /// Upload the just-finished online replay in the background when auto-upload is enabled.
    /// Must be called after `shell.end_battle()` so the recording file has been flushed and closed.
    fn maybe_upload_replay(&mut self, shell: &Shell) {
        let Some((path, Some(outcome))) = self.recorded_replay.take() else { return };
        if !shell.settings.auto_upload_replays || shell.still {
            return;
        }
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            return;
        };
        let _ = slint::spawn_local(async move {
            if let Err(why) = crate::replays::feed::upload_file(&base, &path, outcome).await {
                crate::errors::log("auto-uploading replay", &why);
            }
        });
    }

    /// The other player's content, where it isn't this side's.
    ///
    /// Its hash isn't this side's (`Lobby::their_content`): both play the newer revision. This side's revision is
    /// the bundle its game is loaded from; theirs is found in the store or the game's index (read again where it
    /// isn't listed). Theirs newer: it is downloaded and the game loaded again on it, and the lobby plays it
    /// ([`Lobby::replace_content`], the build made again of it); theirs older: this side waits for them to take its
    /// own. Neither found, or the same revision of other content, or development's content: the lobby refuses, the
    /// reason said to both.
    ///
    /// Its background pool isn't this side's (`Lobby::their_backgrounds`): this side takes every game's newest
    /// content, whatever Settings say (`contents::fetch_every_newest`), and where that changed its game's content or
    /// the pool, loads the game again on it, behind the bar, for the lobby to play; then it tells the lobby what it
    /// couldn't have (`Lobby::updated_backgrounds`), which waits for the other to do the same, or refuses for that.
    /// Once under way, that goes on to its end whatever the lobby says meanwhile.
    fn follow_content(&mut self, shell: &mut Shell) {
        let game = shell.game().map(str::to_string);
        match (self.switch.take(), &game) {
            (Some(Switch::Updating(of, done)), Some(game)) => return self.updated(shell, game, of, done),
            (Some(Switch::Rebuilding(of, failed)), Some(game)) => return self.rebuilt(shell, game, of, failed),
            (other, _) => self.switch = other,
        }
        let lobby = self.session.as_mut().and_then(Session::lobby);
        let (theirs, their_pool) = lobby.map_or((None, None), |l| (l.their_content(), l.their_backgrounds()));
        if let (Some(pool), Some(game)) = (their_pool, &game) {
            return self.update_every_game(game, pool);
        }
        let (Some(theirs), Some(game)) = (theirs, game) else {
            if !matches!(self.switch, Some(Switch::Reloading(_))) {
                self.switch = None;
            }
            return;
        };
        let refuse = |play: &mut Play, why: String| play.refuse_content(&format!("playing {game} with the other player's content {theirs}"), why);
        match self.switch.take() {
            Some(Switch::Finding(of, done)) if of == theirs => {
                if !done.get() {
                    self.switch = Some(Switch::Finding(of, done));
                    return;
                }
                self.decide_content(shell, &game, theirs, false, &refuse);
            }
            Some(Switch::Fetching(of, done)) if of == theirs => match done.borrow_mut().take() {
                None => self.switch = Some(Switch::Fetching(of, done.clone())),
                Some(Err(why)) => refuse(self, why),
                Some(Ok(())) => {
                    if shell.play_newest(&game) {
                        self.switch = Some(Switch::Reloading(theirs));
                    } else {
                        refuse(self, format!("{theirs} isn't {game}'s newest content in the store"));
                    }
                }
            },
            Some(Switch::Reloading(of)) if of == theirs => {
                let Some((_, ready)) = shell.ready() else {
                    if shell.games.playable().iter().any(|g| *g == game) {
                        self.switch = Some(Switch::Reloading(of));
                    } else {
                        refuse(self, format!("{game} couldn't be loaded on it"));
                    }
                    return;
                };
                if ready.content().hash() != theirs {
                    return refuse(self, format!("{game} loaded on the content downloaded plays {}", ready.content().hash()));
                }
                if let Err(why) = self.play_reloaded(shell, &game, ready.content(), "the other's content") {
                    refuse(self, why);
                }
            }
            Some(Switch::Waiting(of)) if of == theirs => self.switch = Some(Switch::Waiting(of)),
            _ => self.decide_content(shell, &game, theirs, true, &refuse),
        }
    }

    /// Refuse the other player for their content (`Lobby::refuse_content`), `why` said to both and logged as of
    /// `doing`; nothing more is done about it.
    fn refuse_content(&mut self, doing: &str, why: String) {
        crate::errors::log(doing, &why);
        if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
            lobby.refuse_content(&why);
        }
        self.switch = None;
    }

    /// Game `game`, loaded again on `content` (the other player's, or every game's newest): the lobby plays it from
    /// now, with this player's build made again of it ([`Lobby::replace_content`]: not ready). Why it can't, if it
    /// can't (`of` says what the content is, for that).
    fn play_reloaded(&mut self, shell: &mut Shell, game: &str, content: &Arc<saito_battle::Content>, of: &str) -> Result<(), String> {
        self.read_builds(shell, game);
        let abd_mode = self.session.as_mut().and_then(Session::lobby).map_or(self.live.abd_mode, |l| l.settings().abd_mode);
        let side = self
            .side(shell, self.joining())
            .map(|base| self.build().and_then(|b| b.side_for(content, abd_mode)).unwrap_or(base));
        let rulesets = builds::kit(shell).and_then(|kit| kit.rulesets());
        let played = match (side, rulesets, self.session.as_mut().and_then(Session::lobby)) {
            (Ok(side), Some(rulesets), Some(lobby)) => {
                lobby.replace_content(content, rulesets, side);
                Ok(())
            }
            (Err(problem), _, _) => {
                self.problem = Some(problem);
                Err(format!("this player's build can't be played on {of}"))
            }
            _ => Err("the game's rulesets can't be read".into()),
        };
        self.show(shell);
        played
    }

    /// The other player's background pool, `theirs`, isn't this side's: every game's newest content is taken
    /// ([`Play::follow_content`]).
    fn update_every_game(&mut self, game: &str, theirs: u64) {
        let done: Rc<RefCell<Option<crate::contents::Updated>>> = Rc::default();
        let told = done.clone();
        match slint::spawn_local(async move { *told.borrow_mut() = Some(crate::contents::fetch_every_newest().await) }) {
            Ok(_) => self.switch = Some(Switch::Updating(theirs, done)),
            Err(why) => self.refuse_content(&format!("taking every game's newest content for {game}'s match"), format!("the download couldn't start: {why}")),
        }
    }

    /// Every game's newest content was being taken against the other's pool `of` ([`Play::update_every_game`]):
    /// once it has been, the games whose content arrived play it (another game's once it is next shown, as its
    /// update would), and game `game` is loaded again where its content or the pool changed; else the lobby is told.
    fn updated(&mut self, shell: &mut Shell, game: &str, of: u64, done: Rc<RefCell<Option<crate::contents::Updated>>>) {
        let Some(updated) = done.borrow_mut().take() else {
            self.switch = Some(Switch::Updating(of, done));
            return;
        };
        if let Some(why) = &updated.failed {
            crate::errors::log("taking every game's newest content for an online match", why);
        }
        for other in updated.arrived.iter().filter(|g| *g != game) {
            shell.games.arrived(other);
        }
        let current = shell.ready().is_some_and(|(_, ready)| {
            crate::contents::dir(game).as_deref() == Some(ready.loaded.game.dir.as_path()) && ready.content().background_pool.identity() == updated.pool
        });
        if current {
            if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
                lobby.updated_backgrounds(of, updated.failed);
            }
            return;
        }
        shell.reload_game(game);
        self.switch = Some(Switch::Rebuilding(of, updated.failed));
    }

    /// Game `game` is being loaded again on every game's newest content ([`Play::updated`]): once it is ready, the
    /// lobby plays it, and is told what couldn't be had (`failed`) against the other's pool `of`.
    fn rebuilt(&mut self, shell: &mut Shell, game: &str, of: u64, failed: Option<String>) {
        let doing = "taking every game's newest content for an online match";
        let Some((_, ready)) = shell.ready() else {
            if shell.games.playable().iter().any(|g| g == game) {
                self.switch = Some(Switch::Rebuilding(of, failed));
            } else {
                self.refuse_content(doing, format!("{game} couldn't be loaded on its newest content"));
            }
            return;
        };
        match self.play_reloaded(shell, game, ready.content(), "every game's newest content") {
            Ok(()) => {
                if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
                    lobby.updated_backgrounds(of, failed);
                }
            }
            Err(why) => self.refuse_content(doing, why),
        }
    }

    /// Which side takes the other's content ([`Play::follow_content`]): `theirs` is the other player's content's
    /// hash; with `look`, their game's index may be read again first where their revision isn't known.
    fn decide_content(&mut self, shell: &Shell, game: &str, theirs: ContentHash, look: bool, refuse: &dyn Fn(&mut Play, String)) {
        let mine = shell.ready().and_then(|(_, ready)| crate::contents::stored_at(&ready.loaded.game.dir)).map(|s| s.record.revision);
        let Some(mine) = mine else {
            return refuse(self, "this side plays content of no revision (development's)".into());
        };
        let Some(their_revision) = crate::contents::revision_of(game, theirs) else {
            if !look {
                return refuse(self, format!("{game}'s index lists no content {theirs} for saito {}", crate::contents::line()));
            }
            let (done, game) = (Rc::new(Cell::new(false)), game.to_string());
            let told = done.clone();
            let started = slint::spawn_local(async move {
                let read = async { crate::contents::fetch_catalog().await?; crate::contents::fetch_index(&game).await };
                if let Err(why) = read.await {
                    crate::errors::log(&format!("reading {game}'s index for the other player's content"), &why);
                }
                told.set(true);
            });
            return match started {
                Ok(_) => self.switch = Some(Switch::Finding(theirs, done)),
                Err(why) => refuse(self, format!("reading the index couldn't start: {why}")),
            };
        };
        match their_revision.cmp(&mine) {
            std::cmp::Ordering::Less => self.switch = Some(Switch::Waiting(theirs)),
            std::cmp::Ordering::Equal => refuse(self, format!("both play r{mine}, of other content")),
            std::cmp::Ordering::Greater => {
                let (done, game) = (Rc::new(RefCell::new(None)), game.to_string());
                let told = done.clone();
                let started = slint::spawn_local(async move {
                    let fetched = match crate::contents::fetch_playing(&game, theirs).await {
                        Ok(Some(_)) => Ok(()),
                        Ok(None) => Err(format!("no bundle of {game} plays {theirs}")),
                        Err(why) => Err(why),
                    };
                    *told.borrow_mut() = Some(fetched);
                });
                match started {
                    Ok(_) => self.switch = Some(Switch::Fetching(theirs, done)),
                    Err(why) => refuse(self, format!("the download couldn't start: {why}")),
                }
            }
        }
    }
}

impl Screen for Play {
    fn main(&self) -> &'static str {
        self.view().1
    }

    fn show(&mut self, shell: &mut Shell) {
        // Another game was selected: its builds, and no link of the one before (nor what an import made).
        if self.builds_of.as_deref() != shell.game() {
            self.notice.clear();
            self.build_search.clear();
            self.build_search_open = false;
            self.change_search.clear();
            if !matches!(self.stage, Stage::Idle | Stage::Spectating) {
                if let Some(session) = self.session.take() {
                    session.leave();
                }
                self.drop_session(shell);
            }
        }
        // (While a link is up nothing is read or checked here: a link nobody polls reads as dropped.)
        let reuse = std::mem::take(&mut self.reuse_builds_once);
        if self.session.is_none()
            && let Some((game, ready)) = shell.ready()
        {
            let _ = ready;
            if reuse
                && self.builds_of.as_deref() == Some(game.as_str())
                && self.builds_lang == Some(shell.i18n.code)
                && !self.builds.is_empty()
            {
                self.check_builds_for(shell, None, saito_match::AbdMode::Original);
            } else {
                self.read_builds(shell, &game);
            }
        }
        // (A game being loaded again on the other player's content, in the lobby, keeps its builds and its link.)
        if shell.ready().is_none() && self.session.is_none() {
            self.builds.clear();
            self.builds_of = None;
            self.builds_lang = None;
        }
        if self.builds.is_empty() {
            self.build_search.clear();
            self.build_search_open = false;
        }
        let part = self.part();
        let (name, main) = self.view();
        shell.nav.enter(name, main);
        shell.lock_game(part != PlayPart::Builds);
        self.sync_build_list(shell);
        if self.changing {
            self.sync_change_list(shell);
        }
        // The list's cursor is on the chosen build (the chosen one is the one under it): as the screen is
        // shown, and when the list was read again under the cursor. With no build, NEW BUILD.
        if part == PlayPart::Builds && self.naming.is_none() {
            let on_list = shell.nav.focused().is_some_and(|k| k.id == "builds" || k.id == "build");
            if self.builds.is_empty() {
                if self.fresh || on_list {
                    shell.nav.focus("new", 0);
                }
            } else if self.fresh || on_list {
                match shell.scale.phone {
                    // (On a phone the builds are one box.)
                    true => shell.nav.focus("build", 0),
                    false => {
                        if let Some(row) = self.visible_chosen() {
                            shell.nav.focus("builds", row as i32);
                        } else if !self.visible_builds.is_empty() {
                            shell.nav.focus("builds", 0);
                        } else if self.build_search_open {
                            shell.nav.focus("search", 0);
                        } else {
                            shell.nav.focus("new", 0);
                        }
                    }
                }
            }
        }
        self.fresh = false;
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_part(part);
        self.show_saves_folder(shell);
        self.show_sheet(shell);
        if let Some(kit) = builds::kit(shell) {
            self.show_versions(shell, &kit);
        }
        self.show_dialog(shell);
        self.show_boxes(shell);
        // The reserved line under the row: a problem, or that a link is being made, or what an import made.
        let meeting = matches!(self.stage, Stage::Meeting);
        let asked_directly = self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Address(_)));
        let asked_rooms = self.spectate_dir.is_open() && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_)));
        view.set_message(match &self.problem {
            Some(problem) => problem.line(&ui).into(),
            None if meeting && !asked_directly && !asked_rooms => view.get_connecting(),
            None => self.notice.as_str().into(),
        });
        view.set_message_quiet(self.problem.is_none());
        // (A build's problems have their mark: what keeps it from being played is the build's, not the control's.)
        view.set_message_problem(matches!(self.problem, Some(UserError::BuildUnusable { .. })));
        // The direct connection's dialog.
        view.set_direct(self.direct.is_some());
        if let Some(direct) = &self.direct {
            view.set_host_address(direct.host_address.as_str().into());
            view.set_address(direct.address.as_str().into());
            view.set_host_message(direct.host_problem.as_ref().map(|p| p.line(&ui)).unwrap_or_default().into());
            view.set_join_message(match &direct.join_problem {
                Some(problem) => problem.line(&ui).into(),
                None if meeting && asked_directly => view.get_connecting(),
                None => Default::default(),
            });
            view.set_join_quiet(direct.join_problem.is_none());
        }
        // Waiting, and the lobby.
        view.set_waiting(matches!(self.stage, Stage::Waiting));
        view.set_invite(self.invite().into());
        view.set_invite_direct(self.session.as_ref().is_some_and(|s| s.way == Way::Host));
        view.set_auto_input_delay(shell.settings.auto_input_delay);
        view.set_input_delay(shell.settings.input_delay as i32);
        view.set_auto_input_delay_frames(self.live.auto_delay_frames.map_or(-1, |d| d as i32));
        view.set_note_error(self.ended.as_ref().map(|e| e.line(&ui)).unwrap_or_default().into());
        view.set_changing(self.changing);
        self.ensure_stage_loaded(shell);
        self.show_live(shell);
        self.show_stage(shell);
        self.show_match(shell);
        self.show_room_browser(shell);
        if matches!(self.stage, Stage::Spectating) {
            self.sync_watch_view(shell, Instant::now());
        }
    }

    fn hide(&mut self, shell: &mut Shell) {
        // (Another screen: whoever was linked is left.)
        if let Some(session) = self.session.take() {
            session.leave();
        }
        self.drop_session(shell);
        shell.set_spectating(false);
        self.close_room_browser(shell);
        self.direct = None;
        shell.nav.close("direct.");
        self.boxes = None;
        shell.nav.close("boxes.");
        self.close_dialog(shell);
        self.problem = None;
        self.notice.clear();
        self.reuse_builds_once = false;
        self.rulesets_changed_in_room = false;
        self.fresh = true;
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        // (The ruleset's page's controls are its own.)
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.activate(shell, id, index));
            return self.ruleset_outcome(shell, outcome);
        }
        // (A control of a part that isn't shown any more does nothing: a press may come as the part changes.)
        let part = self.part();
        let of_its_part = match id {
            "builds" | "build" | "new" | "search.open" | "search.close" | "search.clear" | "search" | "edit" | "practice" | "duplicate" | "export" | "delete" | "more" | "folder.pick" | "folder.refresh" | "folder.clear" | "invite" | "rooms" | "direct" => part == PlayPart::Builds,
            "wait.copy" | "wait.cancel" | "wait.train" => matches!(self.stage, Stage::Waiting),
            // (The match's settings and the player's own are the host's to set while it waits too.)
            "lobby.first-to" | "lobby.open" | "lobby.custom-time" | "lobby.ruleset" | "lobby.ruleset-sub" | "lobby.ruleset-mixed" | "lobby.rules" | "lobby.delay" | "lobby.spectate" | "lobby.spectate-delay" | "lobby.stage" | "lobby.random-battle" | "lobby.abd-mode" | "lobby.abd-guide" | "lobby.abd-cap" | "lobby.cs-prob" | "lobby.extra-rule" | "lobby.prism-flash" | "lobby.balloon-999" | "lobby.weight-class" | "lobby.sun" | "lobby.shout-mode" | "lobby.tournament-intro" | "lobby.tournament-intro-color" | "lobby.modern-mode" | "lobby.my-modern" | "lobby.my-modern-preset" | "lobby.change" | "lobby.card-change" => matches!(self.stage, Stage::Lobby | Stage::Waiting),
            _ if id.starts_with("abd-guide.") => self.abd_guide_dialog,
            _ if id.starts_with("stage.") => self.stage_dialog,
            _ if id.starts_with("cs-prob.") => self.cs_prob_dialog,
            _ if id.starts_with("rooms.") => self.spectate_dir.is_open(),
            _ if id.starts_with("watch.") => matches!(self.stage, Stage::Spectating),
            _ if id.starts_with("name.") => self.naming.is_some(),
            _ if id.starts_with("direct.") => self.direct.is_some(),
            _ if id.starts_with("boxes.") => self.boxes.is_some(),
            _ if id.starts_with("change.") => matches!(self.stage, Stage::Lobby | Stage::Waiting),
            _ if id.starts_with("lobby.") => matches!(self.stage, Stage::Lobby),
            _ if id.starts_with("prep.") => matches!(self.stage, Stage::RandomPrep),
            _ => true,
        };
        if !of_its_part {
            return;
        }
        match id {
            // ---- The builds, what is done with them, and the row.
            // (On a phone the builds are one box, which opens them as a sheet.)
            "build" => {
                let names = self.builds.iter().map(|b| b.name().to_string()).collect();
                shell.pick("build", 0, names, self.chosen);
            }
            "builds" => {
                if let Some(&real) = self.visible_builds.get(index.max(0) as usize) {
                    self.choose_build(shell, real);
                    shell.nav.focus("invite", 0);
                }
            }
            "new" => self.ask_new(shell),
            "search.open" => self.open_build_search(shell),
            "search.close" => self.close_build_search(shell),
            "search.clear" => self.clear_build_search(shell),
            "edit" => self.edit_chosen(shell),
            "practice" => self.practice(shell),
            "duplicate" => self.duplicate(shell),
            "export" => self.open_export_menu(shell),
            "delete" => self.delete_or_locate(shell),
            "more" => self.open_menu(shell, &Key::new("more", 0)),
            "folder.pick" => self.pick_saves_folder(shell),
            "folder.refresh" => self.refresh_saves_folder(shell),
            "folder.clear" => self.clear_saves_folder(shell),
            "name.confirm" => self.confirm(shell),
            "name.cancel" => self.close_dialog(shell),
            // (New builds of saves: the system's file dialog, as the dialog closes.)
            "name.save" => {
                self.close_dialog(shell);
                self.import_chosen_files(shell);
            }
            "name.folder" => {
                self.close_dialog(shell);
                self.pick_saves_folder(shell);
            }
            // (Enter on the versions takes the other one.)
            "name.version" => self.step(shell, id, index, 1),
            "invite" => {
                self.problem = self.connect(shell, Way::Invite).err();
                self.refuse_or_show(shell);
            }
            "rooms" => self.open_room_browser(shell),
            "rooms.join-code" => {
                let code = self.code.clone();
                self.join_from_rooms(shell, &code, None);
            }
            "rooms.watch-code" => {
                let code = self.code.clone();
                self.start_watching(shell, &code, None);
            }
            "rooms.filter" => {
                self.room_filter_current = !self.room_filter_current;
                self.show_room_browser(shell);
                let ui = shell.ui();
                shell.nav.page_to_top(&ui, "rooms.list.");
            }
            "rooms.refresh" => {
                self.spectate_dir.refresh();
                self.show_room_browser(shell);
                let ui = shell.ui();
                shell.nav.page_to_top(&ui, "rooms.list.");
            }
            "rooms.list.join" => {
                let picked = visible_rooms(self.spectate_dir.rooms(), shell.game(), self.room_filter_current)
                    .get(index.max(0) as usize)
                    .map(|r| (r.code.clone(), r.meta.game.clone()));
                if let Some((code, game)) = picked {
                    self.join_from_rooms(shell, &code, Some(game.as_str()));
                }
            }
            "rooms.list.watch" => {
                let picked = visible_rooms(self.spectate_dir.rooms(), shell.game(), self.room_filter_current)
                    .get(index.max(0) as usize)
                    .map(|r| (r.code.clone(), r.meta.game.clone()));
                if let Some((code, game)) = picked {
                    self.start_watching(shell, &code, Some(game.as_str()));
                }
            }
            "rooms.close" => self.close_room_browser(shell),
            "watch.view-p1" => {
                if let Some(w) = &mut self.watching {
                    w.set_view(0);
                    self.sync_watch_view(shell, Instant::now());
                }
            }
            "watch.view-p2" => {
                if let Some(w) = &mut self.watching {
                    w.set_view(1);
                    self.sync_watch_view(shell, Instant::now());
                }
            }
            "watch.view-both" => {
                if let Some(w) = &mut self.watching {
                    w.set_both(true);
                    self.sync_watch_view(shell, Instant::now());
                }
            }
            "watch.save" => {
                let ok = self.watching.as_mut().is_some_and(|w| w.save_replay());
                shell.sound.play(if ok { Cue::Pick } else { Cue::Refused });
                self.sync_watch_view(shell, Instant::now());
            }
            "watch.settings" => self.open_watch_menu(shell, MatchPage::Settings),
            "watch.leave" => self.stop_watching(shell, None),
            // (The browser has no direct links: its button isn't there.)
            "direct" if !cfg!(target_arch = "wasm32") => self.open_direct(shell),
            // ---- The code's boxes: Enter on one goes to the next, and from the last to JOIN.
            "boxes.join" => {
                self.close_boxes(shell);
                let code = self.code.clone();
                self.join_from_rooms(shell, &code, None);
            }
            "boxes.cancel" => self.close_boxes(shell),
            _ if id.starts_with("boxes.") => match Play::box_focused(shell) {
                Some(at) if at + 1 < CODE_LENGTH => {
                    let row = self.boxes.map_or(0, |rows| rows[at + 1]);
                    shell.nav.focus(&code_box(at + 1), row as i32);
                }
                _ => shell.nav.focus("boxes.join", 0),
            },
            // ---- The direct connection's dialog.
            "direct.copy" => {
                let address = self.direct.as_ref().map(|d| d.host_address.clone()).unwrap_or_default();
                self.copy(shell, &address);
            }
            "direct.host" => {
                let problem = self.connect(shell, Way::Host).err();
                if let Some(direct) = &mut self.direct {
                    (direct.host_problem, direct.join_problem) = (problem, None);
                    shell.sound.play(Cue::Refused);
                    self.show(shell);
                }
            }
            "direct.connect" => {
                let address = self.direct.as_ref().map(|d| d.address.clone()).unwrap_or_default();
                let problem = direct_address(&address).and_then(|address| self.connect(shell, Way::Address(address))).err();
                if let Some(direct) = &mut self.direct {
                    if problem.is_some() {
                        shell.sound.play(Cue::Refused);
                    }
                    (direct.join_problem, direct.host_problem) = (problem, None);
                }
                self.show(shell);
            }
            "direct.cancel" => self.close_direct(shell),
            // ---- Waiting.
            "wait.copy" => {
                let invite = self.invite();
                self.copy(shell, &invite);
            }
            "wait.cancel" => self.leave(shell),
            "wait.train" => self.train(shell),
            // ---- The lobby.
            "lobby.ready" => {
                // (The lobby's answer is the mark: a build the settings can't play isn't made ready, and the line
                // says why.)
                if let Some(lobby) = self.session.as_mut().and_then(Session::lobby)
                    && !lobby.set_ready(!lobby.ready())
                {
                    shell.sound.play(Cue::Refused);
                }
                self.ended = None;
                shell.ui().global::<PlayView>().set_note_error(Default::default());
            }
            "lobby.first-to" | "lobby.custom-time" => self.step(shell, id, index, 1),
            "lobby.open" => {
                let open = !self.live.open;
                self.set_open(shell, open);
            }
            "lobby.spectate" => self.cycle_host_spectate_visibility(shell),
            "lobby.spectate-delay" => self.cycle_host_spectate_delay(shell),
            "lobby.stage" => self.open_stage_dialog(shell),
            "lobby.random-battle" => self.cycle_random_battle(shell),
            "lobby.abd-mode" => self.cycle_abd_mode(shell),
            "lobby.abd-cap" => self.pick_abd_cap(shell),
            "lobby.abd-guide" => self.open_abd_guide_dialog(shell),
            "abd-guide.close" => self.close_abd_guide_dialog(shell),
            "lobby.extra-rule" => self.toggle_extra_rule(shell),
            "lobby.prism-flash" => self.toggle_prism_flash(shell),
            "lobby.balloon-999" => self.toggle_balloon_999(shell),
            "lobby.weight-class" => self.cycle_stage_weight_class(shell),
            "lobby.sun" => self.toggle_sun_enabled(shell),
            "lobby.shout-mode" => self.toggle_ds_shout_max_only(shell),
            "lobby.tournament-intro" => self.cycle_tournament_intro(shell),
            "lobby.tournament-intro-color" => settings::open_tournament_color_dialog(shell),
            "lobby.modern-mode" => self.toggle_modern_mode(shell),
            "lobby.my-modern" => self.toggle_my_modern(shell),
            "lobby.my-modern-preset" => self.pick_my_modern_preset(shell),
            "lobby.cs-prob" => self.open_cs_prob_dialog(shell),
            "cs-prob.none" => self.set_cs_prob_fix(shell, saito_match::CsProbFix::NONE),
            "cs-prob.recommended" => {
                if let Some(game) = self.match_settings().map(|s| s.game) {
                    self.set_cs_prob_fix(shell, saito_match::CsProbFix::recommended(&game));
                }
            }
            "cs-prob.all" => {
                if let Some(game) = self.match_settings().map(|s| s.game) {
                    self.set_cs_prob_fix(shell, saito_match::CsProbFix::all(&game));
                }
            }
            "cs-prob.list.item" => self.toggle_cs_prob_item(shell, index),
            "cs-prob.close" => self.close_cs_prob_dialog(shell),
            "stage.mode-0" => self.set_stage_mode(shell, stage::StageMode::Default),
            "stage.mode-1" => self.set_stage_mode(shell, stage::StageMode::Random),
            "stage.mode-2" => self.set_stage_mode(shell, stage::StageMode::Escalating),
            "stage.mode-3" => self.set_stage_mode(shell, stage::StageMode::Custom),
            "stage.mode-4" => {
                if crate::music::available_favorites(&shell.games, &shell.settings.favorite_music).is_empty() {
                    shell.sound.play(Cue::Refused);
                } else {
                    self.set_stage_mode(shell, stage::StageMode::Favorites);
                }
            }
            "stage.list.bg" => self.open_stage_bg_picker(shell, index),
            "stage.list.bgm" => self.open_stage_bgm_picker(shell, index),
            "stage.list.fav" => self.open_stage_fav_picker(shell, index),
            "stage.reset" => {
                self.stage_config.reset_custom();
                self.save_stage_config(shell);
                shell.sound.play(Cue::Pick);
                self.show_stage(shell);
            }
            "stage.close" => self.close_stage_dialog(shell),
            // The host's Ruleset opens its top-level classes and custom rulesets as a list; the joiner's VIEW is beside it.
            "lobby.ruleset" => {
                if let Some((picks, at)) = self.lobby_ruleset_entries(shell).filter(|_| self.is_host())
                    && let Some((_, ready)) = shell.ready()
                {
                    let graphics = ready.graphics(shell.i18n.code);
                    let names = Names::of(ready.content(), &graphics);
                    let shown = picks.iter().map(|p| rulesets::shown_name(&names, &p.ruleset.name)).collect();
                    shell.pick("lobby.ruleset", 0, shown, at);
                }
            }
            "lobby.ruleset-sub" => {
                let next = !shell.ui().global::<PlayView>().get_ruleset_sub();
                self.set_ruleset_sub(shell, next);
            }
            "lobby.ruleset-mixed" => {
                let next = !shell.ui().global::<PlayView>().get_ruleset_mixed();
                self.set_ruleset_mixed(shell, next);
            }
            "lobby.rules" => self.open_rules(shell),
            "lobby.change" | "lobby.card-change" => {
                if matches!(self.stage, Stage::Waiting) && practice::running(shell) {
                    practice::stop(shell);
                }
                self.changing = true;
                self.change_search.clear();
                self.sync_change_list(shell);
                shell.nav.open("change.", Key::new("change.builds", self.change_visible_chosen().unwrap_or(0) as i32));
                shell.ui().global::<PlayView>().set_changing(true);
            }
            // Another build: any whose file reads. (One that can't be played as the match's settings stand is
            // the lobby's to say: it can't be made ready, and the line says why.)
            "change.builds" => {
                let Some(&index) = self.change_visible.get(index.max(0) as usize) else { return };
                let abd_mode = self
                    .session
                    .as_mut()
                    .and_then(Session::lobby)
                    .map_or_else(|| self.waiting.as_ref().map_or(self.live.abd_mode, |w| w.abd_mode), |l| l.settings().abd_mode);
                let side = shell
                    .ready()
                    .and_then(|(_, r)| self.builds.get(index).and_then(|b| b.side_for(r.content(), abd_mode)))
                    .or_else(|| self.builds.get(index).and_then(|b| b.side().cloned()));
                if let Some(side) = side {
                    self.choose_build(shell, index);
                    // (Nothing of it is said to the other player; a ready mark was for the build before.)
                    if let Some(lobby) = self.session.as_mut().and_then(Session::lobby) {
                        lobby.set_side(side);
                    }
                    self.wait_checked = None;
                    self.show_card(shell);
                    self.show_live(shell);
                    self.close_change(shell);
                } else {
                    shell.sound.play(Cue::Refused);
                }
            }
            "change.cancel" => self.close_change(shell),
            "lobby.leave" => self.leave(shell),
            // ---- EXE6 Random Battle pre-battle prep.
            "prep.slot" => {
                self.prep.slot = (index.max(0) as usize).min(29);
                self.prep.notice.clear();
                if self.prep.tagging.is_some() {
                    self.prep_toggle_tag(shell);
                } else {
                    self.sync_random_prep(shell, true);
                }
            }
            "prep.reg" => self.prep_toggle_regular(shell),
            "prep.tag" => self.prep_toggle_tag(shell),
            "prep.clear" => self.prep_clear_marks(shell),
            "prep.ready" => self.prep_toggle_ready(shell),
            "prep.leave" => self.leave(shell),
            // ---- The match's menu. (The practice session's beside an invite is Practice's to hear.)
            "menu.resume" => {
                if self.watch_menu {
                    self.close_watch_menu(shell);
                } else {
                    shell.close_menu();
                }
            }
            "menu.controls" => self.set_page(shell, MatchPage::Controls),
            "menu.settings" => self.set_page(shell, MatchPage::Settings),
            "menu.rotate" => {
                shell.toggle_battle_orientation();
                if self.watch_menu {
                    self.close_watch_menu(shell);
                } else {
                    shell.close_menu();
                }
            }
            "menu.back" => {
                if self.watch_menu && self.watch_menu_direct {
                    self.close_watch_menu(shell);
                } else {
                    self.set_page(shell, MatchPage::Menu);
                }
            }
            "menu.set.delay" => {}
            // (The settings and the controls as the Settings screen changes them.)
            "menu.set.language" => settings::pick_language(shell, id),
            "menu.set.picture" => settings::pick_picture_size(shell, id),
            "menu.set.fullscreen" => self.set_full_screen(shell, !shell.settings.full_screen),
            "menu.set.reduce-flashes" | "menu.set.hide-aura-number" | "menu.set.sync-dark-buster-arm" | "menu.set.text" | "menu.set.hud" | "menu.set.smooth" | "menu.set.fill" | "menu.set.hd-chip-art" => {
                self.set_enhancement(shell, id, None);
            }
            "menu.set.exe3-hud-style" => {
                let next = crate::settings::Exe3HudStylePref::from_index(shell.settings.exe3_hud_style.as_index() as i32 + 1);
                self.set_exe3_hud_style(shell, next);
            }
            "menu.set.opponent-hp-position" => {
                let next = crate::settings::OpponentHpPositionPref::from_index(shell.settings.opponent_hp_position.as_index() as i32 + 1);
                self.set_opponent_hp_position(shell, next);
            }
            "menu.set.opponent-name-display" => {
                let next = crate::settings::OpponentNameDisplayPref::from_index(shell.settings.opponent_name_display.as_index() as i32 + 1);
                self.set_opponent_name_display(shell, next);
            }
            "menu.set.tournament-intro-color" => settings::open_tournament_color_dialog(shell),
            "menu.set.music-mute" => self.toggle_mute(shell, true),
            "menu.set.effects-mute" => self.toggle_mute(shell, false),
            "menu.set.keyboard-only" => self.set_keyboard_only_custom(shell, !shell.settings.keyboard_only_custom),
            "menu.set.watch-inputs" => self.set_watch_inputs(shell, !self.watch_inputs),
            "menu.keys.key" | "menu.keys.button" => self.binding.ask(shell, index, id == "menu.keys.button"),
            "menu.reset" => {
                self.binding.reset(shell);
                self.show_match(shell);
            }
            "menu.leave" if self.watch_menu => self.stop_watching(shell, None),
            "menu.leave" if matches!(self.stage, Stage::Match { .. }) => self.reopen(shell, None),
            // ---- The match's result.
            "result.go" => self.go_on(shell),
            _ => {}
        }
    }

    fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) {
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.step(shell, id, index, by));
            return self.ruleset_outcome(shell, outcome);
        }
        match id {
            "build" => {
                let count = self.builds.len() as i32;
                if count > 0 {
                    self.choose_build(shell, (self.chosen as i32 + by).rem_euclid(count) as usize);
                }
            }
            // (Around from the last to the first, as the stepper went from best of three to a single battle.)
            "lobby.first-to" => {
                let (first, count) = (*FIRST_TO.start() as i32, FIRST_TO.len() as i32);
                self.set_first_to(shell, (first + (self.live.first_to - first + by).rem_euclid(count)) as u8);
            }
            "lobby.open" => self.set_open(shell, by > 0),
            "lobby.custom-time" => self.step_custom_time(shell, by),
            "lobby.ruleset" => self.pick_ruleset(shell, 0, by),
            "lobby.ruleset-sub" => self.set_ruleset_sub(shell, by > 0),
            "lobby.ruleset-mixed" => self.set_ruleset_mixed(shell, by > 0),
            "lobby.my-modern" => {
                let desired = by > 0;
                if self.live.modern_mode && !self.live.ready && shell.settings.modern_enabled != desired {
                    self.toggle_my_modern(shell);
                }
            }
            "lobby.my-modern-preset" => self.step_my_modern_preset(shell, by),
            "lobby.delay" | "menu.set.delay" => self.set_delay(shell, by),
            "stage.list.bg" => self.step_stage_bg(shell, index, by),
            "stage.list.bgm" => self.step_stage_bgm(shell, index, by),
            "menu.set.music" => self.set_levels(shell, (shell.settings.music as i32 + 5 * by).clamp(0, 100) as u32, shell.settings.effects),
            "menu.set.effects" => self.set_levels(shell, shell.settings.music, (shell.settings.effects as i32 + 5 * by).clamp(0, 100) as u32),
            "menu.set.language" => settings::set_language(shell, crate::lang::step(shell.i18n.code, by)),
            "menu.set.picture" => {
                settings::step_picture_size(shell, by);
                if let Some(w) = &mut self.watching {
                    w.mark_stale();
                }
                self.show_match(shell);
            }
            "menu.set.fullscreen" => self.set_full_screen(shell, by > 0),
            // (Enhanced is the first of the two.)
            "menu.set.reduce-flashes" | "menu.set.hide-aura-number" | "menu.set.sync-dark-buster-arm" | "menu.set.text" | "menu.set.hud" | "menu.set.smooth" | "menu.set.fill" | "menu.set.hd-chip-art" => {
                self.set_enhancement(shell, id, Some(by > 0));
            }
            "menu.set.exe3-hud-style" => {
                let next = crate::settings::Exe3HudStylePref::from_index(shell.settings.exe3_hud_style.as_index() as i32 + by);
                self.set_exe3_hud_style(shell, next);
            }
            "menu.set.opponent-hp-position" => {
                let next = crate::settings::OpponentHpPositionPref::from_index(shell.settings.opponent_hp_position.as_index() as i32 + by);
                self.set_opponent_hp_position(shell, next);
            }
            "menu.set.opponent-name-display" => {
                let next = crate::settings::OpponentNameDisplayPref::from_index(shell.settings.opponent_name_display.as_index() as i32 + by);
                self.set_opponent_name_display(shell, next);
            }
            "menu.set.keyboard-only" => self.set_keyboard_only_custom(shell, by > 0),
            "menu.set.watch-inputs" => self.set_watch_inputs(shell, by > 0),
            "name.version" => self.step_version(shell, by),
            _ => {}
        }
    }

    fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.choose(shell, id, index, choice));
            return self.ruleset_outcome(shell, outcome);
        }
        match id {
            "build" => self.choose_build(shell, choice.max(0) as usize),
            // The build's menu: from ⋯, or a right click on a row of the list (the press chose that build).
            "more" if self.part() == PlayPart::Builds => self.menu_chosen(shell, choice),
            "export-menu" if self.part() == PlayPart::Builds => self.export_menu_chosen(shell, choice),
            "row-menu" if self.part() == PlayPart::Builds && self.naming.is_none() => self.open_menu(shell, &Key::new("builds", index)),
            "name.version" => self.choose_version(shell, choice.max(0) as usize),
            "lobby.open" => self.set_open(shell, choice == 1),
            "lobby.ruleset" => self.pick_ruleset(shell, choice, 0),
            "lobby.abd-cap" => {
                let cap = (choice > 0).then_some(choice.clamp(1, saito_match::abd_mode::MAX_CHIP_CAP as i32) as u8);
                self.set_abd_chip_cap(shell, cap);
            }
            "lobby.ruleset-sub" => self.set_ruleset_sub(shell, choice == 1),
            "lobby.ruleset-mixed" => self.set_ruleset_mixed(shell, choice == 1),
            "lobby.my-modern-preset" => self.choose_my_modern_preset(shell, choice),
            "stage.list.bg" => self.choose_stage_bg(shell, index, choice),
            "stage.list.bgm" => self.choose_stage_bgm(shell, index, choice),
            "stage.list.fav" => self.choose_stage_fav(shell, index, choice),
            "menu.set.music" => self.set_levels(shell, choice.clamp(0, 100) as u32, shell.settings.effects),
            "menu.set.effects" => self.set_levels(shell, shell.settings.music, choice.clamp(0, 100) as u32),
            "menu.set.language" => settings::choose_language(shell, choice),
            "menu.set.picture" => {
                settings::set_picture_size(shell, choice.max(0) as u32);
                if let Some(w) = &mut self.watching {
                    w.mark_stale();
                }
                self.show_match(shell);
            }
            "menu.set.fullscreen" => self.set_full_screen(shell, choice == 1),
            "menu.set.reduce-flashes" | "menu.set.hide-aura-number" | "menu.set.sync-dark-buster-arm" | "menu.set.text" | "menu.set.hud" | "menu.set.smooth" | "menu.set.fill" | "menu.set.hd-chip-art" => {
                self.set_enhancement(shell, id, Some(choice == 1));
            }
            "menu.set.exe3-hud-style" => {
                self.set_exe3_hud_style(shell, crate::settings::Exe3HudStylePref::from_index(choice));
            }
            "menu.set.opponent-hp-position" => {
                self.set_opponent_hp_position(shell, crate::settings::OpponentHpPositionPref::from_index(choice));
            }
            "menu.set.opponent-name-display" => {
                self.set_opponent_name_display(shell, crate::settings::OpponentNameDisplayPref::from_index(choice));
            }
            "menu.set.keyboard-only" => self.set_keyboard_only_custom(shell, choice == 1),
            "menu.set.watch-inputs" => self.set_watch_inputs(shell, choice == 1),
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, id: &str, index: i32, text: &str, done: bool) {
        if RulesPage::owns(id) {
            let outcome = self.rules.as_mut().map_or(Outcome::Nothing, |page| page.edit(shell, id, index, text, done));
            return self.ruleset_outcome(shell, outcome);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        match id {
            "rooms.code" => {
                self.code = code_typed(text);
                self.room_error.clear();
                view.set_room_code(code_shown(&self.code).into());
                view.set_room_error(Default::default());
                view.set_room_quiet(false);
            }
            "search" => {
                let next = list::clean_search_query(text);
                if self.build_search != next {
                    self.build_search = next;
                    self.sync_build_list(shell);
                    shell.nav.list_to_top(&ui, "builds");
                }
            }
            "change.search" => {
                let next = list::clean_search_query(text);
                if self.change_search != next {
                    self.change_search = next;
                    self.sync_change_list(shell);
                    shell.nav.list_to_top(&ui, "change.builds");
                }
            }
            "name.name" => self.edit_name(shell, text, done),
            "direct.address" => {
                if let Some(direct) = &mut self.direct {
                    direct.address = address_typed(text);
                    view.set_address(direct.address.as_str().into());
                    if direct.join_problem.take().is_some() {
                        view.set_join_message(Default::default());
                    }
                }
            }
            _ => {}
        }
    }

    /// Enter in the code's field joins with it, and in the direct connection's address connects, as CONNECT does.
    fn submitted(&mut self, shell: &mut Shell, id: &str, index: i32) {
        match id {
            "search" => {
                if !self.visible_builds.is_empty() {
                    let row = self.visible_chosen().unwrap_or(0) as i32;
                    shell.nav.focus("builds", row);
                }
            }
            "change.search" => {
                if !self.change_visible.is_empty() {
                    let row = self.change_visible_chosen().unwrap_or(0) as i32;
                    shell.nav.focus("change.builds", row);
                }
            }
            "rooms.code" => self.activate(shell, "rooms.join-code", index),
            "direct.address" => self.activate(shell, "direct.connect", index),
            _ => {}
        }
    }

    fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        if let Some(page) = self.rules.as_mut().filter(|_| RulesPage::owns(id)) {
            return page.focused(shell, id, index);
        }
        // (A binding asked for is asked no more once the focus moves, as on the Settings screen.)
        self.binding.stop(shell);
        // The list's row under the cursor is the build chosen: the overview beside it follows.
        if id == "builds"
            && let Some(&real) = self.visible_builds.get(index.max(0) as usize)
        {
            self.choose_build(shell, real);
        }
        // A box of the code's: the character the focus is on in it.
        if let Some(at) = id.strip_prefix("boxes.").and_then(|at| at.parse::<usize>().ok()) {
            self.set_box(shell, at, index.max(0) as usize);
        }
        // Focused chip row in Random Battle pre-battle prep.
        if id == "prep.slot" && matches!(self.stage, Stage::RandomPrep) {
            let slot = (index.max(0) as usize).min(29);
            if slot != self.prep.slot {
                self.prep.slot = slot;
                self.sync_random_prep(shell, true);
            }
        }
    }

    /// Delete on the builds' list asks whether the chosen build goes (and with a build's name being asked for,
    /// nothing else is done: the game stays). The shoulders, in the lobby: the next control and the one before
    /// (its row of settings can't be walked with Left and Right, which change them).
    fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.naming.is_some() {
            return true;
        }
        let on_list = shell.nav.focused().is_some_and(|k| k.id == "builds" || k.id == "build");
        if action == Action::Delete && on_list && self.part() == PlayPart::Builds {
            self.ask_delete(shell);
            return true;
        }
        if !matches!(self.stage, Stage::Lobby) || shell.battle.is_some() || !matches!(action, Action::Previous | Action::Next) {
            return false;
        }
        shell.nav.tab(&shell.ui(), action == Action::Previous);
        shell.sound.play(Cue::Cursor);
        true
    }

    /// The builds' part on a desktop: Right from the list goes past the overview (no control) to EDIT, or ⋯
    /// where it can't be used; Tab goes through the zones in their order, the builds (+ NEW BUILD, the list),
    /// the chosen build (EDIT, ⋯), then the ways to play it online (HOST, ROOM LIST, DIRECT CONNECT).
    fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
        if self.part() != PlayPart::Builds || shell.scale.phone || self.naming.is_some() || self.direct.is_some() || self.boxes.is_some() || self.spectate_dir.is_open() {
            return false;
        }
        let ui = shell.ui();
        match action {
            Action::Right if shell.nav.focused().is_some_and(|k| k.id == "builds") => shell.nav.focus_first(&ui, &["edit", "practice", "duplicate", "export", "delete"]),
            Action::NextFocus | Action::PreviousFocus => {
                shell.nav.tab_in(&ui, action == Action::PreviousFocus, &["new", "search.open", "search", "search.close", "builds", "search.clear", "folder.pick", "folder.refresh", "folder.clear", "edit", "practice", "duplicate", "export", "delete", "invite", "rooms", "direct"]);
                true
            }
            _ => false,
        }
    }

    /// In the code's boxes, a character typed goes into the box the focus is on, and the focus to the next. Over
    /// the match's menu Tab shows the builds while it is held, as in the match (`Keys::tab`), and moves no focus.
    fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        if let Some(page) = self.rules.as_mut() {
            return page.key(shell, key);
        }
        if self.binding.key(shell, key) {
            self.show_match(shell);
            return true;
        }
        if key.code == KeyCode::Tab && self.menu_open(shell) {
            return true;
        }
        let is_find_shortcut = !key.repeat
            && ((key.primary && key.code == KeyCode::KeyF)
                || (!key.primary && !shell.nav.editing() && key.text.as_deref() == Some("/")));
        if is_find_shortcut {
            if self.changing {
                let ui = shell.ui();
                shell.nav.focus_editing(&ui, "change.search", 0);
                return true;
            }
            if self.part() == PlayPart::Builds
                && !shell.scale.phone
                && self.naming.is_none()
                && self.direct.is_none()
                && self.boxes.is_none()
                && !self.spectate_dir.is_open()
                && !self.builds.is_empty()
            {
                self.open_build_search(shell);
                return true;
            }
        }
        if matches!(self.stage, Stage::Spectating) && !self.watch_menu && !key.repeat && key.code == KeyCode::KeyI {
            self.set_watch_inputs(shell, !self.watch_inputs);
            shell.sound.play(Cue::Pick);
            return true;
        }
        if matches!(self.stage, Stage::RandomPrep) && !key.repeat {
            match key.code {
                KeyCode::KeyR => {
                    self.prep_toggle_regular(shell);
                    return true;
                }
                KeyCode::KeyT => {
                    self.prep_toggle_tag(shell);
                    return true;
                }
                KeyCode::Delete | KeyCode::Backspace => {
                    self.prep_clear_marks(shell);
                    return true;
                }
                _ => {}
            }
        }
        let (Some(rows), Some(at)) = (self.boxes, Play::box_focused(shell)) else { return false };
        let typed = key.text.as_deref().and_then(|t| t.chars().next()).map(|c| c.to_ascii_uppercase());
        let Some(row) = typed.and_then(|c| ALPHABET.find(c)) else { return false };
        self.set_box(shell, at, row);
        shell.nav.set_row(&code_box(at), row as i32);
        match at + 1 < CODE_LENGTH {
            true => shell.nav.focus(&code_box(at + 1), rows[at + 1] as i32),
            false => shell.nav.focus("boxes.join", 0),
        }
        true
    }

    /// A pad can't type a code: its confirm on the code's field opens the six boxes. (A pad's button for a binding
    /// asked for is the binding's.)
    fn mouse(&mut self, shell: &mut Shell, button: MouseButton) -> bool {
        if self.binding.mouse(shell, button) {
            self.show_match(shell);
            return true;
        }
        false
    }

    fn button(&mut self, shell: &mut Shell, button: Button) -> bool {
        if self.binding.button(shell, button) {
            self.show_match(shell);
            return true;
        }
        if matches!(self.stage, Stage::RandomPrep) {
            match button {
                Button::North => {
                    self.prep_toggle_regular(shell);
                    return true;
                }
                Button::Back => {
                    self.prep_toggle_tag(shell);
                    return true;
                }
                _ => {}
            }
        }
        let on_field = shell.nav.focused().is_some_and(|k| k.id == "rooms.code") && !shell.nav.editing();
        if button != shell.bindings.confirm_button() || !on_field || !self.spectate_dir.is_open() || self.boxes.is_some() {
            return false;
        }
        shell.sound.play(Cue::Pick);
        self.open_boxes(shell);
        true
    }

    fn back(&mut self, shell: &mut Shell) -> bool {
        // (Over a match's result, Back goes on as CONTINUE does: the match is over, and the other player stays.)
        if self.result_shown() {
            self.go_on(shell);
        } else if self.rules.is_some() {
            if !self.rules.as_mut().is_some_and(RulesPage::defer_close) {
                self.close_rules(shell);
            }
        } else if self.naming.is_some() {
            self.close_dialog(shell);
        } else if self.boxes.is_some() {
            self.close_boxes(shell);
        } else if self.direct.is_some() {
            self.close_direct(shell);
        } else if self.spectate_dir.is_open() {
            self.close_room_browser(shell);
        } else if self.watch_menu {
            if self.page != MatchPage::Menu && !self.watch_menu_direct {
                self.set_page(shell, MatchPage::Menu);
            } else {
                self.close_watch_menu(shell);
            }
        } else if matches!(self.stage, Stage::Spectating) {
            self.open_watch_menu(shell, MatchPage::Menu);
        } else if self.stage_dialog {
            self.close_stage_dialog(shell);
        } else if self.cs_prob_dialog {
            self.close_cs_prob_dialog(shell);
        } else if self.abd_guide_dialog {
            self.close_abd_guide_dialog(shell);
        } else if self.changing {
            self.close_change(shell);
        } else if matches!(self.stage, Stage::RandomPrep) && self.prep.tagging.is_some() {
            self.prep.tagging = None;
            self.prep.notice.clear();
            shell.sound.play(Cue::Back);
            self.sync_random_prep(shell, true);
        } else if matches!(self.stage, Stage::Lobby | Stage::RandomPrep) {
            // (Leaving ends the link for both players: one key pressed by mistake shouldn't. The lobby's own
            // LEAVE leaves at once.)
            let ui = shell.ui();
            let view = ui.global::<PlayView>();
            let mut leave = crate::shell::button(&view.get_leave_word(), saito_ui::ButtonKind::Ghost);
            leave.danger = true;
            shell.ask(Dialog {
                tag: LEAVE_LOBBY,
                title: view.get_leave_question().into(),
                message: String::new(),
                buttons: vec![crate::shell::button(&view.get_cancel_word(), saito_ui::ButtonKind::Ghost), leave],
                focus: 0,
                cancel: 0,
            });
        } else if !matches!(self.stage, Stage::Idle) {
            self.leave(shell);
        } else if self.part() == PlayPart::Builds && self.build_search_open {
            self.close_build_search(shell);
        } else {
            return false;
        }
        true
    }

    /// A row this screen added to the practice menu was chosen; a question this screen asked (whether a build goes,
    /// whether the lobby is left) was answered.
    fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        if tag == rules_page::DELETE {
            if let Some(page) = self.rules.take() {
                match page.answered(shell, choice) {
                    Ok(outcome) => self.ruleset_outcome(shell, outcome),
                    Err(page) => self.rules = Some(page),
                }
            }
            return;
        }
        if tag == list::DELETE {
            if choice == 1 {
                self.delete(shell);
            }
            return;
        }
        // (Still in the lobby: a match may have been agreed meanwhile, or the lobby ended.)
        if tag == LEAVE_LOBBY {
            if choice == 1 && matches!(self.stage, Stage::Lobby | Stage::RandomPrep | Stage::Loading { .. }) {
                self.leave(shell);
            }
            return;
        }
        if tag != WAIT_ROWS || !matches!(self.stage, Stage::Waiting) {
            return;
        }
        match choice {
            practice::EXIT => self.leave(shell),
            // (A phone's one row: STOP PRACTICE.)
            0 => practice::stop(shell),
            _ => {}
        }
    }

    /// A save, tactic, or folder dropped on the builds is imported or mounted as the external saves folder.
    fn dropped(&mut self, shell: &mut Shell, path: &std::path::Path) {
        if self.part() == PlayPart::Builds && self.naming.is_none() && self.direct.is_none() && self.boxes.is_none() && !self.spectate_dir.is_open() {
            if saito_files::is_dir(path) {
                self.saves_folder_chosen(shell, path.to_path_buf());
            } else {
                self.import(shell, &[path.to_path_buf()]);
            }
        }
    }

    /// Saves, folder, or rulesets chosen in the system's dialog.
    fn chosen(&mut self, shell: &mut Shell, purpose: &str, paths: &[std::path::PathBuf]) {
        match purpose {
            list::SAVE_FILES => self.import(shell, paths),
            list::SAVE_FOLDER => {
                if let Some(folder) = paths.first() {
                    self.saves_folder_chosen(shell, folder.clone());
                }
            }
            rules_page::RULESET_FILES => {
                if let Some(page) = self.rules.as_mut() {
                    let outcome = page.import_paths(shell, paths);
                    self.ruleset_outcome(shell, outcome);
                }
            }
            _ => {}
        }
    }

    /// The builds shown (Tab or Select held), over the match or its menu: Up and Down scroll them a step, Page Up
    /// and Down a page less a step, Home and End to their ends. They take them all while they show, at an end too:
    /// the menu's focus stays where it was under them, and over the match the battle hears none of them (the
    /// shell keeps its keys: [`Play::set_peek`]).
    fn scroll(&mut self, shell: &mut Shell, action: Action) -> bool {
        let Some(by) = Scroll::of(action).filter(|_| self.peeking()) else { return false };
        if Self::scroll_peek(shell, by) {
            shell.sound.play(Cue::Cursor);
        }
        true
    }

    /// The right stick and Shift's scrolls: the builds shown over the match, while they show; else, on the
    /// builds, the chosen build's overview where it is taller than its frame (its column; the list beside it
    /// scrolls with the focus).
    fn scroll_view(&mut self, shell: &mut Shell, by: Scroll) -> Option<bool> {
        if self.peeking() {
            return Some(Self::scroll_peek(shell, by));
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        // (As the overview shows: a readable build chosen, on the builds with nothing open over them.)
        let shown = self.part() == PlayPart::Builds && !shell.scale.handheld() && view.get_chosen() >= 0 && view.get_readable();
        let over = self.naming.is_some() || self.direct.is_some() || self.boxes.is_some() || self.spectate_dir.is_open();
        if !shown || over || view.get_sheet_span() <= 0.5 {
            return None;
        }
        let at = (-view.get_sheet_y()).min(view.get_sheet_span());
        let to = by.to(at, view.get_sheet_span(), view.get_sheet_view());
        if (to - at).abs() < 0.01 {
            return Some(false);
        }
        view.set_sheet_y(-to);
        Some(true)
    }

    fn battle(&mut self, shell: &mut Shell, event: BattleEvent) {
        match (event, &self.stage) {
            // The match begins: it is recorded from its first tick, by its agreement.
            (BattleEvent::Started, Stage::Loading { presentation, .. }) => {
                let recorded_presentation = presentation.clone();
                self.stage = Stage::Match { result: None };
                self.recorded_replay = None;
                // (Not in the screenshot pass, which keeps nothing, unless it is told where the replays go.)
                if (!shell.still || std::env::var_os("SAITO_REPLAYS").is_some())
                    && let (Some(agreed), Some((game, ready)), Some(b)) = (&self.agreed, shell.ready(), shell.battle.as_mut())
                    && let Some((recorder, path)) = recorder(ready.content(), agreed, &game, recorded_presentation)
                {
                    if let Err(why) = b.stage.player.record(recorder) {
                        crate::errors::log("recording the match", &why);
                    } else {
                        self.recorded_replay = Some((path, None));
                    }
                }
                if let (Some(host), Some(agreed), Some((_, ready)), Some(b)) =
                    (&mut self.host_spectate, &self.agreed, shell.ready(), shell.battle.as_mut())
                {
                    let when = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    if let Some(rec) = host.make_recorder(ready.content(), agreed, when)
                        && let Err(why) = b.stage.player.record_spectate(rec)
                    {
                        crate::errors::log("starting spectator stream", &why);
                    }
                }
            }
            // The match stopped with the link still up (the other player left it, or went silent): both are
            // back in the lobby, which says why.
            (BattleEvent::Stopped(reason), Stage::Match { .. }) => self.reopen(shell, UserError::of_stop(reason)),
            (BattleEvent::Finished(_), Stage::Match { .. }) => self.reopen(shell, None),
            _ => {}
        }
    }

    /// The loop's first half: what the link brought, to the lobby.
    fn frame(&mut self, shell: &mut Shell, now: Instant, _shown: bool) {
        tour::frame(shell, now);
        if let Some((game, _)) = self.pending_room_join.as_ref() {
            let game = game.clone();
            if !self.spectate_dir.is_open() || shell.game() != Some(game.as_str()) {
                self.pending_room_join = None;
            } else if shell.ready().is_some_and(|(g, _)| g == game) {
                let (_, code) = self.pending_room_join.take().unwrap();
                self.read_builds(shell, &game);
                self.room_error.clear();
                if let Err(err) = self.connect(shell, Way::Code(code)) {
                    self.room_error = err.line(&shell.ui());
                    shell.sound.play(Cue::Refused);
                }
                self.show(shell);
            } else if shell.games.get(&game).is_none_or(|e| {
                matches!(
                    e.state,
                    crate::games::State::NoRoms | crate::games::State::Failed | crate::games::State::NoContent { .. }
                )
            }) {
                self.pending_room_join = None;
                self.room_error = UserError::OtherGame { game: Shell::game_name(&game) }.line(&shell.ui());
                shell.sound.play(Cue::Refused);
                self.show_room_browser(shell);
            }
        }
        let connect_arrived = self.pending_connect.as_ref().and_then(|(_, slot)| slot.borrow_mut().take());
        if let Some(outcome) = connect_arrived {
            let (way, _) = self.pending_connect.take().unwrap();
            let err = match outcome {
                crate::moderation::NameCheckOutcome::Allowed(_) => self.open_session(shell, way).err(),
                crate::moderation::NameCheckOutcome::Blocked => Some(UserError::NameNotAllowed),
                crate::moderation::NameCheckOutcome::RateLimited | crate::moderation::NameCheckOutcome::Unavailable(_) => {
                    Some(UserError::ServerUnreachable)
                }
            };
            if let Some(err) = err {
                if self.spectate_dir.is_open() {
                    self.room_error = err.line(&shell.ui());
                    shell.sound.play(Cue::Refused);
                    self.show_room_browser(shell);
                } else {
                    self.problem = Some(err);
                    self.refuse_or_show(shell);
                }
            } else {
                self.show(shell);
            }
        }
        let create_arrived = self.pending_create.as_ref().and_then(|(_, _, slot)| slot.borrow_mut().take());
        if let Some(outcome) = create_arrived {
            let (name, version, _) = self.pending_create.take().unwrap();
            match outcome {
                crate::moderation::NameCheckOutcome::Allowed(clean) => {
                    if let Some(kit) = builds::kit(shell) {
                        let final_name = if clean.is_empty() { name } else { clean };
                        self.naming = None;
                        shell.nav.close("name.");
                        self.show_dialog(shell);
                        self.create(shell, &kit, &final_name, version);
                    }
                }
                crate::moderation::NameCheckOutcome::Blocked => {
                    shell.fail(UserError::NameNotAllowed);
                }
                crate::moderation::NameCheckOutcome::RateLimited | crate::moderation::NameCheckOutcome::Unavailable(_) => {
                    shell.fail(UserError::ServerUnreachable);
                }
            }
        }
        if let Some(frame) = self.rules.as_mut().map(|p| p.frame(shell)) {
            if !matches!(frame.outcome, Outcome::Nothing) {
                self.ruleset_outcome(shell, frame.outcome);
            }
            if frame.close {
                self.close_rules(shell);
            }
        }
        if self.spectate_dir.is_open() && self.spectate_dir.poll(now) {
            self.show_room_browser(shell);
        }
        if self.stage_dialog {
            practice::poll_background_thumbs(shell);
        }
        if matches!(self.stage, Stage::Spectating) {
            self.poll_watching(shell, now);
            return;
        }
        let fed = match &mut self.session {
            Some(session) => session.feed(now).map(|heard| (heard, session.reconnecting().is_some())),
            None => return,
        };
        match fed {
            // (The pass's count of what a link saw, where it keeps one.)
            Ok((heard, down)) if shell.still => tour::heard(now, heard, down),
            Ok(_) => {}
            Err(error) => self.link_failed(shell, &error),
        }
        // (The keys are the practice battle's beside an invite: the cursor is on none of the panel's buttons.)
        if matches!(self.stage, Stage::Waiting) && shell.battle_has_keys() {
            let pad = shell.nav.pad();
            shell.nav.show_cursor(false, pad);
        }
    }

    /// The loop's second half, after the battle's ticks: the lobby polled, what it says shown and sent.
    fn frame_end(&mut self, shell: &mut Shell, now: Instant) {
        if matches!(self.stage, Stage::Lobby) {
            self.follow_content(shell);
        }
        let Some(session) = &mut self.session else { return };
        // This side's loading, said to the other.
        if let Stage::Loading { gate, .. } = &self.stage
            && let Some(lobby) = session.lobby()
        {
            let mine = gate.mine.get();
            lobby.set_loading(mine);
            if mine >= 1.0 {
                lobby.set_loaded();
            }
        }
        let stands = session.poll(now);
        match (stands, &self.stage) {
            // The server gave the invite its code: the wait for the other player.
            (Stands::Meeting, Stage::Meeting) if session.way == Way::Invite && session.code().is_some() => self.wait(shell),
            // The other player has come.
            (Stands::Meeting, Stage::Meeting | Stage::Waiting) if session.is_open() => self.enter_lobby(shell),
            (Stands::Meeting, _) => {}
            (Stands::Failed(failure), _) => {
                let error = UserError::of_lobby(&failure);
                return self.ended(shell, error);
            }
            // EXE6 Random Battle pre-battle prep: stats check, 30-chip folder check, Regular/Tag selection.
            (Stands::RandomPrep(_), Stage::Lobby) => {
                self.enter_random_prep(shell);
            }
            (Stands::RandomPrep(_), Stage::RandomPrep) => {
                self.sync_random_prep(shell, false);
            }
            // A match is agreed.
            (Stands::Loading(_), Stage::Lobby | Stage::RandomPrep) => {
                if let Some(agreed) = session.agreement(now) {
                    self.load(shell, agreed);
                }
            }
            (Stands::Loading(seed), Stage::Loading { seed: loading, gate, .. }) if seed == *loading => {
                let theirs = session.lobby().map_or(0.0, |l| l.their_loading());
                gate.theirs.set(theirs);
            }
            // Both sides have loaded: the match's driver, on the channel the lobby gives it once.
            (Stands::Start(seed), Stage::Loading { seed: loading, gate, .. }) if seed == *loading => {
                if !gate.go.get()
                    && let (Some(agreed), Some(channel)) = (&self.agreed, session.channel())
                {
                    let delay = shell.settings.resolved_input_delay(session.ping());
                    let options = NetOptions { input_delay: delay, ..NetOptions::default() };
                    *gate.driver.borrow_mut() = Some(Box::new(NetPlayer::new(channel, agreed.side, agreed.set.clone(), options)));
                    gate.theirs.set(1.0);
                    gate.go.set(true);
                }
            }
            // The other player took their ready back as the match was agreed: the lobby again.
            (Stands::Lobby, Stage::Loading { .. } | Stage::RandomPrep) => self.reopen(shell, None),
            (Stands::Lobby | Stands::RandomPrep(_) | Stands::Loading(_) | Stands::Start(_), _) => {}
            (Stands::Playing, Stage::Match { result }) => {
                let over = shell.battle.as_ref().and_then(|b| b.stage.player.result());
                let ended = *result;
                let their_back = session.lobby().is_some_and(|l| l.their_reopened());
                match (over, ended) {
                    // The set is over, and the game has shown its result: saito's, over the picture, until the
                    // player goes on or a few seconds pass; then the lobby.
                    (Some(over), None) => {
                        let shown = self.show_result(shell, over);
                        self.stage = Stage::Match { result: Some(Ended { since: now, shown }) };
                    }
                    (Some(_), Some(Ended { since, shown })) if now.saturating_duration_since(since) >= if shown { RESULT_STAYS } else { RESULT_SHOWN } => self.reopen(shell, None),
                    (Some(_), Some(Ended { shown: true, .. })) => self.result_sounds(shell, now),
                    // The other player is back in the lobby and this one's set isn't over: they ended the
                    // match on their side.
                    (None, _) if their_back => self.reopen(shell, UserError::of_stop(StopReason::OpponentLeft)),
                    _ => {}
                }
            }
            (Stands::Playing, _) => {}
        }
        // What the lobby and the match's player have to say goes out.
        let sent = match &mut self.session {
            Some(session) => session.send(),
            None => return,
        };
        if let Err(error) = sent {
            return self.link_failed(shell, &error);
        }
        if matches!(self.stage, Stage::Lobby | Stage::Waiting) {
            self.show_live(shell);
        }
        self.poll_host_spectate(shell, now);
        // In a match: both builds while Tab (Select on a pad) is held, over the match and over its menu; the menu
        // opens on its first page.
        if matches!(self.stage, Stage::Match { .. }) {
            let held = shell.keys.tab || (shell.pad.held(&shell.bindings) | shell.touch.held()) & keys::SELECT != 0;
            let shown = shell.battle_has_keys() || (self.menu_open(shell) && shell.dialog.is_none());
            self.set_peek(shell, held && shown);
            if self.page != MatchPage::Menu && !shell.battle.as_ref().is_some_and(|b| b.menu_open()) {
                self.binding.stop(shell);
                self.page = MatchPage::Menu;
                shell.ui().global::<PlayView>().set_page(MatchPage::Menu);
            }
        }
    }
}

impl Play {
    /// The match's menu is open over this screen's battle.
    fn menu_open(&self, shell: &Shell) -> bool {
        matches!(self.stage, Stage::Match { .. }) && shell.battle.as_ref().is_some_and(|b| b.owner == ScreenId::Play && b.menu_open())
    }

    /// A control's problem is said (with the refusal's sound), or what it started shows.
    fn refuse_or_show(&mut self, shell: &mut Shell) {
        if self.problem.is_some() {
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
    }

    fn close_change(&mut self, shell: &mut Shell) {
        self.changing = false;
        self.change_search.clear();
        shell.nav.close("change.");
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_changing(false);
        view.set_change_search(Default::default());
        view.set_build(self.build().map(|b| b.row.clone()).unwrap_or_default());
        if matches!(self.stage, Stage::Waiting) && !shell.scale.handheld() {
            self.train(shell);
        }
    }

    /// The link's own error: before the other player came, the control that asked says it; after, it ends
    /// what the two were doing.
    fn link_failed(&mut self, shell: &mut Shell, error: &saito_rtc::Error) {
        let doing = match self.stage {
            Stage::Idle | Stage::Meeting => "reaching the other player",
            Stage::Waiting => "waiting for the other player",
            Stage::Lobby | Stage::RandomPrep | Stage::Loading { .. } => "in the lobby",
            Stage::Match { .. } => "in a match",
            Stage::Spectating => "spectating a match",
        };
        let detail = format!("{doing} ({})", self.session.as_ref().map(Session::describe).unwrap_or_default());
        let said = UserError::of_link(&detail, error);
        match self.stage {
            Stage::Idle | Stage::Meeting => self.not_met(shell, said),
            _ => self.ended(shell, Some(said)),
        }
    }
}

/// The match's own controls as `shell`'s bindings have them, for the match menu's footer (the user: "the menu footer
/// should show in-game controls"): moving, by the four directions' keys and the D-pad where the pad's are it; A and
/// B; L and R, one hint where the pad's are the shoulders (the footer draws them as a pair); the builds, Tab and the
/// pad's button bound to SELECT; the menu, Esc and the key bound to START, and the pad's.
fn match_keys(shell: &Shell, view: &PlayView) -> Vec<Hint> {
    let (keys, pad) = (&shell.bindings.keys, &shell.bindings.pad);
    let at = button_index;
    let one = |button: u16, text: &str| Hint { key: bind_cap(keys[at(button)]).into(), pad: pad_face(pad[at(button)]), text: text.into(), ..Default::default() };
    let ways = [keys::UP, keys::DOWN, keys::LEFT, keys::RIGHT];
    let caps: Vec<&str> = ways.iter().map(|&b| bind_cap(keys[at(b)])).collect();
    let moving = Hint {
        // (Single glyphs together, "↑↓←→"; longer names apart.)
        key: caps.join(if caps.iter().all(|c| c.chars().count() == 1) { "" } else { " " }).into(),
        pad: match ways.iter().all(|&b| pad_face(pad[at(b)]) == PadButton::Move) {
            true => PadButton::Move,
            false => PadButton::None,
        },
        text: view.get_move_word(),
        ..Default::default()
    };
    let mut out = vec![moving, one(keys::A, "A"), one(keys::B, "B")];
    let shoulders = [keys::L, keys::R].iter().all(|&b| pad_face(pad[at(b)]) == PadButton::Shoulders);
    match shoulders {
        true => out.push(Hint { key2: bind_cap(keys[at(keys::R)]).into(), text: "L R".into(), ..one(keys::L, "") }),
        false => out.extend([one(keys::L, "L"), one(keys::R, "R")]),
    }
    out.push(Hint { key: "Tab".into(), pad: pad_face(pad[at(keys::SELECT)]), text: view.get_show_builds_word(), ..Default::default() });
    out.push(Hint { key: "Esc".into(), key2: bind_cap(keys[at(keys::START)]).into(), pad: pad_face(pad[at(keys::START)]), text: view.get_menu_word() });
    out
}

impl Play {
    // ---- Spectator mode (host publisher, public directory, live watcher) ---------------------------------

    fn parse_spectate_visibility(value: Option<&str>) -> Visibility {
        match value {
            Some("off") => Visibility::Off,
            Some("code-only") => Visibility::CodeOnly,
            _ => Visibility::Public,
        }
    }

    fn remembered_spectate_visibility(shell: &Shell) -> Visibility {
        Self::parse_spectate_visibility(shell.settings.remembered.get(REMEMBERED_SPECTATE_VISIBILITY).map(String::as_str))
    }

    fn remembered_spectate_delay(shell: &Shell) -> u16 {
        shell
            .settings
            .remembered
            .get(REMEMBERED_SPECTATE_DELAY)
            .and_then(|s| s.parse::<u16>().ok())
            .filter(|d| DELAY_PRESETS.contains(d))
            .unwrap_or(0)
    }

    fn visibility_int(v: Visibility) -> i32 {
        match v {
            Visibility::Off => 0,
            Visibility::CodeOnly => 1,
            Visibility::Public => 2,
        }
    }

    fn start_host_spectate(&mut self, shell: &Shell) {
        if shell.still {
            return;
        }
        let Some(session) = &self.session else { return };
        if session.way != Way::Invite {
            return;
        }
        let Some(code) = session.code() else { return };
        let Some(server) = Play::net(shell).server else { return };
        let vis = Self::remembered_spectate_visibility(shell);
        let delay = Self::remembered_spectate_delay(shell);
        let peer = format!("host-{:016x}", saito_rtc::random_u64());
        self.host_spectate = Some(HostPublisher::start(&server, code, &peer, vis, delay));
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_spectate_visibility(Self::visibility_int(vis));
        view.set_spectate_delay(delay as i32);
        view.set_spectators(0);
    }

    fn cycle_host_spectate_visibility(&mut self, shell: &mut Shell) {
        let Some(host) = &mut self.host_spectate else { return };
        let next = match host.visibility() {
            Visibility::CodeOnly => Visibility::Public,
            Visibility::Public => Visibility::Off,
            Visibility::Off => Visibility::CodeOnly,
        };
        host.set_visibility(next);
        let key = match next {
            Visibility::Off => "off",
            Visibility::CodeOnly => "code-only",
            Visibility::Public => "public",
        };
        shell.settings.remembered.insert(REMEMBERED_SPECTATE_VISIBILITY.into(), key.into());
        shell.save_settings();
        shell.ui().global::<PlayView>().set_spectate_visibility(Self::visibility_int(next));
    }

    fn cycle_host_spectate_delay(&mut self, shell: &mut Shell) {
        let Some(host) = &mut self.host_spectate else { return };
        let cur = host.delay_secs();
        let pos = DELAY_PRESETS.iter().position(|&d| d == cur).unwrap_or(0);
        let next = DELAY_PRESETS[(pos + 1) % DELAY_PRESETS.len()];
        host.set_delay_secs(next);
        shell.settings.remembered.insert(REMEMBERED_SPECTATE_DELAY.into(), next.to_string());
        shell.save_settings();
        shell.ui().global::<PlayView>().set_spectate_delay(next as i32);
    }

    fn poll_host_spectate(&mut self, shell: &mut Shell, now: Instant) {
        let Some(host) = &mut self.host_spectate else { return };
        if let Some(b) = shell.battle.as_mut() {
            let mut round_starts = Vec::new();
            b.stage.player.take_spectate_round_starts(&mut round_starts);
            for rs in &round_starts {
                host.push_round_start(rs);
            }
        }
        let (game, content_hash) = match shell.ready() {
            Some((g, ready)) => (g, format!("{:016x}", ready.content().hash().0)),
            None => (shell.game().unwrap_or_default().to_string(), String::new()),
        };
        let stage = match self.stage {
            Stage::Match { .. } => RoomStage::Playing,
            Stage::Loading { .. } => RoomStage::Loading,
            _ => RoomStage::Lobby,
        };
        let score = if matches!(self.stage, Stage::Match { .. })
            && let Some(b) = shell.battle.as_ref()
        {
            let r = &b.stage.player.battle().round;
            [r.wins, r.losses]
        } else {
            [0, 0]
        };
        let p1 = shell.settings.name.clone();
        let p2 = if self.live.their_present { self.live.their_name.clone() } else { String::new() };
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let rules = match self.live.random_battle {
            Some(rank) => view.invoke_random_battle_word(rank.as_u8() as i32).to_string(),
            None => view.get_ruleset().to_string(),
        };
        let meta = RoomMeta {
            visibility: host.visibility(),
            delay_secs: host.delay_secs(),
            game,
            engine: saito_frontend::replay::ENGINE.to_string(),
            content_hash,
            rules,
            names: [p1, p2],
            stage,
            score,
        };
        host.poll(now, meta);
        let count = host.spectators() as i32;
        if view.get_spectators() != count {
            view.set_spectators(count);
        }
    }

    fn open_room_browser(&mut self, shell: &mut Shell) {
        let Some(server) = Play::net(shell).server else {
            self.problem = Some(UserError::ServerUnreachable);
            self.refuse_or_show(shell);
            return;
        };
        self.room_error.clear();
        self.spectate_dir.open(&server);
        shell.nav.open("rooms.", Key::new("rooms.code", 0));
        self.show_room_browser(shell);
    }

    fn close_room_browser(&mut self, shell: &mut Shell) {
        if !self.spectate_dir.is_open() {
            return;
        }
        // Cancel an in-flight code join started from the room list when dismissing the browser.
        self.pending_room_join = None;
        if self.pending_connect.as_ref().is_some_and(|(w, _)| matches!(w, Way::Code(_))) {
            self.pending_connect = None;
        }
        if matches!(self.stage, Stage::Meeting) && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_))) {
            self.session = None;
            self.drop_session(shell);
        }
        self.spectate_dir.close();
        self.room_error.clear();
        shell.nav.close("rooms.");
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_room_browser(false);
        view.set_room_error(Default::default());
        view.set_room_quiet(false);
    }

    fn join_from_rooms(&mut self, shell: &mut Shell, raw_code: &str, known_game: Option<&str>) {
        let code = code_typed(raw_code);
        self.code = code.clone();
        if code.is_empty() {
            self.room_error = shell.ui().global::<PlayView>().get_enter_room_code().into();
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        }
        // Ignore duplicate clicks while already joining the same room so a second
        // attempt doesn't race ahead of the first socket's `leave` and get RoomFull.
        if (matches!(self.stage, Stage::Meeting)
            && self.session.as_ref().is_some_and(|s| matches!(&s.way, Way::Code(c) if c == &code)))
            || self.pending_room_join.as_ref().is_some_and(|(_, c)| c == &code)
            || self.pending_connect.as_ref().is_some_and(|(w, _)| matches!(w, Way::Code(c) if c == &code))
        {
            return;
        }
        let target_game = resolve_room_game(known_game, &code, self.spectate_dir.rooms()).map(str::to_string);
        if let Some(game) = target_game.as_deref()
            && shell.game() != Some(game)
        {
            if !shell.games.playable().iter().any(|g| g == game) {
                self.room_error = UserError::OtherGame { game: Shell::game_name(game) }.line(&shell.ui());
                shell.sound.play(Cue::Refused);
                self.show_room_browser(shell);
                return;
            }
            // Auto-switch to the public room's generation before joining (`S-320`).
            self.pending_room_join = None;
            self.pending_connect = None;
            self.drop_session(shell);
            self.room_error.clear();
            self.notice.clear();
            shell.select_game(game);
            if shell.ready().is_some_and(|(g, _)| g == game) {
                self.read_builds(shell, game);
            } else {
                self.builds.clear();
                self.builds_of = None;
                self.builds_lang = None;
                self.pending_room_join = Some((game.to_string(), code));
                self.show(shell);
                return;
            }
        }
        self.pending_room_join = None;
        self.room_error.clear();
        if let Err(err) = self.connect(shell, Way::Code(code)) {
            self.room_error = err.line(&shell.ui());
            shell.sound.play(Cue::Refused);
        }
        self.show(shell);
    }

    fn show_room_browser(&self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        let open = self.spectate_dir.is_open();
        view.set_room_browser(open);
        if !open {
            return;
        }
        let meeting = (matches!(self.stage, Stage::Meeting)
            && self.session.as_ref().is_some_and(|s| matches!(s.way, Way::Code(_))))
            || self.pending_room_join.is_some()
            || self.pending_connect.as_ref().is_some_and(|(w, _)| matches!(w, Way::Code(_)));
        view.set_room_loading(self.spectate_dir.loading());
        view.set_room_filter_current(self.room_filter_current);
        view.set_room_code(code_shown(&self.code).into());
        view.set_room_error(if !self.room_error.is_empty() {
            self.room_error.as_str().into()
        } else if meeting {
            view.get_connecting()
        } else {
            Default::default()
        });
        view.set_room_quiet(self.room_error.is_empty() && meeting);
        let current = shell.game();
        let entries: Vec<RoomEntry> = visible_rooms(self.spectate_dir.rooms(), current, self.room_filter_current)
            .into_iter()
            .map(|r| {
                let p1 = if r.meta.names[0].is_empty() { "P1" } else { r.meta.names[0].as_str() };
                let p2 = if r.meta.names[1].is_empty() { "?" } else { r.meta.names[1].as_str() };
                let joinable = room_is_joinable(r);
                let stage = match r.meta.stage {
                    RoomStage::Lobby if joinable => 0,
                    RoomStage::Lobby => 1,
                    RoomStage::Loading => 2,
                    RoomStage::Playing => 3,
                };
                RoomEntry {
                    code: code_shown(&r.code).into(),
                    game: Shell::game_name(&r.meta.game).into(),
                    same_game: current.is_some_and(|g| g == r.meta.game),
                    host: p1.into(),
                    players: format!("{p1} vs {p2}").into(),
                    rules: r.meta.rules.as_str().into(),
                    stage,
                    joinable,
                    spectators: r.spectators as i32,
                    delay: r.meta.delay_secs as i32,
                }
            })
            .collect();
        view.set_room_entries(ModelRc::new(VecModel::from(entries)));
    }

    fn start_watching(&mut self, shell: &mut Shell, raw_code: &str, known_game: Option<&str>) {
        let code = code_typed(raw_code);
        self.code = code.clone();
        if code.is_empty() {
            self.room_error = shell.ui().global::<PlayView>().get_enter_room_code().into();
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        }
        let Some(server) = Play::net(shell).server else {
            self.room_error = UserError::ServerUnreachable.line(&shell.ui());
            shell.sound.play(Cue::Refused);
            self.show_room_browser(shell);
            return;
        };
        let peer = format!("watch-{:016x}", saito_rtc::random_u64());
        match WatchSession::connect(&server, &code, &peer) {
            Ok(watch) => {
                self.close_room_browser(shell);
                self.watch_view_cache = None;
                self.watch_inputs = shell.settings.remembered.get(REMEMBERED_WATCH_INPUTS).is_some_and(|v| v == "1");
                self.watch_held = [0, 0];
                let ui = shell.ui();
                let view = ui.global::<PlayView>();
                view.set_watch_inputs(self.watch_inputs);
                view.set_watch_held_top(0);
                view.set_watch_held_bottom(0);
                self.watch_return_game = shell.game().map(str::to_string);
                self.watching = Some(watch);
                self.stage = Stage::Spectating;
                shell.stay_awake = true;
                shell.set_spectating(true);
                if let Some(game) = known_game.filter(|g| !g.is_empty())
                    && shell.game() != Some(game)
                    && shell.games.playable().iter().any(|g| g == game)
                {
                    shell.select_game(game);
                }
                self.sync_watch_view(shell, Instant::now());
                self.show(shell);
            }
            Err(err) => {
                self.room_error = UserError::of_signaling("watching a room", &err).line(&shell.ui());
                shell.sound.play(Cue::Refused);
                self.show_room_browser(shell);
            }
        }
    }

    fn poll_watching(&mut self, shell: &mut Shell, now: Instant) {
        let Some(mut watch) = self.watching.take() else {
            self.stage = Stage::Idle;
            self.show(shell);
            return;
        };
        match watch.poll(shell, now) {
            WatchUpdate::Active => {
                self.watching = Some(watch);
                self.sync_watch_view(shell, now);
            }
            WatchUpdate::Closed(reason) => {
                let ui = shell.ui();
                let view = ui.global::<PlayView>();
                let notice: String = if reason == "disabled" {
                    view.get_watch_disabled().into()
                } else {
                    view.get_watch_room_closed().into()
                };
                self.stop_watching(shell, Some(notice));
            }
            WatchUpdate::Failed(err) => {
                let user_err = UserError::of_signaling("watching a room", &err);
                self.stop_watching(shell, None);
                self.problem = Some(user_err);
                self.show(shell);
            }
        }
    }

    fn sync_watch_view(&mut self, shell: &Shell, now: Instant) {
        self.sync_watch_inputs(shell);
        let Some(w) = &self.watching else { return };
        let lang = shell.i18n.code;
        let in_battle = w.in_battle();
        let live_state = w.live_state(now);
        let view_mode = if w.both() { 2 } else { w.view() as i32 };
        let problem = w.problem();
        let save_state = w.save_state();
        let unchanged = self.watch_view_cache.as_ref().is_some_and(|c| {
            c.lang == lang
                && c.code == w.code()
                && c.in_battle == in_battle
                && c.live_state == live_state
                && c.view == view_mode
                && c.problem.as_deref() == problem
                && c.save_state == save_state
                && match w.room() {
                    Some(room) => {
                        c.connected
                            && c.game == room.meta.game
                            && c.names == room.meta.names
                            && c.stage == room.meta.stage
                            && c.spectators == room.spectators
                            && c.delay_secs == room.meta.delay_secs
                    }
                    None => !c.connected,
                }
        });
        if unchanged {
            return;
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_watch_code(code_shown(w.code()).into());
        let cache = if let Some(room) = w.room() {
            let p1 = if room.meta.names[0].is_empty() { "P1" } else { &room.meta.names[0] };
            let p2 = if room.meta.names[1].is_empty() { "…" } else { &room.meta.names[1] };
            view.set_watch_game(room.meta.game.to_uppercase().into());
            view.set_watch_players(format!("{p1} vs {p2}").into());
            let stage_text = match room.meta.stage {
                RoomStage::Lobby => view.get_watch_stage_lobby(),
                RoomStage::Loading => view.get_watch_stage_loading(),
                RoomStage::Playing => view.get_watch_stage_playing(),
            };
            view.set_watch_stage(stage_text);
            view.set_watch_spectators(room.spectators as i32);
            view.set_watch_delay(room.meta.delay_secs as i32);
            WatchViewCache {
                lang,
                code: w.code().to_string(),
                connected: true,
                game: room.meta.game.clone(),
                names: room.meta.names.clone(),
                stage: room.meta.stage,
                spectators: room.spectators,
                delay_secs: room.meta.delay_secs,
                in_battle,
                live_state,
                view: view_mode,
                problem: problem.map(str::to_string),
                save_state,
            }
        } else {
            view.set_watch_game(Default::default());
            view.set_watch_players(Default::default());
            view.set_watch_stage(view.get_connecting());
            view.set_watch_spectators(0);
            view.set_watch_delay(0);
            WatchViewCache {
                lang,
                code: w.code().to_string(),
                connected: false,
                game: String::new(),
                names: [String::new(), String::new()],
                stage: RoomStage::Lobby,
                spectators: 0,
                delay_secs: 0,
                in_battle,
                live_state,
                view: view_mode,
                problem: problem.map(str::to_string),
                save_state,
            }
        };
        view.set_watch_in_battle(in_battle);
        view.set_watch_live_state(live_state);
        view.set_watch_view(view_mode);
        view.set_watch_problem(problem.unwrap_or_default().into());
        view.set_watch_save_state(save_state);
        self.watch_view_cache = Some(cache);
    }

    fn stop_watching(&mut self, shell: &mut Shell, notice: Option<String>) {
        self.close_watch_menu(shell);
        self.watch_view_cache = None;
        self.watch_held = [0, 0];
        if let Some(mut watch) = self.watching.take() {
            watch.close();
        }
        self.stage = Stage::Idle;
        shell.stay_awake = false;
        shell.set_spectating(false);
        if let Some(msg) = notice {
            self.notice = msg;
        }
        if let Some(prev) = self.watch_return_game.take()
            && shell.game() != Some(prev.as_str())
            && shell.games.ready(&prev).is_some()
        {
            shell.select_game(&prev);
        }
        let ui = shell.ui();
        let view = ui.global::<PlayView>();
        view.set_watch_in_battle(false);
        view.set_watch_live_state(0);
        view.set_watch_spectators(0);
        view.set_watch_held_top(0);
        view.set_watch_held_bottom(0);
        self.show(shell);
    }
}

/// Whether a public room is currently waiting for a second player to join.
pub(crate) fn room_is_joinable(room: &RoomSummary) -> bool {
    room.meta.stage == RoomStage::Lobby && room.meta.names[1].trim().is_empty()
}

/// Filters and sorts public rooms for the unified Room List browser:
/// waiting (same game) > waiting (other game) > playing > loading > full lobby,
/// then descending spectator count and ascending room code.
pub(crate) fn visible_rooms<'a>(rooms: &'a [RoomSummary], current_game: Option<&str>, only_current_game: bool) -> Vec<&'a RoomSummary> {
    let mut out: Vec<&RoomSummary> = rooms
        .iter()
        .filter(|r| saito_frontend::lobby::is_canary_version(&r.meta.engine) == crate::canary::IS_CANARY)
        .filter(|r| !only_current_game || current_game.is_none_or(|g| r.meta.game == g))
        .collect();
    out.sort_by(|a, b| {
        let rank = |r: &RoomSummary| match (r.meta.stage, room_is_joinable(r)) {
            (RoomStage::Lobby, true) => {
                if current_game.is_some_and(|g| g == r.meta.game) {
                    0
                } else {
                    1
                }
            }
            (RoomStage::Playing, _) => 2,
            (RoomStage::Loading, _) => 3,
            (RoomStage::Lobby, false) => 4,
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| b.spectators.cmp(&a.spectators))
            .then_with(|| a.code.cmp(&b.code))
    });
    out
}

/// Resolve the target game ID for a room join from an explicit room entry or by matching `code`
/// against the cached public room directory (`S-320`).
fn resolve_room_game<'a>(known_game: Option<&'a str>, code: &str, rooms: &'a [RoomSummary]) -> Option<&'a str> {
    known_game
        .filter(|g| !g.is_empty())
        .or_else(|| rooms.iter().find(|r| r.code == code).map(|r| r.meta.game.as_str()).filter(|g| !g.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A code is kept as its characters, in capitals, six at most, whatever it was typed with; and shown in
    /// threes.
    #[test]
    fn a_code_typed_in_any_case_with_spaces_or_hyphens() {
        assert_eq!(code_typed("k7m-2qx"), "K7M2QX");
        assert_eq!(code_typed(" k7m 2qx "), "K7M2QX");
        assert_eq!(code_typed("K7M2QXYZ"), "K7M2QX");
        assert_eq!(code_typed("k7"), "K7");
        assert_eq!((code_shown("K7M2QX"), code_shown("K7M2"), code_shown("K7M"), code_shown("")), ("K7M-2QX".to_string(), "K7M-2".to_string(), "K7M".to_string(), String::new()));
        // (What the link library takes: the same code.)
        assert_eq!(saito_signaling::normalize_code(&code_shown(&code_typed("k7m 2qx"))), Some("K7M2QX".to_string()));
    }

    /// JOIN's field takes an invite's code alone: whatever is typed is kept as a code's characters (capitals,
    /// at most six), so an address typed there is no address (the user: "the box with the combined code and
    /// address sucks"; addresses are the direct connection's dialog's).
    #[test]
    fn joins_field_takes_a_code_only() {
        assert_eq!(code_typed("k7m2qx"), "K7M2QX");
        assert_eq!(code_typed("K7M-2QX"), "K7M2QX");
        assert_eq!(code_typed(" k7m 2qx "), "K7M2QX");
        assert_eq!(code_typed("k7m2qxyz"), "K7M2QX");
        assert_eq!(code_shown(&code_typed("k7m2qx")), "K7M-2QX");
        // (An address typed there is cut to a code's characters, not joined as an address.)
        assert_eq!(code_typed("192.168.1.20:47474"), "192168");
        assert_eq!(code_typed("[::1]:47474"), "147474");
    }

    /// The direct connection's dialog's JOIN takes a host's address: a host or an IP with its port, an IPv6 one
    /// in brackets; anything else is refused as an address.
    #[test]
    fn directs_join_takes_an_address() {
        let address = |a: &str| Ok(a.to_string());
        assert_eq!(direct_address("192.168.1.20:47474"), address("192.168.1.20:47474"));
        assert_eq!(direct_address(" 127.0.0.1:7000 "), address("127.0.0.1:7000"));
        assert_eq!(direct_address("my-host.local:47474"), address("my-host.local:47474"));
        assert_eq!(direct_address("localhost:47474"), address("localhost:47474"));
        assert_eq!(direct_address("[::1]:47474"), address("[::1]:47474"));
        assert_eq!(direct_address("[fe80::1%en0]:9000"), address("[fe80::1%en0]:9000"));
        for bad in ["", "k7m2qx", "192.168.1.20", "192.168.1.20:", ":47474", "host:port", "host:0", "host:70000", "::1:47474", "[::1]", "[::1]47474", "[]:47474"] {
            assert_eq!(direct_address(bad), Err(UserError::BadAddress), "{bad:?}");
        }
        // (What the field keeps: no spaces, 80 characters at most.)
        assert_eq!(address_typed("192.168.1.20 :47474\n"), "192.168.1.20:47474");
        assert_eq!(address_typed(&"a".repeat(100)).len(), 80);
    }

    #[test]
    fn spectating_view_focuses_leave_control() {
        let mut play = Play::default();
        play.stage = Stage::Spectating;
        assert_eq!(play.part(), PlayPart::Spectate);
        assert_eq!(play.view(), ("play.spectate", "watch.leave"));
        assert!(!play.watch_menu);
    }

    #[test]
    fn spectating_settings_menu_stays_in_room() {
        let mut play = Play::default();
        play.stage = Stage::Spectating;
        play.watch_menu = true;
        play.watch_menu_direct = true;
        play.page = MatchPage::Settings;
        assert_eq!(play.part(), PlayPart::Spectate);
        assert_eq!(play.view(), ("play.spectate", "watch.leave"));
        assert!(matches!(play.stage, Stage::Spectating));
    }

    fn summary(code: &str, game: &str, p1: &str, p2: &str, stage: RoomStage, spectators: u32) -> RoomSummary {
        RoomSummary {
            code: code.into(),
            meta: RoomMeta {
                visibility: Visibility::Public,
                game: game.into(),
                names: [p1.into(), p2.into()],
                stage,
                ..Default::default()
            },
            spectators,
        }
    }

    #[test]
    fn room_is_joinable_checks_stage_and_open_slot() {
        assert!(room_is_joinable(&summary("ABC234", "exe6", "Lan", "", RoomStage::Lobby, 0)));
        assert!(room_is_joinable(&summary("ABC234", "exe6", "Lan", "  ", RoomStage::Lobby, 0)));
        assert!(!room_is_joinable(&summary("ABC234", "exe6", "Lan", "Chaud", RoomStage::Lobby, 0)));
        assert!(!room_is_joinable(&summary("ABC234", "exe6", "Lan", "", RoomStage::Loading, 0)));
        assert!(!room_is_joinable(&summary("ABC234", "exe6", "Lan", "Chaud", RoomStage::Playing, 3)));
    }

    #[test]
    fn visible_rooms_filters_and_prioritizes() {
        let rooms = vec![
            summary("FULL01", "exe6", "Lan", "Chaud", RoomStage::Lobby, 2),
            summary("PLAY01", "exe5", "Mega", "Proto", RoomStage::Playing, 1),
            summary("PLAY02", "exe6", "A", "B", RoomStage::Playing, 5),
            summary("WAIT05", "exe5", "Higsby", "", RoomStage::Lobby, 4),
            summary("WAIT06", "exe6", "Mayl", "", RoomStage::Lobby, 0),
            summary("LOAD01", "exe6", "Dex", "Yai", RoomStage::Loading, 3),
        ];

        let all_codes: Vec<&str> = visible_rooms(&rooms, Some("exe6"), false).into_iter().map(|r| r.code.as_str()).collect();
        assert_eq!(all_codes, ["WAIT06", "WAIT05", "PLAY02", "PLAY01", "LOAD01", "FULL01"]);

        let exe6_codes: Vec<&str> = visible_rooms(&rooms, Some("exe6"), true).into_iter().map(|r| r.code.as_str()).collect();
        assert_eq!(exe6_codes, ["WAIT06", "PLAY02", "LOAD01", "FULL01"]);
    }

    #[test]
    fn room_settings_default_to_lc_and_cycle_lc_gba_nds() {
        use saito_match::AbdMode;

        let exe4 = saito_match::testing::rulesets("exe4").first().clone();
        let exe5 = saito_match::testing::rulesets("exe5").first().clone();
        let exe6 = saito_match::testing::rulesets("exe6").first().clone();

        let s4 = settings("exe4", saito_match::TRIPLE_BATTLE, exe4);
        let s5 = settings("exe5", saito_match::TRIPLE_BATTLE, exe5);
        let s6 = settings("exe6", saito_match::TRIPLE_BATTLE, exe6);

        assert_eq!(s4.abd_mode, AbdMode::LegacyCollection);
        assert_eq!(s5.abd_mode, AbdMode::LegacyCollection);
        assert_eq!(s6.abd_mode, AbdMode::Original);

        // Battle room cycle order: LC -> GBA -> NDS (EXE5) / LC -> GBA (EXE4).
        let m5_1 = s5.abd_mode.next_for("exe5");
        let m5_2 = m5_1.next_for("exe5");
        let m5_3 = m5_2.next_for("exe5");
        assert_eq!([m5_1, m5_2, m5_3], [AbdMode::Original, AbdMode::DoubleTeamDs, AbdMode::LegacyCollection]);

        let m4_1 = s4.abd_mode.next_for("exe4");
        let m4_2 = m4_1.next_for("exe4");
        assert_eq!([m4_1, m4_2], [AbdMode::Original, AbdMode::LegacyCollection]);
    }

    #[test]
    fn host_room_visibility_defaults_to_public_and_preserves_saved_modes() {
        assert_eq!(Play::parse_spectate_visibility(None), Visibility::Public);
        assert_eq!(Play::parse_spectate_visibility(Some("public")), Visibility::Public);
        assert_eq!(Play::parse_spectate_visibility(Some("code-only")), Visibility::CodeOnly);
        assert_eq!(Play::parse_spectate_visibility(Some("off")), Visibility::Off);
    }

    /// Public room joins resolve the target game from either the clicked entry or a typed code in the directory (`S-320`).
    #[test]
    fn resolve_room_game_finds_cross_game_public_rooms() {
        let rooms = vec![
            summary("R6P6K6", "exe3", "Diiive", "", RoomStage::Lobby, 0),
            summary("ABC123", "exe6", "Lan", "", RoomStage::Lobby, 0),
        ];
        assert_eq!(resolve_room_game(Some("exe3"), "R6P6K6", &rooms), Some("exe3"));
        assert_eq!(resolve_room_game(None, "R6P6K6", &rooms), Some("exe3"));
        assert_eq!(resolve_room_game(Some(""), "ABC123", &rooms), Some("exe6"));
        assert_eq!(resolve_room_game(None, "ZZZ999", &rooms), None);
    }
}

