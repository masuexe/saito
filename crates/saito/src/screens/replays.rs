//! Replays (docs/design/app-ui.md §6; docs/app.md §16): the selected game's replays, newest first, with the
//! selected one beside them; the viewer; and the export.
//!
//! The list is read off the window's thread (`crate::replays`): the folder is listed again each time the screen
//! shows, each replay of the game is played out there for its score, and the selected one's still is made
//! there. A file that doesn't read, or a replay that isn't played here, is a row with its reason
//! ([`UserError`]'s sentence), never a failure of the list. No build's name is anywhere: a replay has none.
//!
//! The viewer is the library's `Viewer` ([`viewer::Watching`]): the shell makes it ready behind the two cards
//! and hands it over, and this screen shows its picture, plays its sound and has its transport. The export is the
//! viewer's export mode ([`export::Export`], docs/design/app-ui.md §2.96): the transport's bar has the range's two
//! handles, the transport the range's buttons, EXPORT and CANCEL, and a panel over it the export's options. EXPORT
//! VIDEO in the list opens the viewer in it.
//!
//! The picture fills the window, and the viewer's controls are over it while they are wanted ([`HUD_IDLE`]).
//! WATCH watches the one replay; the arrow beside it (a split button: `Shell::pick_split`) adds it to the play
//! queue ([`Queue`], docs/design/app-ui.md §2.91, §2.92), at its end or at its start, as does a right click on its
//! row. The Queue tab shows the queue, reorders it, takes entries out of it, clears it and watches it from its start
//! or from an entry. The queue is what is still to watch: while it plays its head is the replay watched, which
//! leaves it once played to its end or skipped. The viewer's transport then has the queue's button with the count
//! up next, which opens a small popup of them with the queue's next (skip; N) and Autoplay next (the settings
//! remember it: [`AUTOPLAY`]), which starts the next a moment after one ends ([`NEXT_AFTER`]), behind the two cards
//! as the first was (§2.90). A queue is the selected game's, kept while the app runs and never saved.
//!
//! The transport keeps few buttons (§2.94, §2.95): to the round's start, play or pause, the next round, and ⋯, whose
//! menu (`Shell::pick_marked`, [`viewer::MenuItem`]) has the side watched from, the builds, the input display, the
//! other side's picture (each also a key's), the playback speed (its own menu of the four; a badge by the buttons
//! says a speed other than 1×) and the export. The bar previews the battle under the pointer
//! ([`thumbnails::Thumbnails`]).

mod export;
#[cfg(gp_editor)]
mod gp;
mod indexing;
mod queue;
mod thumbnails;
mod viewer;

use crate::battle::{BattleEvent, BattleStart, Play, WasmWatch};
use crate::errors::UserError;
use crate::input::{Action, KeyPress};
use crate::nav::Key;
use crate::replays::{Entry, Found, Library, Look, Stamp, StillImage, WasmContext};
use crate::screens::{Screen, ScreenId};
use crate::shell::{Dialog, Shell, button};
use crate::sound::Cue;
use crate::stage::Surface;
use export::Export;
use queue::Queue;
use saito_battle::{BattleResult, Content};
use saito_frontend::player::time_of;
use saito_frontend::replay::{Compat, ENGINE, Info, MatchKind, Outcome, Refused};
use saito_render::vfont::TextRenderer;
use saito_ui::{BattleKind, ButtonKind, DialogButton, ReplayRow, ReplaysView, VersusCard};
use i_slint_backend_winit::winit::keyboard::KeyCode;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use crate::games::{Games, Ready};
use saito_battle::ContentHash;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;
use viewer::{MENU, MenuItem, Overlays, ReplayViewer, Watching};

/// The viewer's view: its focus is remembered apart from the list's.
const VIEWER: &str = "replays.viewer";

/// The most a search is.
const SEARCH_LENGTH: usize = 24;

/// How long the viewer's controls stay over a replay playing after the last thing the player did (a key, a pad's
/// button, the pointer moved): then they fade.
const HUD_IDLE: Duration = Duration::from_millis(2500);

/// How far Left and Right seek in the viewer, in seconds (Shift: one).
const SKIP: i32 = 5;

/// How long a replay of the queue stays at its end before the next starts, with Autoplay next on.
const NEXT_AFTER: Duration = Duration::from_secs(2);

/// The settings' key Autoplay next is remembered by (`Settings::remembered`): "off", else it is on.
const AUTOPLAY: &str = "replays.autoplay";

/// Whether the queue's next replay starts by itself at the end of one.
fn autoplay(shell: &Shell) -> bool {
    shell.settings.remembered.get(AUTOPLAY).is_none_or(|v| v != "off")
}

/// Autoplay next on or off, remembered.
fn set_autoplay(shell: &mut Shell, on: bool) {
    if on {
        shell.settings.remembered.remove(AUTOPLAY);
    } else {
        shell.settings.remembered.insert(AUTOPLAY.into(), "off".into());
    }
    shell.save_settings();
    shell.ui().global::<ReplaysView>().set_autoplay(on);
}

/// The list tabs: 0 local replays, 1 server recent replays feed, 2 play queue.
const TAB_REPLAYS: u8 = 0;
const TAB_RECENT: u8 = 1;
const TAB_QUEUE: u8 = 2;

/// What an async Recent Replays download should do once the `.saito` file lands in the cache.
#[derive(Clone)]
enum FeedDownloadGoal {
    Watch,
    Save(crate::replays::feed::FeedItem),
}

/// Completed async results for the Recent Replays feed.
#[derive(Default)]
struct FeedArrivals {
    list_seq: u64,
    list: Option<(u64, String, Result<Vec<crate::replays::feed::FeedItem>, String>)>,
    download_seq: u64,
    download: Option<(u64, String, String, FeedDownloadGoal, Result<PathBuf, String>)>,
}

impl FeedArrivals {
    fn deliver_list(&mut self, seq: u64, game: String, res: Result<Vec<crate::replays::feed::FeedItem>, String>) {
        if self.list_seq == seq {
            self.list = Some((seq, game, res));
        }
    }

    fn deliver_download(
        &mut self,
        seq: u64,
        game: String,
        id: String,
        goal: FeedDownloadGoal,
        res: Result<PathBuf, String>,
    ) {
        if self.download_seq == seq {
            self.download = Some((seq, game, id, goal, res));
        }
    }
}

/// Client state for the Recent Replays tab.
struct FeedState {
    items: Vec<crate::replays::feed::FeedItem>,
    model: Rc<VecModel<ReplayRow>>,
    chosen: usize,
    game: Option<String>,
    loading: bool,
    downloading: bool,
    status: String,
    saved_ids: HashSet<String>,
    arrivals: Rc<RefCell<FeedArrivals>>,
}

impl FeedState {
    fn next_list_seq(&mut self) -> u64 {
        let mut a = self.arrivals.borrow_mut();
        a.list_seq = a.list_seq.wrapping_add(1);
        a.list = None;
        a.list_seq
    }

    fn next_download_seq(&mut self) -> u64 {
        let mut a = self.arrivals.borrow_mut();
        a.download_seq = a.download_seq.wrapping_add(1);
        a.download = None;
        a.download_seq
    }

    fn cancel_download(&mut self) {
        self.next_download_seq();
        self.downloading = false;
    }

    fn clear_for_game_change(&mut self) {
        self.next_list_seq();
        self.next_download_seq();
        self.items.clear();
        self.chosen = 0;
        self.game = None;
        self.loading = false;
        self.downloading = false;
        self.status.clear();
    }

    fn take_list_arrival(
        &mut self,
        current_game: Option<&str>,
    ) -> Option<(String, Result<Vec<crate::replays::feed::FeedItem>, String>)> {
        let mut a = self.arrivals.borrow_mut();
        let (seq, game, res) = a.list.take()?;
        let valid = seq == a.list_seq
            && self.game.as_deref() == Some(game.as_str())
            && current_game == Some(game.as_str());
        valid.then_some((game, res))
    }

    fn take_download_arrival(
        &mut self,
        current_game: Option<&str>,
    ) -> Option<(String, FeedDownloadGoal, Result<PathBuf, String>)> {
        let mut a = self.arrivals.borrow_mut();
        let (seq, game, id, goal, res) = a.download.take()?;
        let valid = seq == a.download_seq && current_game == Some(game.as_str());
        valid.then_some((id, goal, res))
    }
}

impl Default for FeedState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            model: Rc::new(VecModel::default()),
            chosen: 0,
            game: None,
            loading: false,
            downloading: false,
            status: String::new(),
            saved_ids: HashSet::new(),
            arrivals: Rc::new(RefCell::new(FeedArrivals::default())),
        }
    }
}

/// The viewer's popup of what is up next in the queue: its scope (`Nav::open`), its rows, its width on a desktop,
/// the most rows it shows at once (more scroll), and the room over its rows (NEXT and Autoplay next, and the
/// heading).
const UP_NEXT: &str = "upnext.";
const UP_NEXT_ROW: &str = "upnext.row";
const UP_NEXT_WIDTH: f32 = 360.0;
const UP_NEXT_ROWS: usize = 5;
const UP_NEXT_ROOM: f32 = 96.0;

/// What a replay's menu (a right click on its row) does, and what a queue entry's does: each in its order, DELETE
/// and REMOVE last, set apart.
#[derive(Clone, Copy, PartialEq)]
enum MenuAction {
    Watch,
    AddToQueue,
    AddToStart,
    Export,
    ShowFile,
    Delete,
    WatchFromHere,
    MoveUp,
    MoveDown,
    Remove,
}

/// A length of time as minutes and seconds (`5:31`; with `padded`, `05:31`).
pub(super) fn clock(time: Duration, padded: bool) -> String {
    let seconds = time.as_secs();
    if padded { format!("{:02}:{:02}", seconds / 60, seconds % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

/// When a replay was played, in the player's own time: the day (`Oct 11`), the day with its year, the time of
/// day (`21:42`), and the day as a file's name says it (`2026-10-11`).
pub(super) struct Played {
    pub(super) day: String,
    pub(super) full: String,
    pub(super) time: String,
    file: String,
}

pub(super) fn played(view: &ReplaysView, when: u64) -> Played {
    use chrono::{Datelike, Timelike};
    let Some(at) = chrono::DateTime::from_timestamp(when as i64, 0).map(|t| t.with_timezone(&chrono::Local)) else {
        return Played { day: String::new(), full: String::new(), time: String::new(), file: String::new() };
    };
    Played {
        day: view.invoke_day(at.month0() as i32, at.day() as i32).into(),
        full: view.invoke_full_day(at.month0() as i32, at.day() as i32, at.year()).into(),
        time: format!("{:02}:{:02}", at.hour(), at.minute()),
        file: at.format("%Y-%m-%d").to_string(),
    }
}

/// Sanitize a player name embedded in replay metadata against the local blocklist,
/// preserving empty strings so callers can substitute a role label or leave blank.
fn replay_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        String::new()
    } else if crate::moderation::is_locally_blocked(trimmed) {
        crate::moderation::DEFAULT_PLAYER_NAME.to_string()
    } else {
        trimmed.to_string()
    }
}

fn name_or_role(view: &ReplaysView, raw: &str, side: u8) -> String {
    let shown = replay_display_name(raw);
    if shown.is_empty() {
        if side == 0 { view.get_p1().into() } else { view.get_p2().into() }
    } else {
        shown
    }
}

/// A side's player as shown: their name, or which player they were where the replay has none.
fn name(view: &ReplaysView, info: &Info, side: u8) -> String {
    name_or_role(view, &info.names[side.min(1) as usize], side)
}

/// How a set went for `side`: 1 won, 2 lost, 3 drawn, 0 not finished; and the rounds it won and lost.
fn score(outcome: &Outcome, side: u8) -> (i32, i32, i32) {
    let rounds = |of: u8| outcome.rounds.iter().filter(|w| **w == Some(of)).count() as i32;
    // (The set's result is side 0's.)
    let tone = match (outcome.result, side) {
        (Some(BattleResult::Won), 0) | (Some(BattleResult::Lost), 1) => 1,
        (Some(BattleResult::Lost), 0) | (Some(BattleResult::Won), 1) => 2,
        (Some(BattleResult::Drawn), _) => 3,
        _ => 0,
    };
    (tone, rounds(side), rounds(side ^ 1))
}

/// A file's name, as a replay that says nothing else of itself is shown by.
fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Concise summary of the room settings recorded in a replay's `SINF` and `SMTC` sections.
fn room_settings(shell: &Shell, view: &ReplaysView, game: &str, ready: &Ready, info: &Info, match_bytes: &[u8]) -> String {
    let Ok(m) = saito_match::binary::read_match(ready.content(), match_bytes) else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    if !info.ruleset.is_empty() {
        let label = match crate::rulesets::name_of_text(&info.ruleset) {
            Some(saito_match::ruleset::Name::Preset(id)) => {
                let graphics = ready.graphics(shell.i18n.code);
                let names = crate::games::Names::of(ready.content(), &graphics);
                names.text("rulesets", &format!("preset.{id}")).unwrap_or(id)
            }
            Some(saito_match::ruleset::Name::Own(own)) => own,
            _ => info.ruleset.clone(),
        };
        if !label.is_empty() {
            parts.push(label);
        }
    }
    let first_to = m.first_to();
    if first_to > 0 {
        parts.push(view.invoke_first_to_word(first_to as i32).into());
    }
    parts.push(view.invoke_custom_time_word(m.custom_screen_time.unwrap_or(0) as i32).into());
    if info.kind == MatchKind::Online {
        parts.push(view.invoke_open_setups_word(info.open_setups).into());
    }
    if let Some(rank) = m.random_battle {
        parts.push(view.invoke_random_battle_word(format!("Rank {}", rank.as_u8()).into()).into());
    }
    if saito_match::abd_mode::supported(game) {
        parts.push(view.invoke_abd_mode_word(m.abd_mode.as_u8() as i32).into());
        if let Some(cap) = m.abd_chip_cap {
            parts.push(view.invoke_abd_cap_word(cap as i32).into());
        }
    }
    if saito_match::cs_prob_fix::supported(game) {
        let count = if m.cs_prob_fix.is_recommended(game) {
            -1
        } else {
            m.cs_prob_fix.count(game) as i32
        };
        let total = saito_match::cs_prob_fix::effects(game).len() as i32;
        parts.push(view.invoke_cs_prob_word(count, total).into());
    }
    let caps = saito_match::capabilities::for_game(game);
    if caps.all_guard_toggle {
        parts.push(view.invoke_all_guard_word(m.all_guard_disabled).into());
    }
    if caps.dark_cut_in_fix {
        parts.push(view.invoke_dark_cut_in_word(m.dark_cut_in_fix).into());
    }
    if caps.elcpuls2_lc_toggle && m.elcpuls2_lc {
        parts.push(view.invoke_elcpuls2_word(m.elcpuls2_lc).into());
    }
    if caps.cut_in_toggle {
        parts.push(view.invoke_cut_in_word(m.cut_in_enabled).into());
    }
    if caps.prism_flash_toggle && m.prism_flash {
        parts.push(view.invoke_prism_flash_word(m.prism_flash).into());
    }
    if caps.balloon_999_toggle && m.balloon_999 {
        parts.push(view.invoke_balloon_999_word(m.balloon_999).into());
    }
    if caps.real_op_auto_charge_toggle && (m.real_op_auto_charge[0] || m.real_op_auto_charge[1]) {
        parts.push(view.invoke_real_op_auto_charge_players_word(m.real_op_auto_charge[0], m.real_op_auto_charge[1]).into());
    }
    if caps.dimming_counter_toggle {
        parts.push(view.invoke_dimming_counter_word(m.dimming_counter.as_u8() as i32).into());
    }
    if caps.stage_weight_class {
        parts.push(view.invoke_stage_weight_class_word(m.stage_weight_class.as_u8() as i32).into());
    }
    if caps.ds_sun_toggle && !m.sun_enabled {
        parts.push(view.invoke_sun_word(m.sun_enabled).into());
    }
    if caps.ds_shout_toggle && m.ds_shout_enabled {
        parts.push(view.invoke_ds_shout_word(m.ds_shout_max_only).into());
    }
    if m.tournament_intro != saito_battle::setup::TournamentIntroMode::Off {
        parts.push(view.invoke_tournament_intro_word(m.tournament_intro.as_u8() as i32).into());
    }
    if info.modern_players[0] || info.modern_players[1] {
        parts.push(view.invoke_modern_players_word(info.modern_players[0], info.modern_players[1]).into());
    }
    parts.join(" · ")
}

/// The selected replay's still: the frame (or WASM-rendered pixels) the thread made, shown in the screen's `Picture`.
#[derive(Default)]
struct Still {
    surface: Surface,
    /// The frame or pixels, and whose it is.
    frame: Option<(PathBuf, StillImage)>,
    /// The sharp text's text over it.
    text: Option<TextRenderer>,
    /// The replay whose still was asked for last.
    asked: Option<PathBuf>,
}

/// Where a replay of the selected game plays, by its content's hash (docs/design/content-deployment.md §5,
/// "Replays"): on the content the game plays; on a bundle of the store (a revision the game played before, or one
/// downloaded for a replay); on a bundle the game's index lists, to be downloaded; or on none the app has or knows
/// of.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plays {
    Here,
    Stored(PathBuf),
    Listed,
    Nowhere,
}

/// What came of the downloads and the indexes read again for the replays (on the window's loop), since the screen
/// last looked: that what the store or the indexes hold changed, the games whose index reread finished, and the
/// hashes that couldn't be had.
#[derive(Default)]
struct Arrivals {
    changed: bool,
    reread_done: HashSet<String>,
    failed: HashSet<u64>,
    kernel_arrived: bool,
    kernel_failed: HashSet<String>,
}

/// The other content the selected game's replays play on: where each hash's is, as found (kept until the store or
/// the indexes change: [`Arrivals`]); the hashes being downloaded and the games whose index was read again, once a
/// visit; the content asked for last (the selected replay's, made ready while it is selected); and the replay to
/// watch once that is ready.
#[derive(Default)]
struct Elsewhere {
    found: HashMap<(String, String, u64), Plays>,
    arrivals: Rc<RefCell<Arrivals>>,
    downloading: HashSet<u64>,
    reread: HashSet<String>,
    kernel_reread: bool,
    kernel_downloading: HashSet<String>,
    wanted: Option<(String, PathBuf)>,
    was_ready: bool,
    pending: Option<(PathBuf, Option<u8>, bool)>,
}

#[derive(Default)]
pub struct Replays {
    #[cfg(gp_editor)]
    gp: gp::GpReplays,
    library: Library,
    /// The other content replays play on.
    elsewhere: Elsewhere,
    /// The game as the replay being made ready plays it, where it isn't the game's own (other content of it).
    opening_ready: Option<Rc<Ready>>,
    /// The files listed, as places in the library's entries, in the list's order.
    rows: Vec<usize>,
    model: Rc<VecModel<ReplayRow>>,
    online_only: bool,
    search: String,
    /// The replay shown beside the list.
    selected: Option<PathBuf>,
    /// Why each file that isn't played isn't: found (and written to the log) once.
    reasons: HashMap<(PathBuf, Stamp), UserError>,
    /// The selected game's content's hash (computing it walks all of the content: it is kept), by the content it
    /// is of.
    hash: Option<(usize, u64)>,
    still: Still,
    watching: Option<Watching>,
    /// What was on over the last replay's picture (the input display, the other console's picture): the next
    /// one watched has them too, while the app runs. Off at first.
    overlays: Overlays,
    /// The replay being made ready to watch (the two cards show), and its two sides where its builds may be
    /// shown (the match's setups were open).
    opening: Option<PathBuf>,
    sides: Option<(Box<[saito_match::Side; 2]>, Option<saito_match::RandomRank>)>,
    /// The viewer's export mode, while it is in it; and that the replay being made ready opens in it (EXPORT VIDEO
    /// from the list).
    export: Option<Export>,
    export_due: bool,
    /// A phone: the selected replay's sheet is open.
    sheet: bool,
    /// `SAITO_REPLAY` was answered; its game was selected for it.
    started: bool,
    env_game_asked: bool,
    /// The app is kept awake for this screen (`Shell::stay_awake`): a replay plays, or a video is being made.
    awake: bool,
    /// Active list tab: `TAB_REPLAYS` (0), `TAB_RECENT` (1), or `TAB_QUEUE` (2).
    tab: u8,
    /// The game this screen was last shown for, used to drop stale state across rapid game switches.
    shown_game: Option<String>,
    /// State for the Recent Replays feed tab.
    feed: FeedState,
    /// Each game's play queue, while the app runs; the selected game's rows (each entry's: a missing one's says
    /// so), and the entry chosen in the Queue tab (and its path: the replay shown beside the queue).
    queues: HashMap<String, Queue>,
    queue_rows: Vec<ReplayRow>,
    queue_model: Rc<VecModel<ReplayRow>>,
    queue_chosen: usize,
    queue_path: Option<PathBuf>,
    /// The viewer plays the queue: it has the queue's next, its count and Autoplay next.
    queued: bool,
    /// The replay watched is still the queue's head: it hasn't been played to its end (when it leaves the queue).
    current: bool,
    /// The viewer's popup of what is up next is open.
    up_next: bool,
    /// The speed the queue's next replay starts at: the last one's.
    carry_speed: Option<i32>,
    /// Whether the viewer's controls are shown, as the view was last told; and when a replay began, which shows
    /// them as an input does.
    hud: Option<bool>,
    woke: Option<Instant>,
}

impl Replays {
    /// The replay shown beside the list: the one chosen, or in the Queue tab the entry chosen.
    fn shown_path(&self) -> Option<&PathBuf> {
        match self.tab {
            TAB_QUEUE => self.queue_path.as_ref(),
            TAB_REPLAYS => self.selected.as_ref(),
            _ => None,
        }
    }

    /// The entry of the replay shown beside the list (none for a queue entry whose file is gone).
    fn selected(&self) -> Option<&Entry> {
        let path = self.shown_path()?;
        self.library.entries.iter().find(|e| e.path == *path)
    }

    /// Whether each entry of the queue plays (its row says no reason it doesn't).
    fn plays(&self) -> Vec<bool> {
        self.queue_rows.iter().map(|r| r.reason.is_empty()).collect()
    }

    /// The selected game's queue, made where it has none.
    fn queue_mut(&mut self, shell: &Shell) -> Option<&mut Queue> {
        let game = shell.game()?.to_string();
        Some(self.queues.entry(game).or_default())
    }

    /// The selected game's queue, if it has one.
    fn queue(&self, shell: &Shell) -> Option<&Queue> {
        self.queues.get(shell.game()?)
    }

    /// `content`'s hash.
    fn hash(&mut self, content: &Arc<Content>) -> u64 {
        let of = Arc::as_ptr(content) as usize;
        match &self.hash {
            Some((was, hash)) if *was == of => *hash,
            _ => {
                let hash = content.hash().0;
                self.hash = Some((of, hash));
                hash
            }
        }
    }

    /// Where a replay of game `game` recorded on engine line `replay_line` made on content `made` plays, the game's
    /// own content being `here` (its hash). Searches `replay_line` first and falls back to other lines in the store
    /// and index. One the app has nowhere and its index as last read doesn't list has the index read again, once a
    /// visit.
    fn plays_on_line(&mut self, games: &Games, game: &str, replay_line: &str, here: u64, made: u64) -> Plays {
        if made == here {
            return Plays::Here;
        }
        let key = (game.to_string(), replay_line.to_string(), made);
        if let Some(found) = self.elsewhere.found.get(&key) {
            return match found {
                Plays::Stored(dir) if games.other_failed(dir) => Plays::Nowhere,
                found => found.clone(),
            };
        }
        let hash = ContentHash(made);
        let found = if self.elsewhere.arrivals.borrow().failed.contains(&made) {
            Plays::Nowhere
        } else if let Some(stored) = crate::contents::find_for_replay(game, replay_line, hash) {
            Plays::Stored(stored.dir)
        } else if crate::contents::published_for_replay(game, replay_line, hash).is_some() {
            Plays::Listed
        } else {
            self.reread(game);
            Plays::Nowhere
        };
        self.elsewhere.found.insert(key, found.clone());
        found
    }

    #[cfg(test)]
    fn plays_on(&mut self, games: &Games, game: &str, here: u64, made: u64) -> Plays {
        self.plays_on_line(games, game, crate::contents::line(), here, made)
    }

    /// Resolve where and under which compatibility mode a replay with `head` plays on game `game` (whose current
    /// content hash is `here`).
    ///
    /// - Exact content match (current content, stored bundle, or listed bundle across engine lines) plays strictly
    ///   (`Compat::Exact`) when simulation versions match (`same_sim`), or leniently (`Compat::Lenient`) otherwise.
    /// - Cross-line replays whose exact content bundle is unavailable anywhere fall back to current content in
    ///   `Compat::Lenient` mode once no catalog is configured or the index reread has completed.
    fn resolve_replay(&mut self, games: &Games, game: &str, here: u64, head: &saito_replay::Head) -> Option<(Plays, Compat)> {
        if head.game != game {
            return None;
        }
        let replay_line = saito_replay::line(&head.engine);
        let same_line = replay_line == saito_replay::line(ENGINE);
        let same_sim = saito_match::capabilities::same_sim(&head.engine, ENGINE, game);
        let plays = self.plays_on_line(games, game, replay_line, here, head.content);
        match plays {
            Plays::Here | Plays::Stored(_) | Plays::Listed => Some((plays, if same_sim { Compat::Exact } else { Compat::Lenient })),
            Plays::Nowhere => {
                if !same_line && (!crate::contents::has_catalog() || self.elsewhere.arrivals.borrow().reread_done.contains(game)) {
                    Some((Plays::Here, Compat::Lenient))
                } else {
                    None
                }
            }
        }
    }

    /// Read game `game`'s index again (once a visit), on the window's loop: it may list content its index as last
    /// read didn't.
    fn reread(&mut self, game: &str) {
        if !self.elsewhere.reread.insert(game.to_string()) {
            return;
        }
        if !crate::contents::has_catalog() {
            self.elsewhere.arrivals.borrow_mut().reread_done.insert(game.to_string());
            return;
        }
        let (arrivals, target) = (self.elsewhere.arrivals.clone(), game.to_string());
        let started = slint::spawn_local(async move {
            match crate::contents::fetch_catalog().await.and(Ok(())) {
                Ok(()) => match crate::contents::fetch_index(&target).await {
                    Ok(_) => {}
                    Err(why) => crate::errors::log(&format!("reading {target}'s index for a replay's content"), &why),
                },
                Err(why) => crate::errors::log(&format!("reading the catalog for {target}'s replays"), &why),
            }
            let mut arrivals = arrivals.borrow_mut();
            arrivals.reread_done.insert(target);
            arrivals.changed = true;
        });
        if let Err(why) = started {
            crate::errors::log("reading an index for a replay's content", &why);
            self.elsewhere.arrivals.borrow_mut().reread_done.insert(game.to_string());
        }
    }

    /// Download game `game`'s content that plays `made` (listed by its index for `replay_line` or another line), once,
    /// on the window's loop.
    fn download(&mut self, game: &str, replay_line: &str, made: u64) {
        if !self.elsewhere.downloading.insert(made) {
            return;
        }
        let (arrivals, game, replay_line) = (self.elsewhere.arrivals.clone(), game.to_string(), replay_line.to_string());
        let started = slint::spawn_local(async move {
            let doing = format!("downloading {game}'s content for a replay");
            match crate::contents::fetch_playing_for_replay(&game, &replay_line, ContentHash(made)).await {
                Ok(Some(_)) => arrivals.borrow_mut().changed = true,
                Ok(None) => {
                    crate::errors::log(&doing, &format_args!("no bundle plays {made:016x}"));
                    arrivals.borrow_mut().failed.insert(made);
                }
                Err(why) => {
                    crate::errors::log(&doing, &why);
                    arrivals.borrow_mut().failed.insert(made);
                }
            }
            arrivals.borrow_mut().changed = true;
        });
        if let Err(why) = started {
            crate::errors::log("downloading a replay's content", &why);
            self.elsewhere.arrivals.borrow_mut().failed.insert(made);
        }
    }

    /// The game as replay `entry` plays it, the content hash played on, and its compatibility mode: the game's own
    /// (`ready`, whose hash is `here`), or the historical content it was made on, once that is ready. None: it isn't
    /// ready yet, or doesn't play here.
    fn ready_for(&mut self, games: &Games, game: &str, ready: &Rc<Ready>, here: u64, entry: &Entry) -> Option<(Rc<Ready>, u64, Compat)> {
        let s = entry.read.as_ref().ok()?;
        let (plays, compat) = self.resolve_replay(games, game, here, &s.head)?;
        match plays {
            Plays::Here => Some((ready.clone(), here, compat)),
            Plays::Stored(dir) => games.other_ready(&dir).map(|other| (other, s.head.content, compat)),
            Plays::Listed | Plays::Nowhere => None,
        }
    }

    /// Return a [`WasmContext`] when a legacy replay has a different simulation version AND a matching
    /// historical WASM kernel is stored locally (or provided via `$SAITO_KERNELS`).
    fn wasm_context_for(&self, game: &str, head: &saito_replay::Head, content_dir: &Path) -> Option<WasmContext> {
        if !crate::kernels::supported() || saito_match::capabilities::same_sim(&head.engine, ENGINE, game) {
            return None;
        }
        let replay_line = saito_replay::line(&head.engine);
        let stored = crate::kernels::find(replay_line)?;
        Some(WasmContext {
            kernel: stored.path,
            game: game.to_string(),
            content_dir: content_dir.to_path_buf(),
            pool: crate::contents::pool(),
        })
    }

    /// Trigger remote discovery / download of a historical WASM simulation kernel for `replay_line` if needed.
    fn ask_for_kernel(&mut self, game: &str, engine: &str) {
        if !crate::kernels::supported() || saito_match::capabilities::same_sim(engine, ENGINE, game) {
            return;
        }
        let replay_line = saito_replay::line(engine);
        if crate::kernels::find(replay_line).is_some() || self.elsewhere.arrivals.borrow().kernel_failed.contains(replay_line) {
            return;
        }
        if crate::kernels::published(replay_line).is_some() {
            self.download_kernel(replay_line);
        } else if !self.elsewhere.kernel_reread && crate::kernels::has_index() {
            self.reread_kernels();
        }
    }

    fn reread_kernels(&mut self) {
        if std::mem::replace(&mut self.elsewhere.kernel_reread, true) {
            return;
        }
        let arrivals = self.elsewhere.arrivals.clone();
        let started = slint::spawn_local(async move {
            match crate::kernels::fetch_index().await {
                Ok(_) => arrivals.borrow_mut().changed = true,
                Err(why) => crate::errors::log("reading the historical simulation kernel index", &why),
            }
        });
        if let Err(why) = started {
            crate::errors::log("reading the historical simulation kernel index", &why);
        }
    }

    fn download_kernel(&mut self, replay_line: &str) {
        if !self.elsewhere.kernel_downloading.insert(replay_line.to_string()) {
            return;
        }
        let (arrivals, line) = (self.elsewhere.arrivals.clone(), replay_line.to_string());
        let started = slint::spawn_local(async move {
            let doing = format!("downloading historical replay kernel for v{line}");
            match crate::kernels::fetch_kernel(&line, |_| {}).await {
                Ok(Some(_)) => {
                    let mut a = arrivals.borrow_mut();
                    a.kernel_arrived = true;
                    a.changed = true;
                }
                Ok(None) => {
                    arrivals.borrow_mut().kernel_failed.insert(line);
                }
                Err(why) => {
                    crate::errors::log(&doing, &why);
                    arrivals.borrow_mut().kernel_failed.insert(line);
                }
            }
        });
        if let Err(why) = started {
            crate::errors::log("downloading a historical replay kernel", &why);
            self.elsewhere.arrivals.borrow_mut().kernel_failed.insert(replay_line.to_string());
        }
    }

    /// The content replay `entry` was made on is asked for while it is selected, where it isn't the game's own:
    /// downloaded (where its index lists it), then made ready ([`Replays::follow_elsewhere`]).
    fn ask_for_content(&mut self, games: &Games, game: &str, here: u64, entry: &Entry) {
        let Ok(s) = &entry.read else { return };
        self.ask_for_kernel(game, &s.head.engine);
        let Some((plays, _)) = self.resolve_replay(games, game, here, &s.head) else { return };
        match plays {
            Plays::Stored(dir) => {
                if self.elsewhere.wanted.as_ref().is_none_or(|(_, wanted)| *wanted != dir) {
                    self.elsewhere.was_ready = games.other_ready(&dir).is_some();
                }
                self.elsewhere.wanted = Some((game.to_string(), dir));
            }
            Plays::Listed => self.download(game, saito_replay::line(&s.head.engine), s.head.content),
            Plays::Here | Plays::Nowhere => {}
        }
    }

    /// Each frame: what the downloads and indexes read again brought (the list made again with it); the content
    /// asked for made ready a stretch at a time, and, once it is, the selected replay shown with it and the replay
    /// waiting to be watched watched.
    fn follow_elsewhere(&mut self, shell: &mut Shell, listing: bool) {
        let (changed, kernel_arrived) = {
            let mut a = self.elsewhere.arrivals.borrow_mut();
            (std::mem::take(&mut a.changed), std::mem::take(&mut a.kernel_arrived))
        };
        if kernel_arrived {
            self.library.clear_played();
            self.reasons.clear();
            self.still.frame = None;
            self.still.asked = None;
        }
        if changed {
            self.elsewhere.found.clear();
            self.reasons.retain(|_, why| *why != UserError::ReplayContentMissing);
            if listing {
                self.fill(shell);
            }
        }
        let Some((game, dir)) = self.elsewhere.wanted.clone() else { return };
        if shell.game() != Some(game.as_str()) {
            self.elsewhere.pending = None;
            self.elsewhere.wanted = None;
            self.elsewhere.was_ready = false;
            return;
        }
        let lang = shell.i18n.code;
        shell.games.want_other(&game, &dir, lang);
        let ready = shell.games.other_ready(&dir).is_some() || shell.games.other_failed(&dir);
        if ready && !self.elsewhere.was_ready {
            if listing {
                self.fill(shell);
            }
            if listing && let Some((path, side, export)) = self.elsewhere.pending.take() {
                self.watch(shell, &path, side, export);
            }
        }
        self.elsewhere.was_ready = ready;
    }

    /// Why `entry` isn't played on game `game`, whose content's hash is `here`, if it isn't, as far as is known.
    fn reason(&mut self, games: &Games, game: &str, entry: &Entry, here: u64) -> Option<UserError> {
        let key = (entry.path.clone(), entry.stamp);
        if let Some(known) = self.reasons.get(&key) {
            return Some(known.clone());
        }
        let doing = format!("listing {}", entry.path.display());
        let why = match &entry.read {
            Err(e) => UserError::of_replay_read(&doing, e),
            Ok(s) => {
                if s.head.game != game {
                    crate::errors::log(&doing, &format_args!("the replay is of {}, not {game}", s.head.game));
                    UserError::ReplayVersion
                } else {
                    // (Content not to be had now may be later: not kept.)
                    let Some((_, compat)) = self.resolve_replay(games, game, here, &s.head) else {
                        return Some(UserError::ReplayContentMissing);
                    };
                    match self.library.played(entry) {
                        Some(Err(refused)) => {
                            if compat == Compat::Lenient && matches!(refused, Refused::BadMatch(_)) {
                                crate::errors::log(&doing, refused);
                                UserError::ReplayVersion
                            } else {
                                UserError::of_refusal(&doing, refused)
                            }
                        }
                        // (In strict mode, one that plays another battle than it recorded was made by another build of this version;
                        // in lenient mode for older versions, divergence is surfaced as a notice without blocking playback.)
                        Some(Ok(Outcome { diverged: Some(differs), .. })) if compat == Compat::Exact => {
                            crate::errors::log(&doing, differs);
                            UserError::ReplayVersion
                        }
                        _ => return None,
                    }
                }
            }
        };
        self.reasons.insert(key, why.clone());
        Some(why)
    }

    /// A row of the list.
    fn row(&mut self, shell: &Shell, game: &str, entry: &Entry, here: u64) -> ReplayRow {
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let when = played(&view, entry.when);
        let mut row = ReplayRow { day: when.day.into(), time: when.time.into(), ..ReplayRow::default() };
        if let Some(why) = self.reason(&shell.games, game, entry, here) {
            row.reason = why.line(&ui).into();
            return row;
        }
        let Ok(s) = &entry.read else { return row };
        row.opponent = name(&view, &s.info, s.info.side ^ 1).into();
        row.length = clock(time_of(s.ticks as u64), false).into();
        if let Some(Ok(outcome)) = self.library.played(entry) {
            let (tone, won, lost) = score(outcome, s.info.side);
            row.tone = tone;
            row.escaped = outcome.escaped_side.is_some();
            row.score = if tone == 0 { format!("{won}–{lost}").into() } else { view.invoke_score(tone, won, lost) };
        }
        row
    }

    /// The list, from what the folder was last found to hold: the selected game's replays, filtered, with the
    /// selected one marked. Each is played out for its score, if it wasn't.
    fn fill(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let ready = shell.ready();
        view.set_listed(self.library.listed && ready.is_some());
        let entries = std::mem::take(&mut self.library.entries);
        self.rows.clear();
        let mut rows = Vec::new();
        if let Some((game, ready)) = &ready {
            let hash = self.hash(ready.content());
            // The game's replays: those whose head names it. (A file whose head doesn't read names no game: it is
            // listed with every one.)
            let of_game: Vec<usize> = (0..entries.len()).filter(|&i| entries[i].game.as_ref().is_none_or(|g| g == game)).collect();
            let kind = |i: usize| entries[i].read.as_ref().ok().map(|s| s.info.kind);
            let kinds = of_game.iter().any(|&i| kind(i) == Some(MatchKind::Online)) && of_game.iter().any(|&i| kind(i) == Some(MatchKind::Offline));
            self.online_only &= kinds;
            view.set_kinds(kinds);
            view.set_kind(self.online_only as i32);
            view.set_count(of_game.len() as i32);
            let needle = self.search.trim().to_lowercase();
            for i in of_game {
                let entry = &entries[i];
                let shown = match &entry.read {
                    Ok(s) => (!self.online_only || s.info.kind == MatchKind::Online) && (needle.is_empty() || name(&view, &s.info, s.info.side ^ 1).to_lowercase().contains(&needle)),
                    Err(_) => !self.online_only && needle.is_empty(),
                };
                if !shown {
                    continue;
                }
                if let Some((on, content_hash, compat)) = self.ready_for(&shell.games, game, ready, hash, entry) {
                    if let Ok(s) = &entry.read
                        && let Some(ctx) = self.wasm_context_for(game, &s.head, &on.loaded.game.dir)
                    {
                        self.library.play_wasm(entry, ctx, content_hash);
                    } else {
                        self.library.play_with(entry, on.content(), content_hash, compat);
                    }
                }
                rows.push(self.row(shell, game, entry, hash));
                self.rows.push(i);
            }
        } else {
            view.set_kinds(false);
            view.set_count(0);
        }
        self.library.entries = entries;
        self.model.set_vec(rows);
        view.set_rows(ModelRc::from(self.model.clone()));
        // The selected replay: the one it was, if it is still listed, else the first.
        let chosen = self.selected.as_ref().and_then(|path| self.rows.iter().position(|&i| self.library.entries[i].path == *path)).or((!self.rows.is_empty()).then_some(0));
        self.selected = chosen.map(|at| self.library.entries[self.rows[at]].path.clone());
        view.set_chosen(chosen.map_or(-1, |at| at as i32));
        // (The cursor stays on it, wherever its row went.)
        if let (Some(at), Some(focus)) = (chosen, shell.nav.focused())
            && focus.id == "list"
            && focus.index != at as i32
        {
            shell.nav.focus("list", at as i32);
        }
        self.fill_queue(shell);
        self.show_selected(shell);
    }

    /// The selected game's queue, from what the folder was last found to hold: a row for each entry (one whose
    /// file is gone says it is missing), the one chosen kept where it is. Each is played out for its score, if it
    /// wasn't.
    fn fill_queue(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let ready = shell.ready();
        let paths = self.queue(shell).map(|q| q.paths.clone()).unwrap_or_default();
        let mut rows = Vec::new();
        if let Some((game, ready)) = &ready {
            let hash = self.hash(ready.content());
            for path in &paths {
                match self.library.entries.iter().find(|e| e.path == *path).cloned() {
                    Some(entry) => {
                        if let Some((on, content_hash, compat)) = self.ready_for(&shell.games, game, ready, hash, &entry) {
                            if let Ok(s) = &entry.read
                                && let Some(ctx) = self.wasm_context_for(game, &s.head, &on.loaded.game.dir)
                            {
                                self.library.play_wasm(&entry, ctx, content_hash);
                            } else {
                                self.library.play_with(&entry, on.content(), content_hash, compat);
                            }
                        }
                        rows.push(self.row(shell, game, &entry, hash));
                    }
                    None => rows.push(ReplayRow { reason: view.invoke_missing(file_name(path).into()), ..ReplayRow::default() }),
                }
            }
        }
        self.queue_rows = rows.clone();
        self.queue_model.set_vec(rows);
        view.set_queue(ModelRc::from(self.queue_model.clone()));
        self.queue_chosen = self.queue_chosen.min(paths.len().saturating_sub(1));
        self.queue_path = paths.get(self.queue_chosen).cloned();
        view.set_queue_chosen(if paths.is_empty() { -1 } else { self.queue_chosen as i32 });
    }

    /// Switch between Replays (0), Recent (1), and Queue (2) tabs.
    fn set_tab(&mut self, shell: &mut Shell, tab: u8) {
        let tab = if tab == TAB_QUEUE && self.queue_rows.is_empty() { TAB_REPLAYS } else { tab.min(TAB_QUEUE) };
        if self.tab == tab {
            return;
        }
        self.close_sheet(shell);
        self.tab = tab;
        shell.ui().global::<ReplaysView>().set_tab(tab as i32);
        if tab == TAB_RECENT {
            let game = shell.game().map(str::to_string);
            if game.is_some() && self.feed.game != game {
                self.refresh_feed(shell);
            }
            self.fill_feed(shell);
            self.show_selected(shell);
            shell.nav.focus(if self.feed.items.is_empty() { "feed-refresh" } else { "feed" }, if self.feed.items.is_empty() { 0 } else { self.feed.chosen as i32 });
            return;
        }
        self.fill(shell);
        if tab == TAB_QUEUE {
            shell.nav.focus(if self.queue_rows.is_empty() { "tab" } else { "queue" }, if self.queue_rows.is_empty() { TAB_QUEUE as i32 } else { self.queue_chosen as i32 });
        } else {
            let at = self.selected.as_ref().and_then(|path| self.rows.iter().position(|&i| self.library.entries[i].path == *path)).unwrap_or(0);
            shell.nav.focus("list", at as i32);
        }
    }

    /// Fetch the Recent Replays list for the currently selected game from the signaling server.
    fn refresh_feed(&mut self, shell: &mut Shell) {
        let Some(game) = shell.game().map(str::to_string) else { return };
        let game_changed = self.feed.game.as_deref() != Some(game.as_str());
        if game_changed {
            self.feed.clear_for_game_change();
        }
        let seq = self.feed.next_list_seq();
        self.feed.game = Some(game.clone());
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            self.feed.loading = false;
            self.feed.status = "No signaling server configured.".into();
            self.fill_feed(shell);
            if self.tab == TAB_RECENT {
                self.show_selected(shell);
            }
            return;
        };
        self.feed.loading = true;
        self.feed.status.clear();
        self.fill_feed(shell);
        if game_changed && self.tab == TAB_RECENT {
            self.show_selected(shell);
        }
        let arrivals = self.feed.arrivals.clone();
        let started = slint::spawn_local(async move {
            let res = crate::replays::feed::fetch_list(&base, &game, 50).await;
            arrivals.borrow_mut().deliver_list(seq, game, res);
        });
        if let Err(why) = started {
            crate::errors::log("fetching recent replays", &why);
            self.feed.loading = false;
            self.feed.status = why.to_string();
            self.fill_feed(shell);
            if self.tab == TAB_RECENT {
                self.show_selected(shell);
            }
        }
    }

    /// Populate the Recent Replays list UI model from `self.feed.items`.
    fn fill_feed(&mut self, shell: &Shell) {
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let mut rows = Vec::with_capacity(self.feed.items.len());
        for item in &self.feed.items {
            let when = played(&view, item.played_at);
            let p1 = name_or_role(&view, &item.names[0], 0);
            let p2 = name_or_role(&view, &item.names[1], 1);
            let versus = view.invoke_versus(p1.into(), p2.into());
            let score_text = if item.score[0] > 0 || item.score[1] > 0 {
                format!("{}–{}", item.score[0], item.score[1])
            } else {
                String::new()
            };
            rows.push(ReplayRow {
                day: when.day.into(),
                time: when.time.into(),
                opponent: versus,
                score: score_text.into(),
                tone: 0,
                escaped: false,
                length: clock(time_of(item.ticks as u64), false).into(),
                reason: Default::default(),
            });
        }
        self.feed.model.set_vec(rows);
        view.set_feed(ModelRc::from(self.feed.model.clone()));
        self.feed.chosen = self.feed.chosen.min(self.feed.items.len().saturating_sub(1));
        view.set_feed_chosen(if self.feed.items.is_empty() { -1 } else { self.feed.chosen as i32 });
        view.set_feed_loading(self.feed.loading);
        view.set_feed_downloading(self.feed.downloading);
        view.set_feed_status(self.feed.status.as_str().into());
    }

    /// Download (or use cached) the selected Recent Replay, then watch or save it locally.
    fn start_feed_action(&mut self, shell: &mut Shell, goal: FeedDownloadGoal) {
        let Some(game) = shell.game().map(str::to_string) else { return };
        if self.feed.downloading || self.feed.game.as_deref() != Some(game.as_str()) {
            return;
        }
        let Some(item) = self.feed.items.get(self.feed.chosen).cloned() else { return };
        if !item.game.is_empty() && item.game != game {
            return;
        }
        let Some(base) = crate::replays::feed::server_http_base(&shell.settings.signaling_server) else {
            shell.sound.play(Cue::Refused);
            return;
        };
        let seq = self.feed.next_download_seq();
        self.feed.downloading = true;
        self.feed.status.clear();
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        view.set_feed_downloading(true);
        view.set_feed_status(Default::default());
        let id = item.id.clone();
        let arrivals = self.feed.arrivals.clone();
        let started = slint::spawn_local(async move {
            let res = crate::replays::feed::download_replay(&base, &id).await;
            arrivals.borrow_mut().deliver_download(seq, game, id, goal, res);
        });
        if let Err(why) = started {
            crate::errors::log("downloading recent replay", &why);
            self.feed.downloading = false;
            self.feed.status = why.to_string();
            view.set_feed_downloading(false);
            if self.tab == TAB_RECENT {
                self.show_selected(shell);
            }
        }
    }

    /// Poll completed async Recent Replays list / download requests.
    fn poll_feed(&mut self, shell: &mut Shell, shown: bool) {
        let current_game = shell.game().map(str::to_string);
        if let Some((game, res)) = self.feed.take_list_arrival(current_game.as_deref()) {
            self.feed.loading = false;
            match res {
                Ok(mut items) => {
                    filter_feed_items(&mut items, &game, crate::canary::IS_CANARY);
                    self.feed.items = items;
                    self.feed.status.clear();
                }
                Err(why) => {
                    crate::errors::log("fetching recent replays", &why);
                    self.feed.items.clear();
                    self.feed.status = why;
                }
            }
            self.fill_feed(shell);
            if self.tab == TAB_RECENT {
                self.show_selected(shell);
            }
        }
        if let Some((id, goal, res)) = self.feed.take_download_arrival(current_game.as_deref()) {
            self.feed.downloading = false;
            shell.ui().global::<ReplaysView>().set_feed_downloading(false);
            match res {
                Ok(path) => match goal {
                    FeedDownloadGoal::Watch => {
                        if !shown || self.watching.is_some() {
                            return;
                        }
                        self.close_sheet(shell);
                        self.queued = false;
                        self.watch(shell, &path, None, false);
                    }
                    FeedDownloadGoal::Save(item) => match crate::replays::feed::save_to_local(&path, &item) {
                        Ok(_) => {
                            self.feed.saved_ids.insert(id);
                            if shown {
                                shell.sound.play(Cue::Pick);
                            }
                            self.library.list(&crate::replays::folder());
                            if self.tab == TAB_RECENT {
                                self.show_selected(shell);
                            }
                        }
                        Err(why) => {
                            crate::errors::log("saving recent replay", &why);
                            self.feed.status = why;
                            if self.tab == TAB_RECENT {
                                self.show_selected(shell);
                            }
                        }
                    },
                },
                Err(why) => {
                    crate::errors::log("downloading recent replay", &why);
                    self.feed.status = why;
                    if shown {
                        shell.sound.play(Cue::Refused);
                    }
                    if self.tab == TAB_RECENT {
                        self.show_selected(shell);
                    }
                }
            }
        }
    }

    /// The selected replay, beside the list; its still is asked for.
    fn show_selected(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        if self.tab == TAB_RECENT {
            let Some(item) = self.feed.items.get(self.feed.chosen) else {
                view.set_selected(false);
                view.set_playable(false);
                view.set_still(false);
                view.set_settings(Default::default());
                view.set_notice(Default::default());
                view.set_notice_exact(false);
                view.set_feed_saved(false);
                return;
            };
            let when = played(&view, item.played_at);
            let p1 = name_or_role(&view, &item.names[0], 0);
            let p2 = name_or_role(&view, &item.names[1], 1);
            view.set_selected(true);
            view.set_playable(true);
            view.set_still(false);
            view.set_left_name(p1.into());
            view.set_right_name(p2.into());
            view.set_played(format!("{} · {}", when.full, when.time).into());
            let score_text = if item.score[0] > 0 || item.score[1] > 0 {
                format!("{}–{}", item.score[0], item.score[1])
            } else {
                String::new()
            };
            view.set_result(score_text.into());
            view.set_result_tone(0);
            view.set_length(clock(time_of(item.ticks as u64), false).into());
            view.set_settings(Default::default());
            view.set_reason(Default::default());
            let kb = (item.size.max(1024) as f64 / 1024.0).round() as u64;
            let notice = if !self.feed.status.is_empty() {
                self.feed.status.clone()
            } else {
                format!("{} · {kb} KB", item.engine)
            };
            view.set_notice(notice.into());
            view.set_notice_exact(self.feed.status.is_empty());
            view.set_feed_saved(self.feed.saved_ids.contains(&item.id));
            return;
        }
        let (Some(entry), Some((game, ready))) = (self.selected().cloned(), shell.ready()) else {
            // (A queue entry whose file is gone: its file's name, and that it is missing.)
            let missing = self.shown_path().filter(|_| self.tab == TAB_QUEUE).map(|p| file_name(p));
            view.set_selected(missing.is_some());
            view.set_playable(false);
            view.set_still(false);
            view.set_settings(Default::default());
            view.set_notice(Default::default());
            view.set_notice_exact(false);
            if let Some(file) = missing {
                for set in [ReplaysView::set_right_name, ReplaysView::set_played, ReplaysView::set_result, ReplaysView::set_length, ReplaysView::set_settings] {
                    set(&view, Default::default());
                }
                view.set_reason(view.invoke_missing(file.as_str().into()));
                view.set_left_name(file.into());
            }
            return;
        };
        let hash = self.hash(ready.content());
        let reason = self.reason(&shell.games, &game, &entry, hash);
        // (The content it was made on, where it isn't the game's own, is made ready while it is selected: it plays
        // once that is.)
        if reason.is_none() {
            self.ask_for_content(&shell.games, &game, hash, &entry);
        }
        let on = self.ready_for(&shell.games, &game, &ready, hash, &entry);
        let when = played(&view, entry.when);
        view.set_selected(true);
        view.set_playable(reason.is_none() && entry.read.is_ok() && on.is_some());
        view.set_played(format!("{} · {}", when.full, when.time).into());
        view.set_reason(reason.as_ref().map(|r| r.line(&ui)).unwrap_or_default().into());
        let wasm_ctx = match (&reason, &entry.read, &on) {
            (None, Ok(s), Some((on, _, _))) => self.wasm_context_for(&game, &s.head, &on.loaded.game.dir),
            _ => None,
        };
        let (notice, notice_exact) = match (&reason, &entry.read, &on, &wasm_ctx) {
            (None, Ok(s), _, Some(_)) => (view.invoke_legacy_kernel(s.head.engine.as_str().into()), true),
            (None, Ok(s), Some((_, _, Compat::Lenient)), None) => {
                let diverged = matches!(self.library.played(&entry), Some(Ok(Outcome { diverged: Some(_), .. })));
                let text = if diverged { view.invoke_legacy_diverged(s.head.engine.as_str().into()) } else { view.invoke_legacy_compat(s.head.engine.as_str().into()) };
                (text, false)
            }
            _ => (Default::default(), false),
        };
        view.set_notice(notice);
        view.set_notice_exact(notice_exact);
        let (mut result, mut tone, mut length) = (String::new(), 0, String::new());
        let (left, right) = match &entry.read {
            Ok(s) => {
                if reason.is_none() {
                    length = clock(time_of(s.ticks as u64), false);
                    if let Some(Ok(outcome)) = self.library.played(&entry) {
                        let (how, won, lost) = score(outcome, s.info.side);
                        tone = how;
                        result = if outcome.escaped_side.is_some() {
                            view.invoke_result_of_escaped(how, won, lost).into()
                        } else {
                            view.invoke_result_of(how, won, lost).into()
                        };
                    }
                }
                (name(&view, &s.info, s.info.side), name(&view, &s.info, s.info.side ^ 1))
            }
            // (Nothing is known of it but its file.)
            Err(_) => (entry.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), String::new()),
        };
        view.set_left_name(left.into());
        view.set_right_name(right.into());
        view.set_result(result.into());
        view.set_result_tone(tone);
        view.set_length(length.into());
        let settings = match (&reason, &entry.read, &on) {
            (None, Ok(s), Some((on, _, _))) => room_settings(shell, &view, &game, on, &s.info, &s.match_bytes),
            _ => String::new(),
        };
        view.set_settings(settings.into());
        // Its still: the one made, or asked for now. Until its own is there the box is empty: the still of the
        // replay selected before is another replay's picture, however short the wait.
        let made = self.still.frame.as_ref().is_some_and(|(path, _)| *path == entry.path);
        match (&entry.read, &on) {
            (Ok(s), Some((on, _, compat))) if reason.is_none() => {
                if !made && self.still.asked.as_ref() != Some(&entry.path) {
                    self.still.asked = Some(entry.path.clone());
                    let enhancements = shell.effective_enhancements();
                    if let Some(ctx) = wasm_ctx.clone()
                        && let Some(roms) = shell.games.roms_for(&ctx.game)
                    {
                        self.library.still_wasm(&entry, s.info.side, ctx, roms, shell.i18n.code.to_string(), enhancements);
                    } else {
                        let font = on.loaded.font_in(shell.i18n.code).filter(|_| enhancements.wants_font());
                        let background = crate::screens::play::stage::replay_first_background(&on, &s.info.presentation, &s.match_bytes);
                        let look = Look { graphics: on.graphics(shell.i18n.code), enhancements, font, background };
                        self.library.still_with(&entry, s.info.side, on.content(), look, *compat);
                    }
                }
                view.set_still(made);
            }
            _ => view.set_still(false),
        }
    }

    /// What the thread found since the last frame.
    fn take_found(&mut self, shell: &mut Shell, shown: bool) {
        let found = self.library.poll();
        if found.is_empty() {
            return;
        }
        let listing = shown && self.watching.is_none();
        let (mut refill, mut played) = (false, Vec::new());
        for found in found {
            match found {
                Found::Listed => refill = true,
                Found::Played(path) => played.push(path),
                Found::Still(path, frame) => {
                    if self.still.asked.as_ref() == Some(&path) {
                        self.still.asked = None;
                    }
                    if self.shown_path() == Some(&path) {
                        self.still.frame = frame.map(|f| (path, f));
                        self.still.surface.stale = true;
                        if listing {
                            shell.ui().global::<ReplaysView>().set_still(self.still.frame.is_some());
                        }
                    }
                }
            }
        }
        if refill && listing {
            self.fill(shell);
        } else if listing {
            for path in &played {
                self.fill_row(shell, path);
            }
            // (The queue's rows of those played out too, and the panel if it shows one of them.)
            if played.iter().any(|path| self.queue(shell).is_some_and(|q| q.paths.contains(path))) {
                self.fill_queue(shell);
                if self.tab == TAB_QUEUE {
                    self.show_selected(shell);
                }
            }
        }
    }

    /// The row of the replay at `path` again (it was played out), and the panel beside the list if it is the
    /// selected one.
    fn fill_row(&mut self, shell: &mut Shell, path: &Path) {
        let Some((game, ready)) = shell.ready() else { return };
        let Some(at) = self.rows.iter().position(|&i| self.library.entries[i].path == *path) else { return };
        let entry = self.library.entries[self.rows[at]].clone();
        let hash = self.hash(ready.content());
        let row = self.row(shell, &game, &entry, hash);
        self.model.set_row_data(at, row);
        if self.tab == TAB_REPLAYS && self.selected.as_deref() == Some(path) {
            self.show_selected(shell);
        }
    }

    /// Watch the replay at `path` from `side`'s console (none: its recorder's): the two cards while it is made
    /// ready, then the viewer (`BattleEvent::Watching`); with `export`, in its export mode, paused at its start.
    fn watch(&mut self, shell: &mut Shell, path: &Path, side: Option<u8>, export: bool) {
        self.export_due = export;
        let Some((game, ready)) = shell.ready() else { return };
        let doing = format!("opening {}", path.display());
        let replay = match crate::replays::read(path) {
            Ok(replay) => replay,
            Err(why) => return shell.fail(UserError::of_replay_read(&doing, &why)),
        };
        // What it plays on: the game's own content, else the historical content it was made on, once that is ready
        // (it is asked for, and watched as soon as it is).
        let here = self.hash(ready.content());
        let Some((plays, compat)) = self.resolve_replay(&shell.games, &game, here, &replay.head) else {
            return shell.fail(if replay.head.game != game {
                UserError::ReplayOtherGame { game: crate::shell::Shell::game_name(&replay.head.game) }
            } else {
                UserError::ReplayContentMissing
            });
        };
        let (ready, other) = match plays {
            Plays::Here => (ready, None),
            Plays::Stored(dir) => match shell.games.other_ready(&dir) {
                Some(other) => (other.clone(), Some(other)),
                None => {
                    self.elsewhere.wanted = Some((game.clone(), dir));
                    self.elsewhere.was_ready = false;
                    self.elsewhere.pending = Some((path.to_path_buf(), side, export));
                    return;
                }
            },
            Plays::Listed => {
                self.download(&game, saito_replay::line(&replay.head.engine), replay.head.content);
                self.elsewhere.pending = Some((path.to_path_buf(), side, export));
                return;
            }
            Plays::Nowhere => return shell.fail(UserError::ReplayContentMissing),
        };
        // Prefer a sandboxed historical WASM kernel when available for cross-version replays.
        if let Some(ctx) = self.wasm_context_for(&game, &replay.head, &ready.loaded.game.dir)
            && let Some(roms) = shell.games.roms_for(&ctx.game)
            && let Ok(replay_bytes) = saito_files::read(path)
        {
            let side = side.unwrap_or(replay.info.side).min(1);
            self.sides = replay.info.open_setups.then(|| saito_match::binary::read_match(ready.content(), &replay.match_bytes).ok()).flatten().map(|m| (Box::new(m.sides), m.random_battle));
            let ui = shell.ui();
            let view = ui.global::<ReplaysView>();
            let card = |of: u8| VersusCard { role: if of == 0 { view.get_p1() } else { view.get_p2() }, name: replay_display_name(&replay.info.names[of as usize]).into(), ..VersusCard::default() };
            let cards = [card(side), card(side ^ 1)];
            self.close_sheet(shell);
            self.opening = Some(path.to_path_buf());
            self.opening_ready = other;
            let lang = shell.i18n.code.to_string();
            let enhancements = shell.effective_enhancements();
            shell.start_wasm_replay(
                ScreenId::Replays,
                cards,
                WasmWatch { ctx, roms, replay_bytes, view: Some(side), lang, enhancements },
            );
            return;
        }
        // (Its set is started to be checked: an engine that stops there is a failure, not a crash.)
        let set = match saito_frontend::session::in_engine(|| saito_frontend::replay::set_of_compat(ready.content(), &replay, compat)) {
            Ok(Ok(set)) => set,
            Ok(Err(refused)) => {
                if compat == Compat::Lenient && matches!(refused, Refused::BadMatch(_)) {
                    crate::errors::log(&doing, &refused);
                    return shell.fail(UserError::ReplayVersion);
                }
                return shell.fail(UserError::of_refusal(&doing, &refused));
            }
            Err(panic) => {
                crate::errors::log(&doing, &format_args!("the engine stopped starting its set: {}", saito_frontend::session::panic_message(panic.as_ref())));
                return shell.fail(UserError::Other);
            }
        };
        let side = side.unwrap_or(replay.info.side).min(1);
        // (The sides of a match whose setups weren't open aren't kept at all.)
        self.sides = replay.info.open_setups.then(|| saito_match::binary::read_match(ready.content(), &replay.match_bytes).ok()).flatten().map(|m| (Box::new(m.sides), m.random_battle));
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        // (The console shown has its side at the left. A card says who played, and nothing of what they
        // brought.)
        let card = |of: u8| VersusCard { role: if of == 0 { view.get_p1() } else { view.get_p2() }, name: replay_display_name(&replay.info.names[of as usize]).into(), ..VersusCard::default() };
        let cards = [card(side), card(side ^ 1)];
        self.close_sheet(shell);
        self.opening = Some(path.to_path_buf());
        self.opening_ready = other.clone();
        let presentation = crate::screens::play::stage::replay_presentation(&shell.games, &ready, &replay);
        let player_names = [replay_display_name(&replay.info.names[0]), replay_display_name(&replay.info.names[1])];
        shell.start_battle(BattleStart {
            owner: ScreenId::Replays,
            kind: BattleKind::Replay,
            game,
            ready: other,
            set,
            play: Play::Watch(Box::new(replay), Some(side), compat),
            viewer: side,
            recorder: None,
            cards: Some(cards),
            full: false,
            music: crate::battle::BattleMusic::Background,
            gate: None,
            presentation,
            abd_log: None,
            modern_preset: None,
            player_names,
        });
    }

    /// Leave the viewer for the list.
    fn stop_watching(&mut self, shell: &mut Shell) {
        let Some(w) = self.watching.take() else { return };
        let played = w.path().to_path_buf();
        if let Some(e) = self.export.take() {
            e.close(shell);
        }
        self.close_up_next(shell);
        self.overlays = w.overlays();
        shell.set_watching_replay(false);
        shell.lock_game(false);
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        view.set_watching(false);
        view.set_builds_shown(false);
        view.set_viewer_notice(Default::default());
        view.set_viewer_diverged(false);
        view.set_viewer_exact_kernel(false);
        shell.nav.enter(ScreenId::Replays.name(), self.main());
        // (The replay played is the one selected, the cursor on its row, where it is listed: the user, "when exiting
        // a replay, it should highlight the replay that was played instead of moving the cursor to the start". The
        // Queue tab keeps its own.)
        if self.tab == TAB_REPLAYS {
            self.selected = Some(played);
        }
        self.still.surface.refresh();
        self.fill(shell);
        if self.tab == TAB_REPLAYS
            && let Some(at) = self.selected.as_ref().and_then(|path| self.rows.iter().position(|&i| self.library.entries[i].path == *path))
        {
            shell.nav.focus("list", at as i32);
        } else if self.tab == TAB_RECENT && !self.feed.items.is_empty() {
            shell.nav.focus("feed", self.feed.chosen as i32);
        }
    }

    /// Watch the queue from its entry `from` on: the first of them that plays (none: refused), the ones before it
    /// passed and out of the queue. The queue's rows are as the list last made them.
    fn watch_queue(&mut self, shell: &mut Shell, from: usize) {
        let plays = self.plays();
        let Some(path) = self.queue_mut(shell).and_then(|q| q.start(from, &plays)) else { return shell.sound.play(Cue::Refused) };
        self.queue_chosen = 0;
        self.fill_queue(shell);
        self.queued = true;
        self.current = true;
        self.watch(shell, &path, None, false);
    }

    /// While the queue plays: its entry `from` (counted from its head, the replay watched while it is still there)
    /// on, the first that plays, the ones before it out of the queue (the replay watched among them: it is done);
    /// none that plays: refused. The replay watched is left (its speed and what is on over its picture go on to the
    /// next), and the next is made ready behind the two cards. Back while they show goes to the list.
    fn play_from(&mut self, shell: &mut Shell, from: usize) {
        let plays = self.plays();
        let queued = self.queued;
        let Some(path) = self.queue_mut(shell).filter(|_| queued).and_then(|q| q.start(from, &plays)) else { return shell.sound.play(Cue::Refused) };
        self.close_up_next(shell);
        self.carry_speed = self.watching.as_ref().map(Watching::speed);
        if let Some(e) = self.export.take() {
            e.close(shell);
        }
        self.queue_chosen = 0;
        self.current = true;
        self.stop_watching(shell);
        self.watch(shell, &path, None, false);
    }

    /// The queue's next (the replay watched skipped, if it is still the head): refused where none plays after it,
    /// or where the queue isn't playing.
    fn next_in_queue(&mut self, shell: &mut Shell) {
        self.play_from(shell, self.current as usize);
    }

    /// The replay watched was played to its end: it leaves the queue (once).
    fn played_out(&mut self, shell: &mut Shell) {
        if !std::mem::take(&mut self.current) {
            return;
        }
        if let Some(queue) = self.queue_mut(shell) {
            queue.done();
        }
        self.fill_queue(shell);
        self.show_queue(shell);
    }

    /// The queue, in the viewer, while it plays: the entries up next (after the replay watched while it is the
    /// head), whether one of them plays, and Autoplay next.
    fn show_queue(&mut self, shell: &mut Shell) {
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let skip = self.current as usize;
        let rows = if self.queued { self.queue_rows.get(skip..).unwrap_or_default().to_vec() } else { Vec::new() };
        view.set_queued(self.queued);
        view.set_has_next(self.queued && Queue::first_from(skip, &self.plays()).is_some());
        view.set_up_next(ModelRc::new(VecModel::from(rows)));
        view.set_autoplay(autoplay(shell));
        self.hud = None;
    }

    /// Open the popup of what is up next by the queue's button, or close it (the button again).
    fn toggle_up_next(&mut self, shell: &mut Shell) {
        if self.up_next {
            return self.close_up_next(shell);
        }
        if !self.queued {
            return shell.sound.play(Cue::Refused);
        }
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let count = view.get_up_next().row_count();
        // (Above the button where there is room, else under it; at its right edge on a desktop, across a phone.)
        // (In the room the screens have, as the list is laid out in it.)
        let room = shell.room();
        let (by, window) = (shell.rect_of(&Key::new("up-next", 0)).within(&room), slint::LogicalSize::new(room.w, room.h));
        let width = if shell.scale.phone { window.width - 32.0 } else { UP_NEXT_WIDTH };
        // (A phone held sideways is short: as many rows as there is room for over the button.)
        let most = if shell.scale.sideways { (((by.y - 14.0 - UP_NEXT_ROOM - 8.0) / 44.0).floor().max(1.0) as usize).min(UP_NEXT_ROWS) } else { UP_NEXT_ROWS };
        let rows = count.clamp(1, most);
        let height = UP_NEXT_ROOM + rows as f32 * 44.0 + 8.0;
        let y = if by.y - 6.0 - height >= 8.0 { by.y - 6.0 - height } else { by.bottom() + 6.0 };
        let x = if shell.scale.phone { 16.0 } else { (by.right() - width).clamp(8.0, (window.width - width - 8.0).max(8.0)) };
        view.set_up_next_x(x);
        view.set_up_next_y(y);
        view.set_up_next_width(width);
        view.set_up_next_rows(rows as i32);
        view.set_up_next_open(true);
        self.up_next = true;
        // (On its first row; with none, on NEXT, or where no replay plays after this one, on Autoplay next.)
        let first = if count > 0 {
            UP_NEXT_ROW
        } else if view.get_has_next() {
            "upnext.next"
        } else {
            "upnext.autoplay"
        };
        shell.nav.open(UP_NEXT, Key::new(first, 0));
    }

    fn close_up_next(&mut self, shell: &mut Shell) {
        if std::mem::take(&mut self.up_next) {
            shell.nav.close(UP_NEXT);
            shell.ui().global::<ReplaysView>().set_up_next_open(false);
        }
    }

    /// The selected replay added to the queue: at its end, or (`first`) at its start, what plays next. Its
    /// opponent's name flies from `from` (its row, or the button pressed) to the Queue tab.
    fn enqueue(&mut self, shell: &mut Shell, first: bool, from: (&str, i32)) {
        let Some(path) = self.selected.clone().filter(|_| self.tab == TAB_REPLAYS && self.playable(shell)) else { return shell.sound.play(Cue::Refused) };
        let Some(queue) = self.queue_mut(shell) else { return };
        if first {
            queue.add_first(&path);
        } else {
            queue.add(&path);
        }
        self.fill_queue(shell);
        let row = self.rows.iter().position(|&i| self.library.entries[i].path == path).and_then(|at| self.model.row_data(at));
        let text = row.map(|r| r.opponent.to_string()).filter(|o| !o.is_empty()).unwrap_or_else(|| file_name(&path));
        shell.sound.play(Cue::Pick);
        shell.fly(from, ("tab", TAB_QUEUE as i32), slint::Image::default(), &text);
    }

    /// The Queue tab's chosen entry moved up (`by` -1) or down (refused at an end); the cursor goes with it where it
    /// was on the queue.
    fn move_entry(&mut self, shell: &mut Shell, by: i32) {
        let chosen = self.queue_chosen;
        match self.queue_mut(shell).and_then(|q| q.shift(chosen, by)) {
            Some(to) => {
                self.queue_chosen = to;
                self.fill_queue(shell);
                self.show_selected(shell);
                if shell.nav.focused().is_some_and(|k| k.id == "queue") {
                    shell.nav.focus("queue", to as i32);
                }
            }
            None => shell.sound.play(Cue::Refused),
        }
    }

    /// The Queue tab's chosen entry taken out: the one after it takes its place.
    fn remove_entry(&mut self, shell: &mut Shell) {
        let chosen = self.queue_chosen;
        let Some(queue) = self.queue_mut(shell).filter(|q| chosen < q.paths.len()) else { return shell.sound.play(Cue::Refused) };
        queue.remove(chosen);
        let empty = queue.paths.is_empty();
        self.fill_queue(shell);
        self.show_selected(shell);
        if empty {
            self.close_sheet(shell);
            self.set_tab(shell, TAB_REPLAYS);
        } else if shell.nav.focused().is_some_and(|k| k.id == "queue") {
            shell.nav.focus("queue", self.queue_chosen as i32);
        }
    }

    /// Ask whether to clear the queue: once, Cancel focused.
    fn ask_clear(&mut self, shell: &mut Shell) {
        let count = self.queue(shell).map_or(0, |q| q.paths.len());
        if count == 0 {
            return shell.sound.play(Cue::Refused);
        }
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        shell.ask(Dialog {
            tag: "clear",
            title: view.get_clear_title().into(),
            message: view.invoke_replay_count(count as i32).into(),
            buttons: vec![button(&view.get_cancel(), ButtonKind::Normal), DialogButton { text: view.get_clear(), kind: ButtonKind::Normal, danger: true }],
            focus: 0,
            cancel: 0,
        });
    }

    /// What the menu of the replay shown beside the list offers (a right click on its row): a replay's (WATCH, ADD
    /// TO QUEUE, PLAY NEXT, EXPORT VIDEO where it plays; SHOW FILE, DELETE), or a queue entry's (WATCH
    /// FROM HERE where it plays; MOVE UP, MOVE DOWN, REMOVE).
    fn menu_actions(&self, shell: &Shell) -> Vec<MenuAction> {
        use MenuAction::*;
        let plays = shell.ui().global::<ReplaysView>().get_playable();
        match (self.tab, plays) {
            (TAB_REPLAYS, true) => vec![Watch, AddToQueue, AddToStart, Export, ShowFile, Delete],
            (TAB_REPLAYS, false) => vec![ShowFile, Delete],
            (TAB_QUEUE, true) => vec![WatchFromHere, MoveUp, MoveDown, Remove],
            (TAB_QUEUE, false) => vec![MoveUp, MoveDown, Remove],
            _ => Vec::new(),
        }
    }

    /// The menu of the replay shown beside the list, by the row a right click was on (`at`): its choice is heard as
    /// `replay-menu`'s.
    fn open_menu(&mut self, shell: &mut Shell, at: &Key) {
        if self.shown_path().is_none() {
            return shell.sound.play(Cue::Refused);
        }
        let actions = self.menu_actions(shell);
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let words = actions
            .iter()
            .map(|a| match a {
                MenuAction::Watch => view.get_watch_word(),
                MenuAction::AddToQueue => view.get_add_word(),
                MenuAction::AddToStart => view.get_start_word(),
                MenuAction::Export => view.get_export_word(),
                MenuAction::ShowFile => view.get_file_word(),
                MenuAction::Delete => view.get_delete(),
                MenuAction::WatchFromHere => view.get_from_here_word(),
                MenuAction::MoveUp => view.get_up_word(),
                MenuAction::MoveDown => view.get_down_word(),
                MenuAction::Remove => view.get_remove_word(),
            })
            .map(|w| w.to_string())
            .collect();
        let apart = actions.iter().position(|a| matches!(a, MenuAction::Delete | MenuAction::Remove));
        shell.pick_menu("replay-menu", 0, at, words, apart);
    }

    /// WATCH's arrow (a phone's sheet's, `sheet`): the other ways to watch the selected replay, under the two.
    fn open_watch_menu(&mut self, shell: &mut Shell, sheet: bool) {
        if !self.playable(shell) || self.tab != TAB_REPLAYS {
            return shell.sound.play(Cue::Refused);
        }
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let words = vec![view.get_add_word().to_string(), view.get_start_word().to_string()];
        let (watch, arrow) = if sheet { ("sheet.watch", "sheet.watch-more") } else { ("watch", "watch-more") };
        shell.pick_split("watch-more", sheet as i32, [&Key::new(watch, 0), &Key::new(arrow, 0)], words);
    }

    /// A choice of the menu, by its place in it (a name flies from the row it was opened on).
    fn menu_chosen(&mut self, shell: &mut Shell, choice: i32) {
        let from = match (self.tab, self.selected.as_ref()) {
            (TAB_REPLAYS, Some(path)) => self.rows.iter().position(|&i| self.library.entries[i].path == *path).map_or(("watch", 0), |at| ("list", at as i32)),
            _ => ("watch", 0),
        };
        match usize::try_from(choice).ok().and_then(|at| self.menu_actions(shell).get(at).copied()) {
            Some(MenuAction::Watch) => self.act(shell, "watch"),
            Some(MenuAction::AddToQueue) => self.enqueue(shell, false, from),
            Some(MenuAction::AddToStart) => self.enqueue(shell, true, from),
            Some(MenuAction::Export) => self.act(shell, "export"),
            Some(MenuAction::ShowFile) => self.act(shell, "file"),
            Some(MenuAction::Delete) => self.act(shell, "delete"),
            Some(MenuAction::WatchFromHere) => self.watch_queue(shell, self.queue_chosen),
            Some(MenuAction::MoveUp) => self.move_entry(shell, -1),
            Some(MenuAction::MoveDown) => self.move_entry(shell, 1),
            Some(MenuAction::Remove) => self.remove_entry(shell),
            None => {}
        }
    }

    /// A frame of the viewer: its controls shown or hidden, and the queue's next started where it is due.
    ///
    /// The controls show while the player has done anything in the last [`HUD_IDLE`] (or the replay has just
    /// begun), while the replay doesn't play (paused, at its end, held by a drag), while a setting is taken,
    /// while the builds, the export, the ⋯ menu or the popup of what is up next are open, and always on a phone; the pointer
    /// resting on the transport holds them too (the UI's own). Hidden, the cursor goes with them.
    ///
    /// A replay of the queue played to its end leaves the queue at once; with Autoplay next on, the next that plays
    /// starts [`NEXT_AFTER`] later.
    fn follow_viewer(&mut self, shell: &mut Shell, now: Instant) {
        let Some(w) = &self.watching else { return };
        let lately = [shell.last_input, self.woke].into_iter().flatten().any(|at| now.saturating_duration_since(at) < HUD_IDLE);
        let open = w.builds_shown() || self.export.is_some() || self.up_next || shell.picker_open();
        let shown = shell.scale.phone || lately || !w.playing() || shell.nav.grabbed() || open;
        if self.hud != Some(shown) {
            self.hud = Some(shown);
            shell.ui().global::<ReplaysView>().set_hud(shown);
        }
        let ended = w.ended_for(now);
        let held = open || shell.dialog.is_some();
        if !self.queued || ended.is_none() {
            return;
        }
        self.played_out(shell);
        if ended.is_some_and(|t| t >= NEXT_AFTER) && autoplay(shell) && !held && Queue::first_from(0, &self.plays()).is_some() {
            self.play_from(shell, 0);
        }
    }

    /// The viewer into its export mode (docs/design/app-ui.md §2.96): the range the whole match, its options over the
    /// transport, its controls the keys' (`Export::open`). The replay goes on as it was (the builds are put away: the
    /// options are where they end).
    fn enter_export(&mut self, shell: &mut Shell) {
        let Some(w) = &mut self.watching else { return };
        if self.export.is_some() {
            return;
        }
        let Some(entry) = self.library.entries.iter().find(|e| e.path.as_path() == w.path()) else { return shell.sound.play(Cue::Refused) };
        let Ok(summary) = &entry.read else { return shell.sound.play(Cue::Refused) };
        w.hide_builds(shell);
        let (path, side) = (w.path().to_path_buf(), w.side());
        self.export = Some(Export::open(shell, &path, summary, side, w.both(), w.ready_of_replay(), w.compat(), w.wasm_context()));
        self.sync_export_preview(shell);
        self.hud = None;
    }

    /// Out of the export mode (an export under way is stopped).
    fn leave_export(&mut self, shell: &mut Shell) {
        if let Some(e) = self.export.take() {
            e.close(shell);
        }
        if let Some(w) = &mut self.watching {
            w.clear_export_preview(shell);
        }
    }

    /// Sync the live replay viewer preview with the export panel's layout (`Sides`) and BGM mute options (`S-321`).
    fn sync_export_preview(&mut self, shell: &mut Shell) {
        if let (Some(w), Some(e)) = (&mut self.watching, &self.export) {
            w.set_export_preview(shell, e.sides(), e.mute_bgm());
        }
    }

    /// The transport's ⋯ menu (its button, M, the pad's START).
    fn open_more(&mut self, shell: &mut Shell) {
        let Some(w) = &self.watching else { return };
        let rows = w.menu(&shell.ui().global::<ReplaysView>(), self.export.is_some());
        shell.pick_marked("more", 0, &Key::new("more", 0), rows);
    }

    /// The export's range's start (or its `end`) set where the viewer is: SET START HERE, SET END HERE, the brackets
    /// and the shoulders in the export mode.
    fn set_here(&mut self, shell: &mut Shell, end: bool) {
        self.export_with_viewer(shell, if end { "end-here" } else { "start-here" }, 0, None);
    }

    /// The export mode's handles, buttons and settings that the viewer has a part in (their names after `export.`):
    /// each handle (`index` 0 the start, 1 the end) dragged (`choice` of 10,000 of the replay; `held` false: let go
    /// there), Enter on one going to it, the range's start or end set where the viewer is, the side shown. True: it
    /// was one of them.
    fn export_with_viewer(&mut self, shell: &mut Shell, what: &str, index: i32, place: Option<(i32, bool)>) -> bool {
        let (Some(w), Some(e)) = (&mut self.watching, &mut self.export) else { return false };
        let end = index == 1;
        match (what, place) {
            ("handle", Some((part, held))) => {
                let tick = (w.length() as u64 * part.clamp(0, 10_000) as u64 / 10_000) as u32;
                // (The picture follows the handle, in steps while it is held, exactly where it is let go.)
                let to = e.drag(shell, end, tick).unwrap_or(e.handle(end));
                w.pause();
                w.drag_to(to, !held);
            }
            ("handle", None) => w.go_to(e.handle(end)),
            ("start-here" | "end-here", _) => {
                if !e.here(shell, what == "end-here", w.shown()) {
                    shell.sound.play(Cue::Refused);
                }
            }
            ("view", Some((side, _))) => {
                w.set_view(shell, side);
                e.set_side(shell, w.side());
            }
            _ => return false,
        }
        true
    }

    fn close_sheet(&mut self, shell: &mut Shell) {
        if std::mem::take(&mut self.sheet) {
            shell.nav.close("sheet.");
            shell.ui().global::<ReplaysView>().set_detail(false);
        }
    }

    /// Ask whether to delete the selected replay: once, Cancel focused.
    fn ask_delete(&mut self, shell: &mut Shell) {
        let Some(entry) = self.selected().cloned() else { return };
        let ui = shell.ui();
        let view = ui.global::<ReplaysView>();
        let when = played(&view, entry.when);
        let who = match &entry.read {
            Ok(s) => view.invoke_versus(name(&view, &s.info, s.info.side).into(), name(&view, &s.info, s.info.side ^ 1).into()).to_string(),
            Err(_) => entry.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        };
        shell.ask(Dialog {
            tag: "delete",
            title: view.get_delete_title().into(),
            message: format!("{who} · {} · {}", when.full, when.time),
            buttons: vec![button(&view.get_cancel(), ButtonKind::Normal), DialogButton { text: view.get_delete(), kind: ButtonKind::Normal, danger: true }],
            focus: 0,
            cancel: 0,
        });
    }

    /// The actions of the panel beside the list, or of a phone's sheet: the replay's, or the queue entry's.
    fn act(&mut self, shell: &mut Shell, what: &str) {
        match what {
            "feed-watch" => return self.start_feed_action(shell, FeedDownloadGoal::Watch),
            "feed-save" => {
                if let Some(item) = self.feed.items.get(self.feed.chosen).cloned() {
                    self.start_feed_action(shell, FeedDownloadGoal::Save(item));
                }
                return;
            }
            "watch-from" => return self.watch_queue(shell, self.queue_chosen),
            "move-up" => return self.move_entry(shell, -1),
            "move-down" => return self.move_entry(shell, 1),
            "remove" => return self.remove_entry(shell),
            _ => {}
        }
        let Some(path) = self.selected.clone().filter(|_| self.tab == TAB_REPLAYS) else { return };
        match what {
            // (WATCH watches the one replay: the queue is made ahead of time.)
            "watch" => {
                self.queued = false;
                self.watch(shell, &path, None, false);
            }
            // (The viewer, in its export mode, paused at the start.)
            "export" if self.playable(shell) => {
                self.queued = false;
                self.watch(shell, &path, None, true);
            }
            "export" => shell.sound.play(Cue::Refused),
            "file" => saito_dialogs::show_file(&path),
            "delete" => self.ask_delete(shell),
            "watch-more" => self.open_watch_menu(shell, self.sheet),
            _ => {}
        }
    }

    /// Whether the replay shown beside the list plays here.
    fn playable(&self, shell: &Shell) -> bool {
        self.shown_path().is_some() && shell.ui().global::<ReplaysView>().get_playable()
    }

    /// `SAITO_REPLAY=<file>`: straight into watching it, once its game is ready (`SAITO_REPLAY_SPEED`: at
    /// that speed, `half`, `1`, `2` or `4`).
    fn answer_env(&mut self, shell: &mut Shell) {
        let Some(path) = std::env::var_os("SAITO_REPLAY").map(PathBuf::from) else { return self.started = true };
        let game = match crate::replays::read(&path) {
            Ok(replay) => replay.head.game,
            Err(why) => {
                crate::errors::log(&format!("opening {}", path.display()), &why);
                return self.started = true;
            }
        };
        if shell.game() != Some(game.as_str()) {
            // (Its game is selected once: one that can't be played here, the shell says why and selects another.)
            if std::mem::replace(&mut self.env_game_asked, true) {
                crate::errors::log(&format!("opening {}", path.display()), &format_args!("its game, {game}, can't be played here"));
                return self.started = true;
            }
            shell.select_game(&game);
        } else if shell.ready().is_some() {
            self.started = true;
            shell.go(ScreenId::Replays);
            self.queued = false;
            self.watch(shell, &path, None, false);
        }
    }
}

impl Screen for Replays {
    fn can_swipe_game(&self) -> bool {
        self.watching.is_none()
            && self.opening.is_none()
            && self.export.is_none()
            && !self.sheet
            && !self.up_next
            && !self.feed.downloading
            && self.elsewhere.pending.is_none()
    }

    /// The video's file, made as the export's EXPORT asked (in the browser, in the page's storage till it is whole).
    fn chosen(&mut self, shell: &mut Shell, purpose: &str, _paths: &[std::path::PathBuf]) {
        if purpose == export::VIDEO_FILE
            && let Some(export) = self.export.as_mut()
        {
            export.chosen_file(shell);
        }
    }

    fn main(&self) -> &'static str {
        "list"
    }

    fn show(&mut self, shell: &mut Shell) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.show(shell);
            return;
        }
        // The game or the language may have changed under it: the stills are drawn anew.
        self.still.frame = None;
        self.still.asked = None;
        self.still.text = shell.ready().and_then(|(_, ready)| ready.loaded.font_in(shell.i18n.code).filter(|_| shell.settings.enhancements().wants_font())).map(TextRenderer::new);
        if let Some(w) = &mut self.watching {
            // (The viewer's keys are its own, `claim`'s: it shows no cursor but over its export mode and what opens
            // over it.)
            shell.nav.enter(VIEWER, "seek");
            shell.nav.bare();
            shell.lock_game(true);
            // (Opened in its export mode, from the list: paused at its start.)
            let export = std::mem::take(&mut self.export_due);
            if export {
                w.pause();
            }
            w.show(shell);
            if export {
                self.enter_export(shell);
            } else if let Some(e) = &mut self.export {
                e.show(shell);
            }
            self.show_queue(shell);
            return;
        }
        shell.ui().global::<ReplaysView>().set_watching(false);
        shell.ui().global::<ReplaysView>().set_tab(self.tab as i32);
        shell.ui().global::<ReplaysView>().set_search(self.search.as_str().into());
        if !shell.scale.phone {
            self.close_sheet(shell);
        }
        let game = shell.game().map(str::to_string);
        if self.shown_game != game {
            self.shown_game = game.clone();
            self.elsewhere.pending = None;
            self.elsewhere.wanted = None;
            self.elsewhere.was_ready = false;
            self.close_sheet(shell);
            if self.feed.game != game {
                self.feed.clear_for_game_change();
                self.fill_feed(shell);
            }
        }
        // The folder, listed again: a match just recorded is there. (What playing out gave is kept between runs.)
        self.library.cache.get_or_insert_with(crate::replays::cache_file);
        self.library.list(&crate::replays::folder());
        if self.tab == TAB_RECENT {
            if game.is_some() && self.feed.game != game {
                self.refresh_feed(shell);
            }
            self.fill_feed(shell);
        }
        self.fill(shell);
        if self.tab == TAB_QUEUE && self.queue_rows.is_empty() {
            self.tab = TAB_REPLAYS;
            shell.ui().global::<ReplaysView>().set_tab(TAB_REPLAYS as i32);
            self.show_selected(shell);
        }
    }

    fn hide(&mut self, shell: &mut Shell) {
        #[cfg(gp_editor)]
        if self.gp.is_watching() || shell.gp_section() {
            self.gp.hide(shell);
        }
        if let Some(e) = self.export.take() {
            e.close(shell);
        }
        self.close_sheet(shell);
        self.close_up_next(shell);
        self.elsewhere.pending = None;
        self.elsewhere.wanted = None;
        self.elsewhere.was_ready = false;
        self.feed.cancel_download();
        shell.ui().global::<ReplaysView>().set_feed_downloading(false);
        if let Some(w) = self.watching.take() {
            self.overlays = w.overlays();
            shell.ui().global::<ReplaysView>().set_watching(false);
            shell.set_watching_replay(false);
        }
        self.opening = None;
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.activate(shell, id, index);
            return;
        }
        if let Some(what) = id.strip_prefix("export.") {
            // (View: the viewer's side, which the export follows.)
            let other = self.watching.as_ref().map_or(0, |w| w.side() as i32 ^ 1);
            if self.export_with_viewer(shell, what, index, (what == "view").then_some((other, false))) {
                return;
            }
            if let Some(e) = &mut self.export {
                if e.activate(shell, what) {
                    self.leave_export(shell);
                } else {
                    self.sync_export_preview(shell);
                }
            }
            return;
        }
        if self.watching.is_some() {
            match id {
                "up-next" => return self.toggle_up_next(shell),
                "upnext.close" => return self.close_up_next(shell),
                "upnext.next" => return self.next_in_queue(shell),
                "upnext.autoplay" => return set_autoplay(shell, !autoplay(shell)),
                "more" => return self.open_more(shell),
                // (A row up next: its replay, the ones before it passed; one that is missing is refused.)
                UP_NEXT_ROW => {
                    let at = index.max(0) as usize + self.current as usize;
                    return if self.plays().get(at) == Some(&true) { self.play_from(shell, at) } else { shell.sound.play(Cue::Refused) };
                }
                _ => {}
            }
        }
        if let Some(w) = &mut self.watching {
            match id {
                "seek" | "play" => w.toggle(),
                "round-start" => w.round(-1),
                "next-round" => w.round(1),
                "builds.sheet" => w.toggle_builds(shell),
                _ => {}
            }
            return;
        }
        if id == "sheet.close" {
            self.close_sheet(shell);
            return;
        }
        // Ignore activations against a stale list in the single-frame window right after switching games.
        if self.shown_game.as_deref() != shell.game() {
            return;
        }
        match id {
            "kind" => {
                self.online_only = !self.online_only;
                self.fill(shell);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "list");
            }
            "list" => {
                self.selected = self.rows.get(index.max(0) as usize).map(|&i| self.library.entries[i].path.clone());
                self.fill(shell);
                if shell.scale.phone {
                    // (A phone: the replay's sheet, from which it is watched.)
                    if self.selected.is_some() && !self.sheet {
                        self.sheet = true;
                        shell.ui().global::<ReplaysView>().set_detail(true);
                        shell.nav.open("sheet.", crate::nav::Key::new("sheet.watch", 0));
                    }
                } else if shell.nav.pointing() {
                    // (A click chooses the replay; WATCH, Enter or the pad's A starts it.)
                } else if self.playable(shell) {
                    self.act(shell, "watch");
                } else {
                    shell.sound.play(Cue::Refused);
                }
            }
            "tab" => self.set_tab(shell, index.clamp(0, TAB_QUEUE as i32) as u8),
            "feed-refresh" => self.refresh_feed(shell),
            "feed" => {
                self.feed.chosen = index.max(0) as usize;
                self.fill_feed(shell);
                self.show_selected(shell);
                if shell.scale.phone {
                    if self.feed.chosen < self.feed.items.len() && !self.sheet {
                        self.sheet = true;
                        shell.ui().global::<ReplaysView>().set_detail(true);
                        shell.nav.open("sheet.", crate::nav::Key::new("sheet.feed-watch", 0));
                    }
                } else if !shell.nav.pointing() {
                    self.start_feed_action(shell, FeedDownloadGoal::Watch);
                }
            }
            "watch-queue" => self.watch_queue(shell, 0),
            "clear" => self.ask_clear(shell),
            // (An entry of the queue: chosen, as a replay of the list is; Enter watches the queue from it.)
            "queue" => {
                self.queue_chosen = index.max(0) as usize;
                self.fill_queue(shell);
                self.show_selected(shell);
                if shell.scale.phone {
                    if self.queue_path.is_some() && !self.sheet {
                        self.sheet = true;
                        shell.ui().global::<ReplaysView>().set_detail(true);
                        shell.nav.open("sheet.", crate::nav::Key::new("sheet.watch-from", 0));
                    }
                } else if !shell.nav.pointing() {
                    self.watch_queue(shell, self.queue_chosen);
                }
            }
            _ => self.act(shell, id.strip_prefix("sheet.").unwrap_or(id)),
        }
    }

    fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.step(shell, id, by);
            return;
        }
        if let Some(what) = id.strip_prefix("export.") {
            if what == "view" {
                self.export_with_viewer(shell, what, index, Some(((by > 0) as i32, false)));
            } else if let Some(e) = &mut self.export {
                e.step(shell, what, by);
                self.sync_export_preview(shell);
            }
            return;
        }
        if self.watching.is_none() && self.shown_game.as_deref() != shell.game() {
            return;
        }
        match (&mut self.watching, id) {
            (Some(w), "seek") => w.skip(SKIP * by),
            (None, "kind") => {
                self.online_only = by > 0;
                self.fill(shell);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "list");
            }
            _ => {}
        }
    }

    fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.choose(shell, id, index, choice);
            return;
        }
        if let Some(what) = id.strip_prefix("export.") {
            // (A handle held at `choice` of 10,000 of the replay, `index` 0 the start and 1 the end; `handle-done`: let
            // go there. View: the viewer's side.)
            let place = match what {
                "handle" => Some((choice, true)),
                "handle-done" => Some((choice, false)),
                "view" => Some((choice, false)),
                _ => None,
            };
            let what = if what == "handle-done" { "handle" } else { what };
            if place.is_some() && self.export_with_viewer(shell, what, index, place) {
                return;
            }
            if let Some(e) = &mut self.export {
                e.choose(shell, what, choice);
                self.sync_export_preview(shell);
            }
            return;
        }
        if self.watching.is_none() && self.shown_game.as_deref() != shell.game() {
            return;
        }
        match (&mut self.watching, id) {
            // (The bar: held at `choice` of 10,000, or with `index` 1 let go there.)
            (Some(w), "seek") => w.drag(choice, index == 1),
            // (The pointer over the bar, `index` 1, at `choice` of 10,000; 0, off it: the preview.)
            (Some(w), "seek-hover") => w.hover(shell, (index == 1).then_some(choice)),
            // (The transport's ⋯ menu: `Watching::menu`'s rows. PLAYBACK SPEED opens the speeds' menu in its place;
            // EXPORT VIDEO the export mode.)
            (Some(w), "more") => match MENU.get(choice.max(0) as usize) {
                Some(MenuItem::Export) => self.enter_export(shell),
                Some(MenuItem::Side) => {
                    let rows = w.side_menu(&shell.ui().global::<ReplaysView>());
                    shell.nav.focus("more", 0);
                    shell.pick_marked("side", 0, &Key::new("more", 0), rows);
                }
                Some(MenuItem::Speed) => {
                    let rows = w.speed_menu();
                    // (The focus is put back on ⋯ first, for the speeds' menu to give it back to.)
                    shell.nav.focus("more", 0);
                    shell.pick_marked("speed", 0, &Key::new("more", 0), rows);
                }
                Some(&item) => {
                    w.choose(shell, item);
                    // (In the export mode, the side exported is the one shown.)
                    if let Some(e) = &mut self.export {
                        e.set_side(shell, w.side());
                    }
                }
                None => {}
            },
            (Some(w), "speed") => w.choose_speed(shell, choice),
            // (The side's menu: the side shown, or both on one screen; in the export mode, the side exported with
            // it.)
            (Some(w), "side") => {
                w.choose_side(shell, choice);
                if let Some(e) = &mut self.export {
                    e.set_side(shell, w.side());
                }
            }
            (None, "kind") => {
                self.online_only = choice == 1;
                self.fill(shell);
                let ui = shell.ui();
                shell.nav.list_to_top(&ui, "list");
            }
            // WATCH's arrow's menu (`index` 1: a phone's sheet's): ADD TO QUEUE, PLAY NEXT. (A name flies
            // from the arrow.)
            (None, "watch-more") => {
                let from = if index == 1 { ("sheet.watch-more", 0) } else { ("watch-more", 0) };
                self.enqueue(shell, choice == 1, from);
            }
            // The menu of the replay or the queue entry shown beside the list, by a right click on a row (the press
            // chose it first).
            (None, "replay-menu") => self.menu_chosen(shell, choice),
            (None, "row-menu") => match shell.nav.focused().map(|k| k.id.clone()).as_deref() {
                Some(list @ ("list" | "queue")) => {
                    let at = Key::new(list, index);
                    self.open_menu(shell, &at);
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn edit(&mut self, shell: &mut Shell, id: &str, _index: i32, text: &str, _done: bool) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.edit(shell, id, text);
            return;
        }
        if id != "search" {
            return;
        }
        self.search = text.chars().filter(|c| !c.is_control()).take(SEARCH_LENGTH).collect();
        shell.ui().global::<ReplaysView>().set_search(self.search.as_str().into());
        self.fill(shell);
        // (What the search finds is shown from its top: the user, "when a search box is changed, it should reset
        // scroll".)
        let ui = shell.ui();
        shell.nav.list_to_top(&ui, "list");
    }

    fn focused(&mut self, shell: &mut Shell, id: &str, index: i32) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.focused(shell, id, index);
            return;
        }
        if self.watching.is_some() || self.shown_game.as_deref() != shell.game() {
            return;
        }
        if id == "feed" {
            let at = index.max(0) as usize;
            if at != self.feed.chosen && at < self.feed.items.len() {
                self.feed.chosen = at;
                self.fill_feed(shell);
                self.show_selected(shell);
            }
            return;
        }
        if id == "queue" {
            let at = index.max(0) as usize;
            if at != self.queue_chosen && at < self.queue_rows.len() {
                self.queue_chosen = at;
                self.fill_queue(shell);
                self.show_selected(shell);
            }
            return;
        }
        if id != "list" {
            return;
        }
        let Some(&at) = self.rows.get(index.max(0) as usize) else { return };
        let path = self.library.entries[at].path.clone();
        if self.selected.as_ref() != Some(&path) {
            self.selected = Some(path);
            shell.ui().global::<ReplaysView>().set_chosen(index);
            self.show_selected(shell);
        }
    }

    /// Right from the list goes to the chosen replay's pane, its first button that can be pressed (the pane's other
    /// controls are far below the row, and the All/Online switch over the list nearer by place).
    fn route(&mut self, shell: &mut Shell, action: Action) -> bool {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            return self.gp.route(shell, action);
        }
        let list = shell.nav.focused().map(|k| k.id.clone());
        if action != Action::Right || self.watching.is_some() || shell.scale.phone {
            return false;
        }
        match list.as_deref() {
            Some("list") => shell.nav.focus_first(&shell.ui(), &["watch", "watch-more", "export", "file", "delete"]),
            Some("feed") => shell.nav.focus_first(&shell.ui(), &["feed-watch", "feed-save"]),
            Some("queue") => shell.nav.focus_first(&shell.ui(), &["watch-from", "move-up", "move-down", "remove"]),
            _ => false,
        }
    }

    /// The viewer's letters and the keys no action is (the menus' actions are `claim`'s, the keyboard's and the pad's
    /// alike), and the list's E.
    fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            return self.gp.key(shell, key);
        }
        if self.sheet {
            return false;
        }
        if self.watching.is_none() {
            if self.shown_game.as_deref() != shell.game() {
                return false;
            }
            // E exports the selected replay (but in the search, where it is a letter).
            if key.code == KeyCode::KeyE && self.tab == TAB_REPLAYS && !shell.nav.on_field() && !key.repeat {
                if self.playable(shell) {
                    self.act(shell, "export");
                } else {
                    shell.sound.play(Cue::Refused);
                }
                return true;
            }
            return false;
        }
        // (N the queue's next replay, Q its popup of what is up next: with the popup open or not.)
        if matches!(key.code, KeyCode::KeyN | KeyCode::KeyQ) {
            if key.repeat {
            } else if key.code == KeyCode::KeyN {
                self.next_in_queue(shell);
            } else {
                self.toggle_up_next(shell);
            }
            return true;
        }
        // (The popup's keys are its own, and a setting of the export's taken has the arrows.)
        if self.up_next || shell.nav.grabbed() {
            return false;
        }
        let exporting = self.export.is_some();
        let Some(w) = &mut self.watching else { return false };
        match key.code {
            // (Shift: a second. The arrows alone are `claim`'s.)
            KeyCode::ArrowLeft | KeyCode::ArrowRight if key.shift => w.skip(if key.code == KeyCode::ArrowLeft { -1 } else { 1 }),
            KeyCode::Comma => w.step(-1),
            KeyCode::Period => w.step(1),
            KeyCode::Space | KeyCode::BracketLeft | KeyCode::BracketRight | KeyCode::KeyB | KeyCode::KeyI | KeyCode::KeyP | KeyCode::KeyM | KeyCode::KeyE if key.repeat => {}
            KeyCode::Space => w.toggle(),
            // (In the export mode the brackets, the handles' shape, set the range's start and end where the viewer is.)
            KeyCode::BracketLeft | KeyCode::BracketRight if exporting => self.set_here(shell, key.code == KeyCode::BracketRight),
            KeyCode::BracketLeft => w.round(-1),
            KeyCode::BracketRight => w.round(1),
            KeyCode::KeyB => w.toggle_builds(shell),
            // (I for the input display; P for the other console's picture in the corner: a picture in the picture.)
            KeyCode::KeyI => w.toggle_inputs(shell),
            KeyCode::KeyP => w.toggle_inset(shell),
            KeyCode::KeyM => self.open_more(shell),
            KeyCode::KeyE if exporting => {}
            KeyCode::KeyE => self.enter_export(shell),
            _ => return false,
        }
        true
    }

    fn button(&mut self, shell: &mut Shell, button: saito_gamepad::Button) -> bool {
        // Select shows both builds, or puts them away.
        match &mut self.watching {
            Some(w) if !self.up_next && button == saito_gamepad::Button::Back => {
                w.toggle_builds(shell);
                true
            }
            _ => false,
        }
    }

    fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            return self.gp.action(shell, action);
        }
        // (The viewer's are `claim`'s.)
        if self.up_next || self.watching.is_some() || self.shown_game.as_deref() != shell.game() {
            return false;
        }
        match action {
            // (In the Queue tab Delete takes the entry out of the queue: its file stays.)
            Action::Delete if self.tab == TAB_QUEUE => self.remove_entry(shell),
            Action::Delete if self.tab == TAB_REPLAYS && !shell.nav.on_field() && self.selected.is_some() => self.ask_delete(shell),
            Action::Alternate if self.tab == TAB_REPLAYS && self.playable(shell) => self.act(shell, "export"),
            _ => return false,
        }
        true
    }

    /// The viewer has no focus to move (docs/design/app-ui.md §2.100): Left and Right always seek, five seconds; Enter,
    /// Space and the pad's A and north play and pause; the shoulders (and the keys bound to L and R) go a round; Up
    /// and Down change the speed; the pad's START opens the ⋯ menu. In the export mode its controls are a scope the
    /// keys go through (Up, Down, Tab, Enter: `Export::open`), and the shoulders set the range's start and end; Left
    /// and Right still seek. Back is the shell's; the popup up next has its own keys.
    fn claim(&mut self, shell: &mut Shell, action: Action) -> bool {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            return self.gp.claim(shell, action);
        }
        if self.up_next {
            return false;
        }
        let exporting = self.export.is_some();
        let Some(w) = &mut self.watching else { return false };
        match action {
            Action::Back => return false,
            Action::Left => w.skip(-SKIP),
            Action::Right => w.skip(SKIP),
            Action::Alternate => w.toggle(),
            Action::Menu => self.open_more(shell),
            Action::Previous | Action::Next if exporting => self.set_here(shell, action == Action::Next),
            Action::Previous => w.round(-1),
            Action::Next => w.round(1),
            _ if exporting => return false,
            Action::Confirm => w.toggle(),
            Action::Up | Action::Down => {
                let at = w.speed() + if action == Action::Up { 1 } else { -1 };
                if (0..4).contains(&at) {
                    w.choose_speed(shell, at);
                } else {
                    shell.sound.play(Cue::Refused);
                }
            }
            // (Tab, the pages, Delete: nothing, with no focus to move.)
            _ => {}
        }
        true
    }

    fn back(&mut self, shell: &mut Shell) -> bool {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            return self.gp.back(shell);
        }
        if self.sheet {
            self.close_sheet(shell);
            return true;
        }
        if self.up_next {
            self.close_up_next(shell);
            return true;
        }
        if let Some(w) = &mut self.watching
            && w.hide_builds(shell)
        {
            return true;
        }
        // (The export mode: an export under way is stopped, else the mode is left.)
        if let Some(e) = &mut self.export {
            if e.back(shell) {
                self.leave_export(shell);
            }
            return true;
        }
        if self.watching.is_some() {
            // (From the queue, its head is the one chosen in the Queue tab: the replay watched stays there where it
            // wasn't played to its end.)
            if std::mem::take(&mut self.queued) {
                self.queue_chosen = 0;
            }
            self.stop_watching(shell);
            // (The queue played out: no Queue tab to come back to.)
            if self.tab == TAB_QUEUE && self.queue_rows.is_empty() {
                self.set_tab(shell, TAB_REPLAYS);
            } else if self.tab == TAB_QUEUE {
                shell.nav.focus("queue", self.queue_chosen as i32);
            }
            return true;
        }
        if self.opening.take().is_some() && shell.loading_battle() {
            shell.cancel_loading();
            return true;
        }
        false
    }

    fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.answered(shell, tag, choice);
            return;
        }
        if tag == "clear" && choice == 1 {
            if let Some(queue) = self.queue_mut(shell) {
                queue.clear();
            }
            self.queue_chosen = 0;
            self.close_sheet(shell);
            self.fill_queue(shell);
            self.show_selected(shell);
            self.set_tab(shell, TAB_REPLAYS);
            return;
        }
        if tag != "delete" || choice != 1 {
            return;
        }
        let Some(path) = self.selected.clone() else { return };
        self.close_sheet(shell);
        match saito_files::remove_file(&path) {
            Ok(()) => {
                // The row after it takes its place.
                let at = self.rows.iter().position(|&i| self.library.entries[i].path == path);
                self.library.entries.retain(|e| e.path != path);
                self.selected = None;
                self.fill(shell);
                if let Some(at) = at.filter(|_| !self.rows.is_empty()) {
                    let at = at.min(self.rows.len() - 1);
                    self.selected = Some(self.library.entries[self.rows[at]].path.clone());
                    self.fill(shell);
                    shell.nav.focus("list", at as i32);
                }
                self.library.list(&crate::replays::folder());
            }
            Err(why) => {
                crate::errors::log(&format!("deleting {}", path.display()), &why);
                shell.fail(UserError::Other);
            }
        }
    }

    fn battle(&mut self, shell: &mut Shell, event: BattleEvent) {
        let viewer = match event {
            BattleEvent::Watching(viewer) => ReplayViewer::Native(viewer),
            BattleEvent::WatchingWasm(viewer, ctx) => ReplayViewer::Wasm(viewer, ctx),
            _ => return,
        };
        let Some(path) = self.opening.take() else { return };
        let mut watching = Watching::new(viewer, path, self.sides.take(), self.overlays, self.opening_ready.take());
        if let Some(speed) = self.carry_speed.take() {
            watching.set_speed(speed);
        }
        self.watching = Some(watching);
        self.woke = Some(Instant::now());
        shell.set_watching_replay(true);
        // (`show` sets the viewer's view.)
        shell.refresh();
    }

    fn frame(&mut self, shell: &mut Shell, now: Instant, shown: bool) {
        if !self.started {
            self.answer_env(shell);
        }
        #[cfg(gp_editor)]
        if shell.gp_section() {
            self.gp.frame(shell, now, shown);
            return;
        }
        if self.watching.is_none() {
            // The selected game can change before `show` runs (e.g. while the new game loads).
            // Immediately discard game-bound pending opens and stale feed state so nothing from
            // the previous game can arrive or auto-open against the newly selected game.
            let current_game = shell.game().map(str::to_string);
            if self.shown_game.is_some() && self.shown_game != current_game {
                self.elsewhere.pending = None;
                self.elsewhere.wanted = None;
                self.elsewhere.was_ready = false;
                self.close_sheet(shell);
            }
            if self.feed.game != current_game
                && (self.feed.game.is_some()
                    || self.feed.loading
                    || self.feed.downloading
                    || !self.feed.items.is_empty())
            {
                self.feed.clear_for_game_change();
                if shown {
                    self.fill_feed(shell);
                    if self.tab == TAB_RECENT {
                        self.show_selected(shell);
                    }
                }
            }
        }
        self.take_found(shell, shown);
        self.poll_feed(shell, shown);
        if shown
            && self.watching.is_none()
            && self.tab == TAB_RECENT
            && !shell.loading_battle()
            && shell.ready().is_some()
            && self.feed.game.as_deref() != shell.game()
        {
            self.refresh_feed(shell);
        }
        // (The content a replay was made on, where it isn't the game's own: on its way.)
        if shell.ready().is_some() {
            let listing = shown && self.watching.is_none() && !shell.loading_battle();
            self.follow_elsewhere(shell, listing);
        }
        if let Some(e) = &mut self.export {
            e.frame(shell);
        }
        // A video being made goes on whatever covers the window, and a replay playing in a window that is drawn
        // keeps the display on with no key pressed. A replay in a window that isn't drawn stands still (the
        // frame is the shell's timer's then: `Shell::drawing`), and asks for nothing.
        let busy = self.export.as_ref().is_some_and(Export::running) || (shell.drawing && self.watching.as_ref().is_some_and(Watching::playing));
        if busy != self.awake {
            self.awake = busy;
            shell.stay_awake = busy;
        }
        if !shown || shell.loading_battle() {
            return;
        }
        if let Some(w) = &mut self.watching {
            if shell.drawing { w.frame(shell, now) } else { w.rest(shell) }
            // The engine stopped short of the replay's end (as it played, or at a frame stepped or sought to):
            // the replay ends there, and the player is told so over the list.
            if let Some(why) = w.stopped() {
                crate::errors::log(&format!("watching {}", w.path().display()), &why);
                if let Some(e) = self.export.take() {
                    e.close(shell);
                }
                self.queued = false;
                self.stop_watching(shell);
                shell.fail(UserError::Other);
                return;
            }
            self.follow_viewer(shell, now);
            return;
        }
        // The selected replay's still, where its box is on screen.
        let shown_path = self.shown_path().cloned();
        let Still { surface, frame, text, .. } = &mut self.still;
        if let Some((path, image)) = frame
            && shown_path.as_ref() == Some(&*path)
            && (!shell.scale.phone || self.sheet)
        {
            shell.show_surface(surface, false, |_, buffer, width, height| match image {
                StillImage::Frame(frame) => {
                    saito_render::present::present(frame, text.as_mut(), buffer, width, height);
                }
                StillImage::Pixels(pixels) => blit_still(pixels, buffer, width, height),
            });
        }
    }
}

/// Nearest-neighbor blit of a 240×160 `0x00RRGGBB` still into `buffer` (`width` × `height`).
fn blit_still(src: &[u32], dst: &mut [u32], width: usize, height: usize) {
    const SRC_W: usize = saito_render::compose::WIDTH;
    const SRC_H: usize = saito_render::compose::HEIGHT;
    if src.len() < SRC_W * SRC_H || width == 0 || height == 0 {
        return;
    }
    for y in 0..height {
        let sy = y * SRC_H / height;
        let srow = &src[sy * SRC_W..(sy + 1) * SRC_W];
        let drow = &mut dst[y * width..(y + 1) * width];
        for (x, pixel) in drow.iter_mut().enumerate() {
            *pixel = srow[x * SRC_W / width];
        }
    }
}

/// Keep only recent replays matching `game` (or unspecified game) and the active release channel.
fn filter_feed_items(items: &mut Vec<crate::replays::feed::FeedItem>, game: &str, is_canary: bool) {
    items.retain(|item| {
        (item.game.is_empty() || item.game == game)
            && crate::replays::feed::matches_channel(item, is_canary)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use saito_frontend::replay::End;

    /// A replay plays where the content it was made on is: the game's own, a bundle of the store that plays its
    /// hash, one the game's index lists (to download); else nowhere, and its reason says so.
    #[test]
    fn a_replay_plays_where_its_content_is() {
        let games = Games::read_of(Vec::new());
        let mut replays = Replays::default();
        // (The indexes as they are, not read again: a test has no window's loop to read them on.)
        replays.elsewhere.reread.extend(["test".to_string(), "other".to_string()]);
        assert_eq!(replays.plays_on(&games, "test", 7, 7), Plays::Here);
        let stored = crate::contents::testing::store("test", "return 1", ContentHash(0xBEEF));
        assert_eq!(replays.plays_on(&games, "test", 7, 0xBEEF), Plays::Stored(stored.dir));
        crate::contents::testing::list("test", ContentHash(0xCAFE));
        assert_eq!(replays.plays_on(&games, "test", 7, 0xCAFE), Plays::Listed);
        assert_eq!(replays.plays_on(&games, "test", 7, 0xDEAD), Plays::Nowhere);
        // (Another game's: nowhere.)
        assert_eq!(replays.plays_on(&games, "other", 7, 0xBEEF), Plays::Nowhere);

        // Cross-line historical bundles: found in store and index for older engine lines.
        let legacy_stored = crate::contents::testing::store_on_line("test", "0.1", "return 9", ContentHash(0x1111));
        assert_eq!(replays.plays_on_line(&games, "test", "0.1", 7, 0x1111), Plays::Stored(legacy_stored.dir.clone()));
        assert_eq!(replays.plays_on(&games, "test", 7, 0x1111), Plays::Stored(legacy_stored.dir));
        crate::contents::testing::list_on_line("test", "0.1", ContentHash(0x2222));
        assert_eq!(replays.plays_on_line(&games, "test", "0.1", 7, 0x2222), Plays::Listed);

        // Resolution across engine lines:
        // - 0.1.2..=0.19.0 EXE6 and EXE5 with matching content play in Lenient mode on 0.20.0.
        // - 0.1.2 replay whose content is unavailable falls back to Here in Lenient mode (offline).
        // - Same-line replay with missing content still returns None (ReplayContentMissing).
        for prev in ["0.1.2", "0.2.0", "0.3.0", "0.4.0", "0.5.0", "0.6.0", "0.7.0", "0.8.0", "0.9.0", "0.10.0", "0.11.0", "0.12.0", "0.13.0", "0.14.0", "0.15.0", "0.16.0", "0.17.0", "0.18.0", "0.19.0"] {
            let exe6_old = saito_replay::Head { engine: prev.into(), game: "exe6".into(), content: 7, start: 0 };
            assert_eq!(replays.resolve_replay(&games, "exe6", 7, &exe6_old), Some((Plays::Here, Compat::Lenient)));
            let exe5_old = saito_replay::Head { engine: prev.into(), game: "exe5".into(), content: 7, start: 0 };
            assert_eq!(replays.resolve_replay(&games, "exe5", 7, &exe5_old), Some((Plays::Here, Compat::Lenient)));
        }
        let exe5_missing_old = saito_replay::Head { engine: "0.1.2".into(), game: "exe5".into(), content: 0x9999, start: 0 };
        replays.elsewhere.arrivals.borrow_mut().reread_done.insert("exe5".into());
        assert_eq!(replays.resolve_replay(&games, "exe5", 7, &exe5_missing_old), Some((Plays::Here, Compat::Lenient)));
        let exe5_missing_same = saito_replay::Head { engine: ENGINE.into(), game: "exe5".into(), content: 0x9999, start: 0 };
        assert_eq!(replays.resolve_replay(&games, "exe5", 7, &exe5_missing_same), None);
    }

    /// A length is minutes and seconds, the seconds always two digits; the viewer's has two for the minutes
    /// too, so its box keeps its width.
    #[test]
    fn a_length_is_minutes_and_seconds() {
        assert_eq!(clock(Duration::from_secs(331), false), "5:31");
        assert_eq!(clock(Duration::from_secs(331), true), "05:31");
        assert_eq!(clock(Duration::from_millis(59_999), false), "0:59");
        assert_eq!(clock(Duration::from_secs(4000), true), "66:40");
    }

    /// A set's score is the recorder's: the rounds they won and lost, and how the set went for them (the
    /// library's result is side 0's). A set that didn't end is neither won nor lost.
    #[test]
    fn a_score_is_the_recorders() {
        let outcome = |rounds: &[Option<u8>], result| Outcome { ticks: 0, rounds: rounds.to_vec(), result, escaped_side: None, end: End::Set, diverged: None, stopped: None };
        let won = outcome(&[Some(0), Some(1), Some(0)], Some(BattleResult::Won));
        assert_eq!(score(&won, 0), (1, 2, 1));
        assert_eq!(score(&won, 1), (2, 1, 2));
        assert_eq!(score(&outcome(&[Some(1), None], Some(BattleResult::Drawn)), 1), (3, 1, 0));
        assert_eq!(score(&outcome(&[Some(1)], None), 0), (0, 0, 1));
    }

    #[test]
    fn replay_display_name_sanitizes_blocked_and_preserves_empty_or_clean() {
        assert_eq!(replay_display_name(""), "");
        assert_eq!(replay_display_name("   "), "");
        assert_eq!(replay_display_name("  Lan  "), "Lan");
        assert_eq!(replay_display_name("Player"), "Player");
        assert_eq!(replay_display_name("nettai"), crate::moderation::DEFAULT_PLAYER_NAME);
        assert_eq!(replay_display_name("n_e_t_t_a_i"), crate::moderation::DEFAULT_PLAYER_NAME);
    }

    #[test]
    fn only_the_idle_replay_list_accepts_game_swipes() {
        let mut replays = Replays::default();
        assert!(replays.can_swipe_game());

        // Swiping across games works on all list tabs, including while the recent feed is still loading.
        replays.tab = TAB_RECENT;
        replays.feed.loading = true;
        assert!(replays.can_swipe_game());
        replays.tab = TAB_QUEUE;
        assert!(replays.can_swipe_game());
        replays.feed.loading = false;
        replays.tab = TAB_REPLAYS;

        // Open overlays, active downloads, and pending replay opens block swiping.
        replays.sheet = true;
        assert!(!replays.can_swipe_game());
        replays.sheet = false;

        replays.up_next = true;
        assert!(!replays.can_swipe_game());
        replays.up_next = false;

        replays.opening = Some(PathBuf::from("match.saito"));
        assert!(!replays.can_swipe_game());
        replays.opening = None;

        replays.feed.downloading = true;
        assert!(!replays.can_swipe_game());
        replays.feed.downloading = false;

        replays.elsewhere.pending = Some((PathBuf::from("match.saito"), None, false));
        assert!(!replays.can_swipe_game());
        replays.elsewhere.pending = None;

        assert!(replays.can_swipe_game());
    }

    #[test]
    fn feed_sequence_drops_stale_list_and_download_arrivals() {
        let item = |id: &str, game: &str| crate::replays::feed::FeedItem {
            id: id.into(),
            game: game.into(),
            engine: ENGINE.into(),
            content_hash: String::new(),
            played_at: 0,
            uploaded_at: 0,
            names: ["P1".into(), "P2".into()],
            score: [2, 1],
            rounds: 3,
            ticks: 600,
            result: "won".into(),
            size: 1024,
        };

        let mut feed = FeedState::default();
        // Start fetching EXE5 recent replays.
        let seq_exe5 = feed.next_list_seq();
        feed.game = Some("exe5".into());
        feed.loading = true;
        feed.items.push(item("0123456789abcdef", "exe5"));

        // Rapidly switch to EXE4.5 before EXE5 finishes.
        feed.clear_for_game_change();
        assert!(feed.items.is_empty());
        assert_eq!(feed.game, None);
        assert!(!feed.loading);

        let seq_exe45 = feed.next_list_seq();
        feed.game = Some("exe4.5".into());
        feed.loading = true;

        // EXE4.5 resolves first, then stale EXE5 resolves later: EXE5 must not clobber EXE4.5.
        feed.arrivals.borrow_mut().deliver_list(seq_exe45, "exe4.5".into(), Ok(vec![item("fedcba9876543210", "exe4.5")]));
        feed.arrivals.borrow_mut().deliver_list(seq_exe5, "exe5".into(), Ok(vec![item("0123456789abcdef", "exe5")]));
        let (arrived_game, arrived_items) = feed.take_list_arrival(Some("exe4.5")).expect("exe4.5 list should arrive");
        assert_eq!(arrived_game, "exe4.5");
        assert_eq!(arrived_items.unwrap().len(), 1);

        // Even switching back to EXE5 rejects the older EXE5 request because its sequence is stale.
        let seq_exe5_again = feed.next_list_seq();
        feed.game = Some("exe5".into());
        feed.arrivals.borrow_mut().deliver_list(seq_exe5, "exe5".into(), Ok(vec![item("0123456789abcdef", "exe5")]));
        assert!(feed.take_list_arrival(Some("exe5")).is_none());
        feed.arrivals.borrow_mut().deliver_list(seq_exe5_again, "exe5".into(), Ok(vec![item("0123456789abcdef", "exe5")]));
        assert!(feed.take_list_arrival(Some("exe5")).is_some());

        // Switching games cancels an in-flight Watch download so it cannot open on the new game.
        let dl_seq = feed.next_download_seq();
        feed.downloading = true;
        feed.clear_for_game_change();
        assert!(!feed.downloading);
        feed.arrivals.borrow_mut().deliver_download(
            dl_seq,
            "exe5".into(),
            "0123456789abcdef".into(),
            FeedDownloadGoal::Watch,
            Ok(PathBuf::from("cached.saito")),
        );
        assert!(feed.take_download_arrival(Some("exe4.5")).is_none());
        assert!(feed.take_download_arrival(Some("exe5")).is_none());
    }

    #[test]
    fn filter_feed_items_separates_stable_and_canary_replays() {
        let make = |id: &str, game: &str, engine: &str| crate::replays::feed::FeedItem {
            id: id.into(),
            game: game.into(),
            engine: engine.into(),
            content_hash: String::new(),
            played_at: 0,
            uploaded_at: 0,
            names: ["P1".into(), "P2".into()],
            score: [2, 0],
            rounds: 2,
            ticks: 300,
            result: "p1".into(),
            size: 512,
        };
        let sample = vec![
            make("0000000000000001", "exe6", "0.19.0"),
            make("0000000000000002", "exe6", "0.19.0-canary.42"),
            make("0000000000000003", "exe5", "0.19.0"),
            make("0000000000000004", "exe5", "0.19.0-canary.42"),
        ];

        let mut stable = sample.clone();
        filter_feed_items(&mut stable, "exe6", false);
        assert_eq!(stable.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["0000000000000001"]);

        let mut canary = sample;
        filter_feed_items(&mut canary, "exe6", true);
        assert_eq!(canary.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["0000000000000002"]);
    }
}
