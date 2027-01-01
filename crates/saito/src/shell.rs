//! The shell (docs/app.md §2): what every screen sits in and asks things of.
//!
//! [`Shell`] is what a screen's module is handed: the window, the games and the selected one, the settings,
//! the sound, the focus, the battle on screen, and the ways to another screen, to a dialog, to a list of
//! choices, to a battle. [`App`] owns the shell and the screens, and carries what happens to the right one: a
//! key, a pad's button and a click all become the same few calls on the screen shown (`crate::screens::Screen`).
//!
//! The window's rendering is the app's clock: [`App::frame`] runs before each frame is drawn (docs/app.md §1).

use crate::battle::{Battle, Loading};
use crate::errors::UserError;
use crate::games::{EXEGP, GameCategory, Games, Notice, Ready, State, category_of};
use crate::input::{Action, Bindings, KeyPress, Keys, Pad, Scroll, bind_cap, menu_action, scroll_key};
use crate::nav::{Did, Direction, Key, Nav, Rect};
use crate::screens::{self, Screen, ScreenId};
use crate::settings::{OrientationLock, PreloadGamesPref, ScreenOrientation, Settings, TOUCH_SCALE_MAX, TOUCH_SCALE_MIN, TouchControlLayout, TouchPadLayout, resolve_orientation};
use crate::sound::{Cue, Sound};
use saito_battle::input::keys;
use saito_frontend::game::Enhancements;
use saito_dialogs::Filter;
use crate::page::text_entry::Entry;
use saito_ui::{AppWindow, ButtonKind, DialogButton, GamePickerItem, GamePickerTab, Theme};
use saito_updater::Status;
use i_slint_backend_winit::WinitWindowAccessor;
use i_slint_backend_winit::winit::event::{ElementState, KeyEvent, MouseButton, TouchPhase};
use i_slint_backend_winit::winit::keyboard::{KeyCode, PhysicalKey};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

thread_local! {
    /// Each game's name in the language shown, by the game's id (`Shell::game_name`; `Shell::name_games` reads
    /// them).
    static GAME_NAMES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// A dialog a screen asks: its title, its message, its buttons. The screen hears the answer by `tag`
/// (`Screen::answered`).
pub struct Dialog {
    pub tag: &'static str,
    pub title: String,
    pub message: String,
    pub buttons: Vec<DialogButton>,
    /// The button the focus starts on (a deletion asks with Cancel focused), and the one Esc presses.
    pub focus: usize,
    pub cancel: usize,
}

/// A button of a dialog.
pub fn button(text: &str, kind: ButtonKind) -> DialogButton {
    DialogButton { text: text.into(), kind, danger: false }
}

/// The shell's own question, no screen's: no Legacy Collection is found, and its first button chooses the
/// collection's folder (`Shell::ask_for_source`). And the control that does the same where no game can be played
/// (the loading screen's).
/// A frame at 60 a second: the right stick's first scroll, and the most one frame of it scrolls (`App::tilt`).
const FRAME: Duration = Duration::from_micros(16_667);

const SOURCE: &str = "source";
const CHOOSE_SOURCE: &str = "source.choose";
const CHOOSE_OSS: &str = "source.oss";

/// The most rows a select's list shows at once (`Shell::pick`): more scroll. And a row's height, the theme's.
const PICKER_ROWS: usize = 10;
const PICKER_ROW: f32 = 44.0;
/// The width of a menu of actions (`Shell::pick_menu`): its longest words in the longest language, with a row's
/// room at each side.
const MENU_WIDTH: f32 = 200.0;
/// A menu with marks' (`Shell::pick_marked`): its words have a check's room besides.
const MARKED_WIDTH: f32 = 264.0;
/// The widest a sheet of choices is on a phone held sideways (upright it is the window's width).
const SHEET_WIDTH: f32 = 480.0;
/// Width of the desktop 2A categorized game switcher overlay.
const GAME_PICKER_WIDTH: f32 = 420.0;
/// Debounce window when rapidly stepping through unloaded games (`4OK`: pass-through never loads).
const GAME_SWITCH_DEBOUNCE: Duration = Duration::from_millis(200);
/// Minimum idle period after the last user input before prewarming another game's runtime in background.
const BG_RUNTIME_IDLE: Duration = Duration::from_millis(450);
/// Minimum spacing between consecutive background runtime prewarms so the UI stays responsive.
const BG_RUNTIME_SPACING: Duration = Duration::from_millis(500);

/// A grid of pictures' sizes (`Shell::pick_grid`; the UI's `PickerLayer` lays it out by the same): its columns, a
/// cell's width (on a phone, the sheet's width shared by its three), the gap between cells, the room under a
/// cell's picture for its name, the padding around the cells (the scrollbar's 12 besides at the right, and 4
/// more), and the most rows it shows at once. A cell's picture is seven fifteenths as tall as it is wide (the
/// battle's field's band, 240 by 112).
const GRID_COLUMNS: usize = 5;
const GRID_PHONE_COLUMNS: usize = 3;
const GRID_CELL: f32 = 120.0;
const GRID_GAP: f32 = 8.0;
const GRID_PHONE_GAP: f32 = 6.0;
const GRID_NAME: f32 = 34.0;
const GRID_PAD: f32 = 8.0;
const GRID_RIGHT: f32 = 16.0;
const GRID_ROWS: usize = 5;
/// A grid's cell's control (each cell is focused, where a list's rows are its list's).
const GRID_CELL_KEY: &str = "pick.grid.cell";

/// What a list of choices is: a select's, a list of tags, a menu of actions whose rows from `apart` on (where
/// some) are set apart in the error color, or a grid of the choices' pictures.
enum Look {
    Select,
    /// A menu of actions, `width` wide: by its control's right edge, or (`under`) under its control (a pair of them:
    /// a split button's) from the first's left edge, as wide as they are where that is more.
    Menu { apart: Option<usize>, under: bool, width: f32 },
    Grid(ModelRc<slint::Image>),
}

/// A grid's layout: its columns, a cell's width, and the gap between two cells.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    columns: usize,
    cell: f32,
    gap: f32,
}

impl Grid {
    /// A grid on a phone's sheet `width` wide, or a desktop's.
    fn of(phone: bool, width: f32) -> Grid {
        let (columns, gap) = if phone { (GRID_PHONE_COLUMNS, GRID_PHONE_GAP) } else { (GRID_COLUMNS, GRID_GAP) };
        let cell = if phone { (width - GRID_PAD - GRID_RIGHT - (columns - 1) as f32 * gap) / columns as f32 } else { GRID_CELL };
        Grid { columns, cell, gap }
    }

    /// The width of its panel: its cells, their gaps and its padding.
    fn width(&self) -> f32 {
        self.columns as f32 * self.cell + (self.columns - 1) as f32 * self.gap + GRID_PAD + GRID_RIGHT
    }

    /// The height of its panel showing `rows` rows of cells.
    fn height(&self, rows: usize) -> f32 {
        rows as f32 * (self.cell * 7.0 / 15.0 + GRID_NAME + self.gap) - self.gap + 2.0 * GRID_PAD
    }

    /// The rows it shows at once of `count` choices, and whether it goes under its select: as many as it has, up
    /// to [`GRID_ROWS`] and to the whole rows there is room for `under` the select or `over` it, as a list's
    /// ([`picker_rows`]).
    fn rows(&self, count: usize, under: f32, over: f32) -> (usize, bool) {
        let fit = |room: f32| (1..=GRID_ROWS).rev().find(|&rows| self.height(rows) <= room).unwrap_or(1);
        let wanted = count.div_ceil(self.columns).clamp(1, GRID_ROWS);
        if wanted <= fit(under) || under >= over { (wanted.min(fit(under)), true) } else { (wanted.min(fit(over)), false) }
    }
}

/// The rows a select's list of `options` choices shows at once, and whether it goes under its select: as many
/// as it has, up to [`PICKER_ROWS`] and to the whole rows there is room for, `under` the select or `over` it.
/// It goes under, unless it doesn't fit there and there is more room over.
fn picker_rows(options: usize, under: f32, over: f32) -> (usize, bool) {
    let fit = |room: f32| ((room - 2.0) / PICKER_ROW).floor().max(1.0) as usize;
    let wanted = options.clamp(1, PICKER_ROWS);
    if wanted <= fit(under) || under >= over { (wanted.min(fit(under)), true) } else { (wanted.min(fit(over)), false) }
}

/// The dialog open, and the screen that asked it (none: the shell's own, a failure's).
pub(crate) struct Asked {
    tag: &'static str,
    owner: Option<ScreenId>,
    cancel: usize,
}

/// A select's list open: the control it is of, its screen, and the rows that can't be chosen now (a menu's, dim:
/// `Shell::pick_marked`).
struct Picking {
    owner: ScreenId,
    key: Key,
    dim: Vec<bool>,
}

/// The 2A categorized game switcher overlay currently open.
struct GamePickerState {
    tab: GameCategory,
    /// Non-empty categories currently shown as tabs in `Shell.game-picker-tabs`.
    tabs: Vec<GameCategory>,
    recent_ids: Vec<String>,
    item_ids: Vec<String>,
}

/// The screen on screen is leaving: what to show once it has, and when.
struct Swap {
    to: Swapped,
    at: Instant,
}

/// What a swap shows once what was shown has left: a screen, or the ruleset's page opened over the screen shown
/// (`true`) or closed off it (`false`).
#[derive(Clone, Copy)]
enum Swapped {
    Screen(ScreenId),
    Page(bool),
}

/// What a screen asks of the app that is done once the screen has returned.
enum Ask {
    Go(ScreenId),
    #[cfg(any(gp_editor, pon))]
    Room { game: String, code: String, action: screens::RoomAction },
    #[cfg(any(gp_editor, pon))]
    WatchReturn { game: String, notice: Option<String> },
    /// The screen shown sets its view again (the game, the language or the layout changed under it).
    Refresh,
    /// A screen is told what another has for it (`Shell::tell`).
    Tell(ScreenId, String, usize),
    Quit,
}

/// How the window's layout is scaled (docs/design/app-ui.md §4, "Units"): the UI's lengths are units of a
/// 1280 by 800 window, of a phone 390 wide when the window is upright, or of a phone's safe area 734 by 372 held
/// sideways, and the window's scale is set so that one of Slint's `px` is one unit.
#[derive(Default)]
pub struct Scale {
    /// The display's pixels to a point (the system's scale factor).
    pub os: f32,
    /// Points to a unit.
    pub unit: f32,
    /// The upright phone's layout: one column, what is chosen from opened as sheets.
    pub phone: bool,
    /// A phone's held sideways (docs/design/app-ui.md §2.103): the desktop's panes side by side at the upright
    /// phone's sizes, what the upright phone opens as a sheet beside them as a pane.
    pub sideways: bool,
    size: (u32, u32),
    /// The window in units, as the ground's patterns were last drawn for.
    ground: (i32, i32),
}

/// A phone's safe area held sideways that the sideways layout is drawn for, in units (an iPhone's, between its
/// island and its home bar): a unit is a 734th of the safe area's width or a 372nd of its height, whichever is
/// less.
const SIDEWAYS_WIDTH: f32 = 734.0;
const SIDEWAYS_HEIGHT: f32 = 372.0;
/// The tallest safe area, in points, that a phone's app held sideways lays out sideways: a phone's. A tablet's
/// (an iPad's 744 and up) keeps the desktop's layout.
const SIDEWAYS_TALLEST: f32 = 520.0;
/// The least room a phone held sideways keeps at its left and right, in units (`Shell::sides`).
const SIDEWAYS_EDGE: f32 = 12.0;

impl Scale {
    /// A phone's layout, upright or sideways: the phone's sizes, no footer, no hover.
    pub fn handheld(&self) -> bool {
        self.phone || self.sideways
    }

    /// Which layout it is: the desktop's, the upright phone's, or a phone's sideways.
    fn layout(&self) -> (bool, bool) {
        (self.phone, self.sideways)
    }
}

pub struct Shell {
    ui: slint::Weak<AppWindow>,
    pub games: Games,
    #[cfg(gp_editor)]
    pub(crate) gp: crate::gp::Host,
    /// True while the in-window GP screen is running a live battle (mutes menu title BGM).
    pub(crate) gp_in_battle: bool,
    pub settings: Settings,
    pub sound: Sound,
    pub nav: Nav,
    pub keys: Keys,
    pub pad: Pad,
    /// The battle's buttons as bound (the settings', read once).
    pub bindings: Bindings,
    /// The GBA buttons the on-screen pad holds.
    pub touch: crate::input::TouchPad,
    menu_swipe: crate::input::MenuSwipe,
    suppress_menu_click: bool,
    /// The on-screen pad's buttons as the UI was last told they are held.
    pad_shown: u16,
    /// The language shown: its code and its rules (capitals, lists), made when it was chosen (`lang::select`).
    pub i18n: Rc<crate::lang::I18n>,
    pub scale: Scale,
    /// Present the picture at the display's density (`SAITO_PHYSICAL_PIXELS`).
    pub(crate) sharp: bool,
    /// Optional explicit CPU render density cap from `SAITO_MAX_DENSITY` (at least 1).
    pub(crate) max_density: Option<u32>,
    /// Which surface's image the picture is, and whether one is shown (docs/app.md §1).
    pub(crate) showing: crate::stage::Showing,
    /// Samples a screen played this frame (`Shell::play_samples`), and the ticks that made them.
    pub(crate) own_samples: Vec<[f32; 2]>,
    pub(crate) own_ticks: Option<u32>,
    /// The selected game.
    game: Option<String>,
    /// Each game's look, and the change of game's sweep and cross-fade under way (docs/app.md §10).
    pub(crate) looks: crate::look::Looks,
    /// Whether UI theme switching & `.saitotheme` plugins are unlocked (mainland China IP only).
    pub custom_themes_allowed: bool,
    /// The game the screens were last shown with, once it was ready.
    announced: Option<String>,
    /// The frames the bar has shown the selected game's parts as read, before its runtime is loaded (which
    /// holds the window still: the bar is drawn first).
    runtime_due: u8,
    /// When a rapid step (`L`/`R`, `<`/`>`) lands on an unloaded game, wait briefly before triggering disk/runtime load (`4OK`).
    game_load_due: Option<Instant>,
    /// Timestamp of the last idle background runtime prewarm (`4OK`).
    last_bg_runtime_prewarm: Option<Instant>,
    screen: ScreenId,
    /// Temporary screen-owned menu BGM override (e.g. EXE4.5 build editor Navi theme); takes precedence over menu/submenu BGM while set.
    screen_bgm_override: Option<String>,
    /// The screen shown is still the one before `screen`, leaving (docs/app.md §10).
    swap: Option<Swap>,
    /// Motion is turned down: the player's setting, else the system's.
    reduce_motion: bool,
    flights: i32,
    asks: Vec<Ask>,
    /// Local row being handed from Play to the editor, consumed on the next screen transition.
    pub edit_selection: Option<Box<(crate::builds::store::Listed, crate::builds::store::Build)>>,
    pub(crate) dialog: Option<Asked>,
    picking: Option<Picking>,
    game_picker: Option<GamePickerState>,
    pub(crate) tournament_color_dialog: Option<crate::screens::settings::TournamentColorDialogState>,
    pub(crate) ui_color_dialog: Option<crate::screens::settings::UiColorDialogState>,
    pub battle: Option<Battle>,
    pub(crate) loading: Option<Loading>,
    /// The practice session on, if one is: any screen may start one (`crate::screens::practice::start`).
    pub practice: screens::practice::Shared,
    /// The screenshot pass holds things still: the two cards stay up whatever is ready, the loading bar is
    /// shown at a place of its choosing, and the menu's reel stops on one picture (`still`). Its motion probe
    /// lets things move all the same (`probe_motion`).
    pub hold_cards: bool,
    pub hold_loading: Option<f32>,
    pub still: bool,
    pub probe_motion: bool,
    /// A screen has something running that must keep its time whatever covers the window (a link to another
    /// player, before and between their battles): the app isn't napped while this is set, as it isn't while a
    /// battle runs (`crate::lifecycle::Awake`).
    pub stay_awake: bool,
    /// The app's update: checked for, downloaded and installed at the loading screen as the app starts
    /// (saito-updater).
    pub updates: saito_updater::Updater,
    /// True while a user-initiated check from Settings is running so Checking does not cover Settings with the full loading screen.
    pub manual_update: bool,
    /// Timestamp of the last background update check (polled every 5 minutes outside battles).
    last_bg_update_check: Instant,
    awake: Option<crate::lifecycle::Awake>,
    /// This frame is being drawn (the window's rendering runs it). When the window isn't drawn (minimized,
    /// hidden, covered), a timer runs the frames instead, and no picture is presented in them: there is no
    /// frame to show it in, and the window's OpenGL isn't the thread's.
    pub(crate) drawing: bool,
    /// Ctrl, Alt or the system's key is held (the key is the system's, or a text field's).
    chord: bool,
    /// Ctrl or Cmd/Super is held without Alt (shortcut chords like Undo/Redo).
    primary: bool,
    shift: bool,
    /// The input method is composing in a text field (its keys are its own).
    composing: bool,
    /// The settings aren't written (the screenshot pass changes them as it goes).
    pub keep_nothing: bool,
    /// The Legacy Collection offered to devices nearby, or looked for on a computer nearby (`crate::nearby`).
    pub nearby: crate::nearby::Nearby,
    /// The player's latest cursor position in logical window units (none when off the window).
    cursor_pos: Option<(f32, f32)>,
    /// Releases of captured presses must not reach Slint, including overlapping L+R clicks.
    swallow_mouse_up: Vec<MouseButton>,
    /// True while spectating an online match in `Play`.
    spectating: bool,
    /// True while watching a replay in `Replays`.
    watching_replay: bool,
    /// Temporary portrait/landscape override toggled during the current battle, spectate, or replay session.
    battle_orientation_override: Option<bool>,
    /// Temporary portrait/landscape override toggled inside `TouchLayoutEditor`.
    editor_orientation_override: Option<bool>,
    /// Last orientation lock requested from the mobile OS to avoid redundant JNI calls.
    last_orientation_lock: Option<OrientationLock>,
    /// When the player last did anything: a key or a pad's button pressed, the pointer moved, clicked or
    /// scrolled, a finger on the window. (A replay's viewer shows its controls for a while after it.)
    pub last_input: Option<Instant>,
}

impl Shell {
    pub fn ui(&self) -> AppWindow {
        self.ui.upgrade().expect("the window outlives the app's state")
    }

    /// Something the player waited for has come (the other player at their lobby): the taskbar's button
    /// flashes, or the dock's icon bounces, until the window is brought forward (nothing while it is).
    pub fn call_attention(&self) {
        use i_slint_backend_winit::winit::window::UserAttentionType;
        self.ui().window().with_winit_window(|w| w.request_user_attention(Some(UserAttentionType::Critical)));
    }

    // ---- The screens -------------------------------------------------------------------------------------

    /// The screen shown.
    pub fn screen(&self) -> ScreenId {
        self.screen
    }

    /// Go to a screen.
    pub fn go(&mut self, to: ScreenId) {
        self.asks.push(Ask::Go(to));
    }

    /// A cross-generation room transition needs both a game change and a screen change.
    /// Deliver the selection only after the old screen has released its room.
    #[cfg(any(gp_editor, pon))]
    pub fn switch_room(&mut self, game: String, code: String, action: screens::RoomAction) {
        self.asks.push(Ask::Room { game, code, action });
    }

    #[cfg(any(gp_editor, pon))]
    pub fn return_from_watch(&mut self, game: String, notice: Option<String>) {
        self.asks.push(Ask::WatchReturn { game, notice });
    }

    /// Have the screen shown set its view again.
    pub fn refresh(&mut self) {
        if !self.asks.iter().any(|a| matches!(a, Ask::Refresh)) {
            self.asks.push(Ask::Refresh);
        }
    }

    /// Tell screen `to` that something it asked of another screen was answered: it hears it as a dialog's
    /// answer, `Screen::answered(tag, choice)`, once the screen calling has returned (a row it added to the
    /// practice menu was chosen: `crate::screens::practice`).
    pub fn tell(&mut self, to: ScreenId, tag: &str, choice: usize) {
        self.asks.push(Ask::Tell(to, tag.to_string(), choice));
    }

    /// Leave the app.
    pub fn quit(&mut self) {
        self.asks.push(Ask::Quit);
    }

    // ---- The selected game -------------------------------------------------------------------------------

    /// The selected game's id (`exe6`), whether or not it has loaded.
    pub fn game(&self) -> Option<&str> {
        self.game.as_deref()
    }

    fn first_section(&self, remembered: Option<&str>) -> Option<String> {
        if self.screen == ScreenId::Menu {
            self.games.first_section(remembered)
        } else {
            self.games.first_choice(remembered)
        }
    }

    pub fn pon_section(&self) -> bool {
        cfg!(pon) && matches!(self.game(), Some("exepon" | "exelon"))
    }

    #[cfg(any(gp_editor, pon))]
    pub(crate) fn pon_available(&self, game: &str) -> bool {
        #[cfg(pon)]
        {
            self.games.doja.contains_key(game)
        }
        #[cfg(not(pon))]
        {
            let _ = game;
            false
        }
    }

    pub fn leave_removed_pon(&mut self) {
        if !self.pon_section() {
            return;
        }
        if let Some(next) = self.games.first_section(None) {
            self.select_game(&next);
        } else {
            self.game = None;
            self.settings.game = None;
            self.announced = None;
            let ui = self.ui();
            let view = ui.global::<saito_ui::Shell>();
            view.set_pon_section(false);
            view.set_game("".into());
            view.set_no_games(true);
        }
    }

    fn standalone(&self) -> bool {
        self.gp_section() || self.pon_section()
    }

    pub fn gp_section(&self) -> bool {
        cfg!(gp_editor) && self.game() == Some(EXEGP.game)
    }

    /// The selected game, loaded: its id and what was loaded of it. None while it loads (the loading screen
    /// is up then, and the screen is shown again once it is ready).
    pub fn ready(&self) -> Option<(String, Rc<Ready>)> {
        let id = self.game.clone()?;
        let ready = self.games.ready(&id)?;
        Some((id, ready))
    }

    /// A game's name as shown, in the language shown: the game's own, from its locales (`exe6`: BN6 in English,
    /// EXE6 in Japanese; `saito_content::locale::game_name`), as [`Shell::name_games`] read them. A game whose
    /// locales can't be read is shown by its id, in capitals.
    pub fn game_name(id: &str) -> String {
        GAME_NAMES.with(|names| names.borrow().get(id).cloned()).unwrap_or_else(|| id.to_ascii_uppercase())
    }

    /// Read each game's name in the language shown, for [`Shell::game_name`]: at start-up and when the language
    /// changes. From the content's locales alone (a game whose ROMs aren't found has its name too); the header's name
    /// is told again.
    fn name_games(&self) {
        let ids: Vec<&str> = self.games.list.iter().map(|g| g.id.as_str()).collect();
        Shell::read_game_names(&ids, self.i18n.code);
        if let Some(id) = &self.game {
            self.ui().global::<saito_ui::Shell>().set_game(Shell::game_name(id).into());
        }
    }

    /// Read games `ids`' names in `lang` (for [`Shell::game_name`]), their battle themes' (for
    /// `crate::music::name`) and their backgrounds' (for `crate::backgrounds::name`).
    pub(crate) fn read_game_names(ids: &[&str], lang: &str) {
        let mut names: HashMap<String, String> =
            ids.iter().filter_map(|id| saito_content::locale::game_name(&crate::contents::dir(id)?, id, lang).map(|name| (id.to_string(), name))).collect();
        // Fallback display names for non-playable Legacy Collection Vol. 1 titles (`exe1`, `exe2`)
        // until they have playable content packs with their own `locales/<lang>.toml`.
        for &(extra, _) in saito_extract::EXTRA_BG_GAMES {
            names.entry(extra.to_string()).or_insert_with(|| {
                if extra == "exe45" {
                    "EXE4.5".to_string()
                } else if extra == "exegp" {
                    "EXEGP".to_string()
                } else if lang == "en" {
                    extra.strip_prefix("exe").map_or_else(|| extra.to_ascii_uppercase(), |n| format!("BN{n}"))
                } else {
                    extra.to_ascii_uppercase()
                }
            });
        }
        names.entry(saito_extract::EXEN1B_GAME.to_string()).or_insert_with(|| "EXEN1B".to_string());
        names.entry(saito_extract::EXETM_GAME.to_string()).or_insert_with(|| "EXETM".to_string());
        names.entry(saito_extract::EXEWS_GAME.to_string()).or_insert_with(|| "EXEWS".to_string());
        names.insert("exepon".into(), "EXEPoN".into());
        names.insert("exelon".into(), "EXELoN".into());
        GAME_NAMES.with(|n| *n.borrow_mut() = names);
        crate::music::name_themes(ids.iter().copied(), lang);
        crate::backgrounds::name_backgrounds(ids.iter().copied(), lang);
    }

    /// Where the game can't change (inside a build, a lobby, a replay), its name stays in the header without
    /// its arrows.
    pub fn lock_game(&mut self, locked: bool) {
        if locked {
            self.close_game_picker();
        }
        self.ui().global::<saito_ui::Shell>().set_game_locked(locked);
    }

    fn game_locked(&self) -> bool {
        self.ui().global::<saito_ui::Shell>().get_game_locked()
    }

    fn can_swipe_menu(&self) -> bool {
        let ui = self.ui();
        let shell_ui = ui.global::<saito_ui::Shell>();
        let has_peers = self.game.as_deref().is_some_and(|cur| {
            self.games.sections_in_category(self.screen == ScreenId::Menu, category_of(cur)).len() >= 2
        });
        !self.still
            && !self.nav.grabbed()
            && self.swap.is_none()
            && self.battle.is_none()
            && !self.loading_battle()
            && self.dialog.is_none()
            && self.picking.is_none()
            && self.game_picker.is_none()
            && !self.nav.editing()
            && !shell_ui.get_loading()
            && !shell_ui.get_versus()
            && has_peers
            && !self.game_locked()
    }

    /// Whether `id` is immediately usable without triggering disk extraction or runtime initialization.
    fn is_section_ready(&self, id: &str) -> bool {
        (cfg!(gp_editor) && id == EXEGP.game) || (cfg!(pon) && matches!(id, "exepon" | "exelon")) || self.games.ready(id).is_some()
    }

    /// Whether `id` is actively downloading, extracting, or queued for background runtime prewarm.
    fn is_section_warming(&self, id: &str) -> bool {
        if (cfg!(gp_editor) && id == EXEGP.game) || (cfg!(pon) && matches!(id, "exepon" | "exelon")) {
            return false;
        }
        if self.games.is_loading_runtime(id) {
            return true;
        }
        match self.games.get(id).map(|e| &e.state) {
            Some(State::Loading(_) | State::Downloading(_)) => true,
            Some(State::Ready(_)) if self.games.ready(id).is_none() => self.settings.preload_games.includes(category_of(id)),
            _ => false,
        }
    }

    /// Select a game: it loads if it hasn't, and the screen shown is shown again with it once it is ready. Its
    /// look sweeps in from the right.
    pub fn select_game(&mut self, id: &str) {
        self.select_game_from(id, 1);
    }

    /// [`Shell::select_game`], its look sweeping in from side `from` (-1 the left, 1 the right: the side of the
    /// arrow pressed).
    fn select_game_from(&mut self, id: &str, from: i32) {
        self.select_game_inner(id, from, false);
    }

    fn select_game_inner(&mut self, id: &str, from: i32, debounced: bool) {
        if self.game.as_deref() == Some(id) {
            if !debounced {
                self.flush_game_load_debounce();
            }
            return;
        }
        self.game = Some(id.to_string());
        self.settings.game = Some(id.to_string());
        self.settings.record_recent_game(id);
        self.save_settings();
        if debounced && !self.is_section_ready(id) {
            self.game_load_due = Some(Instant::now() + GAME_SWITCH_DEBOUNCE);
            self.show_section(id, from, false);
        } else {
            self.game_load_due = None;
            self.show_section(id, from, true);
        }
    }

    /// Whether a rapid game-switch debounce is still pending before loading the newly selected game.
    pub(crate) fn game_switch_debouncing(&self) -> bool {
        self.game_load_due.is_some()
    }

    /// Trigger any debounced game load immediately (timer elapsed or user committed an action).
    pub(crate) fn flush_game_load_debounce(&mut self) {
        if self.game_load_due.take().is_none() {
            return;
        }
        let Some(id) = self.game.clone() else { return };
        if !self.standalone() {
            self.games.prefer(&id);
            self.load(&id);
            self.preload_menu_bgm_game();
        }
    }

    fn show_section(&mut self, id: &str, from: i32, start_load: bool) {
        let ui = self.ui();
        let view = ui.global::<saito_ui::Shell>();
        view.set_gp_section(self.gp_section());
        view.set_pon_section(self.pon_section());
        if !self.standalone() && start_load {
            self.games.prefer(id);
            self.load(id);
            self.preload_menu_bgm_game();
        }
        view.set_game(Shell::game_name(id).into());
        self.looks.show(&ui, Some(id), from);
        view.set_no_games(false);
    }

    /// Cycle within the active game's category (`1A`: L/R and `< >` stay inside Mainline / Spin-offs / Minigames).
    pub fn step_game(&mut self, by: i32) {
        if self.game_locked() {
            return;
        }
        let Some(current) = self.game.as_deref() else { return };
        let Some(next) = self.games.cycle_in_category(self.screen == ScreenId::Menu, current, by) else {
            return;
        };
        self.select_game_inner(&next, by.signum(), true);
    }

    /// Update the background preloading policy and persist it (`4OK`).
    pub fn set_preload_games(&mut self, pref: PreloadGamesPref) {
        if self.settings.preload_games == pref {
            return;
        }
        self.settings.preload_games = pref;
        self.save_settings();
        self.refresh_game_picker_status();
    }

    /// The loading screen's note where no game can be played for want of content: none published for this line
    /// yet, or none could be downloaded.
    fn show_no_content(&self, shell: &saito_ui::Shell) {
        let missing = self.games.no_content();
        shell.set_no_content(missing.is_some());
        shell.set_unpublished(missing == Some(true));
        shell.set_incomplete(self.games.incomplete().map(Shell::game_name).unwrap_or_default().into());
    }

    /// Game `game` plays its newest content in the store from now (the other player's, downloaded for an online
    /// match: `screens::play`), loaded again at once, behind the bar. False if that is the content it plays.
    pub fn play_newest(&mut self, game: &str) -> bool {
        if !self.games.retarget(game) {
            return false;
        }
        if self.game.as_deref() == Some(game) {
            self.announced = None;
        }
        self.name_games();
        true
    }

    /// Game `game` loaded again at once, behind the bar, on its newest content in the store and the background
    /// pool as the store has it now (every game's newest, taken for an online match whose backgrounds differ:
    /// `screens::play`), whether or not its own content changed.
    pub fn reload_game(&mut self, game: &str) {
        self.games.reload(game);
        if self.game.as_deref() == Some(game) {
            self.announced = None;
        }
        self.name_games();
    }

    /// The main menu shows with nothing over it (`screens::menu`): a loaded game whose newer content arrived plays
    /// it from now on (`Games::apply_arrived`), loaded again when it is next shown (the selected one at once, behind
    /// the bar).
    pub fn content_at_menu(&mut self) {
        if self.dialog.is_some() || self.battle.is_some() {
            return;
        }
        let changed = self.games.apply_arrived();
        if changed.is_empty() {
            return;
        }
        if self.game.as_ref().is_some_and(|g| changed.contains(g)) {
            self.announced = None;
        }
        self.name_games();
    }

    /// Start loading a game on its thread.
    fn load(&mut self, id: &str) {
        self.games.load(id, self.i18n.code, |id, step| {
            crate::with_app(|app| {
                let done = matches!(step, crate::games::Step::Done(_));
                app.shell.games.step(&id, step);
                if done {
                    app.shell.sync_menu_bgm();
                    app.shell.refresh_game_picker_status();
                }
            });
        });
    }

    /// Start loading another game's disk assets at background priority for speculative prewarm or cross-game menus (`S-405`).
    fn load_background(&mut self, id: &str) {
        self.games.load_background(id, self.i18n.code, |id, step| {
            crate::with_app(|app| {
                let done = matches!(step, crate::games::Step::Done(_));
                app.shell.games.step(&id, step);
                if done {
                    app.shell.last_bg_runtime_prewarm = Some(Instant::now());
                    app.shell.sync_menu_bgm();
                    app.shell.refresh_game_picker_status();
                }
            });
        });
    }

    /// Start building `id`'s Luau runtime off the UI thread (`S-405`).
    fn prewarm_runtime(&mut self, id: &str, background: bool) -> bool {
        self.games.prewarm_runtime(id, background, move |id, content, result| {
            crate::with_app(|app| {
                let aborted = result.is_none();
                app.shell.games.finish_runtime(&id, &content, result);
                if background {
                    app.shell.last_bg_runtime_prewarm = Some(Instant::now());
                } else if aborted && app.shell.game.as_deref() == Some(id.as_str()) {
                    // Foreground worker aborted (e.g. Web Worker failed to start): fall back synchronously.
                    app.shell.games.load_runtime(&id);
                }
                app.shell.refresh_game_picker_status();
            });
        })
    }

    /// Set or clear a temporary screen-owned menu BGM override (e.g. EXE4.5 build editor Navi theme),
    /// immediately syncing playback when the override changes.
    pub fn set_screen_bgm_override(&mut self, key: Option<String>) {
        if self.screen_bgm_override != key {
            self.screen_bgm_override = key;
            self.sync_menu_bgm();
        }
    }

    /// Effective menu BGM key for the currently selected game and screen (`S-144`).
    ///
    /// When a screen-level override is active (such as the EXE4.5 build editor's Navi theme),
    /// it takes precedence over configured menu/submenu BGM. Otherwise, when `settings.split_menu_bgm`
    /// is enabled and the user is on a secondary screen (`screen != ScreenId::Menu`), resolves the
    /// per-game submenu override or falls back to that game's default Internet BGM (`default_submenu_bgm_key`).
    pub fn active_menu_bgm(&self) -> Option<String> {
        if let Some(key) = &self.screen_bgm_override {
            return Some(key.clone());
        }
        let game = self.game.as_deref()?;
        if self.gp_section() {
            if self.settings.split_menu_bgm && self.screen != ScreenId::Menu {
                return Some(
                    self.settings
                        .submenu_bgm_for(game)
                        .unwrap_or("exegp/program-deck")
                        .to_string(),
                );
            }
            return Some(
                self.settings
                    .menu_bgm_for(game)
                    .unwrap_or(if self.screen == ScreenId::Gp {
                        "exegp/program-deck"
                    } else {
                        "exegp/player-select"
                    })
                    .to_string(),
            );
        }
        if self.settings.split_menu_bgm && self.screen != ScreenId::Menu {
            Some(crate::music::effective_submenu_bgm_key(game, self.settings.submenu_bgm_for(game)))
        } else {
            self.settings.menu_bgm_for(game).map(str::to_string)
        }
    }

    /// Start loading the game that provides the active game's custom main-menu BGM in parallel
    /// with the active game so custom menu music starts promptly without falling back to the
    /// default title theme first (`S-147`).
    pub fn preload_menu_bgm_game(&mut self) {
        let Some(key) = self.active_menu_bgm() else { return };
        let Some((bgm_game, _)) = crate::music::parse_track_key(&key) else { return };
        if self.games.get(bgm_game).is_some_and(|e| matches!(e.state, State::NotLoaded)) {
            let bgm_game = bgm_game.to_string();
            self.load(&bgm_game);
        }
    }

    /// Apply the user's configured per-game menu / submenu BGM (`settings.menu_bgms`, `settings.submenu_bgms`,
    /// `S-135`, `S-144`, `S-147`), holding default title music while the target track's source game is actively
    /// loading, and falling back gracefully to `title-screen` if unset or unavailable.
    pub fn sync_menu_bgm(&mut self) {
        let Some(key) = self.active_menu_bgm() else {
            self.sound.set_custom_menu_pending(false);
            self.sound.set_custom_menu_music(None, None);
            return;
        };
        if let Some(theme) = crate::music::resolve_menu_bgm(&self.games, &key) {
            if let saito_audio::AudioBank::Gcn(ref bank) = theme.bank {
                let song_id = saito_audio::gcn::SongId(theme.song);
                match bank.load_state(song_id) {
                    saito_audio::gcn::TrackLoadState::Loaded => {}
                    saito_audio::gcn::TrackLoadState::Failed => {
                        self.sound.set_custom_menu_pending(false);
                        self.sound.set_custom_menu_music(None, None);
                        return;
                    }
                    saito_audio::gcn::TrackLoadState::Unloaded => {
                        let bank = bank.clone();
                        let started = saito_threads::spawn("preloading EXETM menu bgm", move || {
                            let _ = bank.preload(song_id);
                            let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| app.shell.sync_menu_bgm()));
                        });
                        if started.is_ok() {
                            self.sound.set_custom_menu_pending(true);
                            self.sound.set_custom_menu_music(None, None);
                        } else {
                            self.sound.set_custom_menu_pending(false);
                            self.sound.set_custom_menu_music(None, None);
                        }
                        return;
                    }
                }
            }
            self.sound.set_custom_menu_pending(false);
            self.sound.set_custom_menu_music(Some(&key), Some(theme));
            return;
        }
        let still_loading = crate::music::parse_track_key(&key)
            .and_then(|(bgm_game, _)| self.games.get(bgm_game))
            .is_some_and(|e| {
                matches!(
                    e.state,
                    State::Downloading(_) | State::Reading | State::AwaitingRoms | State::NotLoaded | State::Loading(_)
                )
            });
        if still_loading {
            self.preload_menu_bgm_game();
            self.sound.set_custom_menu_pending(true);
            self.sound.set_custom_menu_music(None, None);
        } else {
            self.sound.set_custom_menu_pending(false);
            self.sound.set_custom_menu_music(None, None);
        }
    }

    /// Say that no Legacy Collection is found to read a game's ROMs from, or that the one found lacks some of its
    /// ROMs (`why`: `UserError::NoLegacyCollection`, `UserError::IncompleteCollection`): the error's
    /// dialog, with the way to choose the collection's folder (`App::choose_source`).
    pub fn ask_for_source(&mut self, why: UserError) {
        let ui = self.ui();
        let (title, message) = why.dialog(&ui);
        let errors = ui.global::<saito_ui::Errors>();
        let buttons = vec![button(&errors.invoke_choose_folder(), ButtonKind::Main), button(&errors.invoke_ok(), ButtonKind::Normal)];
        self.sound.play(Cue::Refused);
        self.open_dialog(Dialog { tag: SOURCE, title, message, buttons, focus: 0, cancel: 1 }, None, true);
    }

    // ---- The settings and the language -------------------------------------------------------------------

    /// The player's name: kept, and shown where the shell shows it.
    pub fn set_name(&mut self, name: &str) {
        self.settings.name = crate::settings::clean_name(name);
        self.ui().global::<saito_ui::Shell>().set_player(self.settings.name.as_str().into());
        self.save_settings();
    }

    /// True when the local recovery code is already bound to a different registry origin than `origin`.
    pub fn has_recovery_code_for_other_origin(&self, origin: &str) -> bool {
        !self.settings.name_recovery_code.is_empty()
            && !self.settings.name_recovery_origin.is_empty()
            && self.settings.name_recovery_origin != origin
    }

    /// True when the player has a confirmed unique ID registration on the currently configured signaling server.
    pub fn has_registered_recovery_code_for_current_server(&self) -> bool {
        if crate::moderation::is_safe_default(&self.settings.name) {
            return false;
        }
        if crate::moderation::canonicalize_recovery_code(&self.settings.name_recovery_code).is_none() {
            return false;
        }
        let Some(base) = crate::replays::feed::server_http_base(&self.settings.signaling_server) else {
            return false;
        };
        let Some(origin) = crate::moderation::registry_origin(&base) else {
            return false;
        };
        !self.settings.name_recovery_origin.is_empty() && self.settings.name_recovery_origin == origin
    }

    /// Ensure the player has a canonical local 2FA-style recovery code for `origin` (persisted before the
    /// network call so a mid-flight crash cannot lose a newly claimed code), refusing to reuse or overwrite
    /// a code bound to a different server origin. Returns `Ok(Some((code, freshly_generated)))`, `Ok(None)`
    /// when a different origin owns the existing code, or `Err` if OS randomness is unavailable.
    pub fn ensure_name_recovery_code_for_origin(&mut self, origin: &str) -> Result<Option<(String, bool)>, String> {
        if self.has_recovery_code_for_other_origin(origin) {
            return Ok(None);
        }
        if let Some(code) = crate::moderation::canonicalize_recovery_code(&self.settings.name_recovery_code) {
            if self.settings.name_recovery_code != code {
                self.settings.name_recovery_code = code.clone();
                self.save_settings();
            }
            return Ok(Some((code, self.settings.name_recovery_origin.is_empty())));
        }
        let code = crate::moderation::generate_recovery_code()?;
        self.settings.name_recovery_code = code.clone();
        self.settings.name_recovery_origin.clear();
        self.save_settings();
        Ok(Some((code, true)))
    }

    /// Confirm that `code` is actively registered on `origin` (and clear any pending rotation).
    pub fn confirm_name_recovery_registration(&mut self, code: &str, origin: &str) {
        self.settings.name_recovery_code = crate::moderation::sanitize_loaded_recovery_code(code);
        self.settings.name_recovery_origin = crate::moderation::registry_origin(origin).unwrap_or_default();
        self.settings.name_recovery_pending.clear();
        self.save_settings();
    }

    /// Clear confirmed registration metadata (after a confirmed release back to `"Player"`).
    pub fn clear_name_recovery_registration(&mut self) {
        self.settings.name_recovery_origin.clear();
        self.settings.name_recovery_pending.clear();
        self.save_settings();
    }

    /// Durably persist a replacement code before calling `/api/name/rotate` so interrupted rotations can recover.
    pub fn set_pending_recovery_rotation(&mut self, new_code: &str) {
        self.settings.name_recovery_pending = crate::moderation::sanitize_loaded_recovery_code(new_code);
        self.save_settings();
    }

    /// Clear a pending rotation that was definitely rejected or already reconciled.
    pub fn clear_pending_recovery_rotation(&mut self) {
        if !self.settings.name_recovery_pending.is_empty() {
            self.settings.name_recovery_pending.clear();
            self.save_settings();
        }
    }

    /// The battle's music the player picked (`crate::music`), for this visit to Practice
    /// (`screens::practice::Visit`): Practice's own sessions play it (`BattleMusic::Picked`).
    pub fn battle_music(&self) -> crate::music::Music {
        self.practice.visit.music.clone()
    }

    /// Pick the battle's music, for the rest of this visit to Practice and the next battle the shell makes ready
    /// (a battle running goes on with what it has: `crate::music::retheme` changes it).
    pub fn set_battle_music(&mut self, music: &crate::music::Music) {
        self.practice.visit.music = music.clone();
    }

    /// Keep the settings as they are now.
    pub fn save_settings(&self) {
        let _ = self.try_save_settings();
    }

    /// Persist settings and report whether writing succeeded (used before deleting superseded managed files).
    pub fn try_save_settings(&self) -> Result<(), String> {
        if self.keep_nothing {
            return Ok(());
        }
        self.settings.save().map_err(|why| {
            crate::errors::log("keeping the settings", &why);
            why.to_string()
        })
    }

    /// Show the app and the battle in the language `code`: the app's strings from its catalog at once, the
    /// content's names from its strings table once each game's are loaded (on a thread: the screens are shown
    /// again then).
    pub fn set_language(&mut self, code: &'static str) {
        self.i18n = crate::lang::select(&self.ui(), code);
        self.name_games();
        self.games.load_language(code, |id, lang, graphics| {
            crate::with_app(move |app| {
                app.shell.games.language(&id, &lang, graphics);
                if app.shell.i18n.code == lang {
                    app.shell.show_language();
                }
            })
        });
        self.show_language();
    }

    /// Switch the active UI theme (`pet-hd` or a user `.saitotheme` ID) live.
    pub fn set_ui_theme(&mut self, id: &str) {
        if !self.custom_themes_allowed {
            return;
        }
        let ui = self.ui();
        let current = self.game.clone();
        self.looks.set_theme(&ui, id, current.as_deref());
        self.settings.ui_theme = self.looks.theme_id().to_string();
        self.save_settings();
    }

    /// Apply the current UI color, per-game overrides, and surface tone settings to `Looks` (`S-279`, `S-302`).
    pub fn apply_ui_color_settings(&mut self, preview_game: Option<&str>, save: bool) {
        let ui = self.ui();
        let target_game = preview_game.map(str::to_string).or_else(|| self.game.clone());
        let cfg = self.settings.ui_color_config();
        self.looks.set_ui_color_config(&ui, cfg, target_game.as_deref());
        if save {
            self.save_settings();
        }
    }

    /// Toggle the Legacy Collection animated menu backdrop video (S-279).
    pub fn set_animated_backdrop(&mut self, enabled: bool) {
        let ui = self.ui();
        let source = if self.still { None } else { self.games.backdrop_source() };
        self.looks.set_animated_backdrop(&ui, enabled, source);
        self.settings.animated_backdrop = enabled;
        self.save_settings();
    }

    /// Toggle whether the animated backdrop keeps playing during battles instead of pausing (`S-311`).
    pub fn set_animated_backdrop_in_battle(&mut self, enabled: bool) {
        self.settings.animated_backdrop_in_battle = enabled;
        self.save_settings();
    }

    /// Apply a mainland China region verdict for custom UI themes.
    ///
    /// Uses a soft override: when disallowed, forces `pet-hd` at runtime and hides theme UI without
    /// overwriting `settings.ui_theme` on disk, so mainland users recover their saved theme once
    /// verified again.
    pub fn apply_custom_themes_allowed(&mut self, allowed: bool) {
        self.custom_themes_allowed = allowed;
        let ui = self.ui();
        ui.global::<saito_ui::SettingsView>().set_custom_themes_allowed(allowed);
        let target = if allowed { self.settings.ui_theme.as_str() } else { crate::themes::DEFAULT_THEME };
        if self.looks.theme_id() != target {
            let current = self.game.clone();
            self.looks.set_theme(&ui, target, current.as_deref());
        }
        if allowed && self.settings.ui_theme != self.looks.theme_id() {
            self.settings.ui_theme = self.looks.theme_id().to_string();
            self.save_settings();
        }
        if !allowed {
            if self.picking.as_ref().is_some_and(|p| p.key.id == "set.ui-theme") {
                self.close_picker();
            }
            if self.nav.focused().is_some_and(|k| k.id == "set.ui-theme" || k.id == "set.ui-theme-import") {
                self.nav.focus("set.picture", 0);
            }
        }
        if self.screen == ScreenId::Settings {
            self.refresh();
        }
    }

    /// The graphics enhancements, kept in the settings: a battle being played is drawn with them from its next
    /// frame (its text by the game's font, or the frames' own), its picture fitted again (its size and density
    /// are theirs: `stage::fit`); one being made ready is made with them.
    pub fn set_enhancements(&mut self, enhancements: Enhancements) {
        self.apply_enhancements(enhancements, true);
    }

    /// Enhancements actually applied to live battle rendering (accounting for `performance_mode`).
    pub fn effective_enhancements(&self) -> Enhancements {
        self.settings.effective_enhancements()
    }

    /// Active CPU render density cap from `SAITO_MAX_DENSITY` and/or `performance_mode`.
    pub fn density_cap(&self) -> Option<u32> {
        match (self.max_density, self.settings.performance_mode) {
            (Some(env_cap), true) => Some(env_cap.min(crate::stage::PERFORMANCE_MAX_DENSITY)),
            (Some(env_cap), false) => Some(env_cap),
            (None, true) => Some(crate::stage::PERFORMANCE_MAX_DENSITY),
            (None, false) => None,
        }
    }

    /// Toggle Performance mode for handhelds and low-power CPUs.
    pub fn set_performance_mode(&mut self, enabled: bool) {
        self.settings.performance_mode = enabled;
        self.ui().global::<Theme>().set_performance_mode(enabled);
        self.save_settings();
        if let Some(b) = &mut self.battle
            && let Some(ready) = self.games.ready(&b.game)
        {
            let effective = self.settings.effective_enhancements();
            let font = ready.loaded.font_in(self.i18n.code).filter(|_| effective.wants_font());
            b.stage.player.set_enhancements(effective, font);
            b.stage.surface.stale = true;
        }
    }

    /// Update rendering enhancements on settings and any active battle renderer,
    /// optionally deferring disk persistence during continuous color-picker drags.
    pub fn apply_enhancements(&mut self, enhancements: Enhancements, save: bool) {
        self.settings.set_enhancements(enhancements);
        if save {
            self.save_settings();
        }
        if let Some(b) = &mut self.battle
            && let Some(ready) = self.games.ready(&b.game)
        {
            let effective = self.settings.effective_enhancements();
            let font = ready.loaded.font_in(self.i18n.code).filter(|_| effective.wants_font());
            b.stage.player.set_enhancements(effective, font);
            b.stage.surface.stale = true;
        }
    }

    /// The battle and the screen shown, in the language as far as it is loaded.
    pub(crate) fn show_language(&mut self) {
        if let Some(b) = &mut self.battle
            && let Some(ready) = self.games.ready(&b.game)
        {
            b.stage.player.set_language(&ready.graphics(self.i18n.code));
            b.stage.player.set_font(ready.loaded.font_in(self.i18n.code));
            b.stage.surface.stale = true;
        }
        self.refresh();
    }

    /// The Music and Sound effects levels, each 0 to 100: the menus' and the title music's, and the battle's
    /// own music and effects (a screen with a replay's viewer gives it `sound.battle_levels()` itself).
    pub fn set_sound_levels(&mut self, music: u32, effects: u32) {
        self.sound.set_levels(music, effects);
        let (music, effects) = self.sound.battle_levels();
        if let Some(b) = &mut self.battle {
            let music = if b.music == crate::battle::BattleMusic::None { 0.0 } else { music };
            b.stage.player.set_sound_levels(music, effects);
        }
    }

    pub fn set_landscape_touch_pad(&mut self, on: bool) {
        self.settings.landscape_touch_pad = on;
        self.save_settings();
        self.ui().global::<saito_ui::Shell>().set_landscape_pad(on);
        if !on {
            self.touch.forget();
            self.show_pad();
        }
    }

    pub fn apply_touch_pad_layout(&self) {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_portrait_pad_layout(to_ui_pad_layout(&self.settings.touch_pad_layout.portrait));
        shell.set_landscape_pad_layout(to_ui_pad_layout(&self.settings.touch_pad_layout.landscape));
    }

    pub fn set_hide_landscape_status_bar(&mut self, hide: bool) {
        self.settings.hide_landscape_status_bar = hide;
        self.save_settings();
        #[cfg(target_os = "android")]
        crate::activity::set_hide_landscape_status_bar(hide);
    }

    pub fn set_search_match_description(&mut self, on: bool) {
        self.settings.search_match_description = on;
        self.save_settings();
        self.ui().global::<saito_ui::Shell>().set_search_match_description(on);
    }

    pub fn set_search_fuzzy_multilang(&mut self, on: bool) {
        self.settings.search_fuzzy_multilang = on;
        self.save_settings();
        self.ui().global::<saito_ui::Shell>().set_search_fuzzy_multilang(on);
    }

    pub fn set_folder_merge_codes(&mut self, on: bool) {
        self.settings.folder_merge_codes = on;
        self.save_settings();
        self.ui().global::<saito_ui::Shell>().set_folder_merge_codes(on);
    }

    pub fn in_battle_view(&self) -> bool {
        self.battle.as_ref().is_some_and(|b| b.full)
            || self.loading.as_ref().is_some_and(Loading::is_fullscreen_battle)
            || self.spectating
            || self.watching_replay
            || self.gp_in_battle
    }

    pub fn apply_orientation(&mut self) {
        let in_battle = self.in_battle_view();
        if !in_battle {
            self.battle_orientation_override = None;
        }
        let override_landscape = self.editor_orientation_override.or(self.battle_orientation_override);
        let lock = resolve_orientation(self.settings.screen_orientation, in_battle, override_landscape);
        if self.last_orientation_lock != Some(lock) {
            self.last_orientation_lock = Some(lock);
            #[cfg(target_os = "android")]
            crate::activity::set_screen_orientation(lock);
        }
    }

    pub fn set_screen_orientation(&mut self, pref: ScreenOrientation) {
        self.settings.screen_orientation = pref;
        self.battle_orientation_override = None;
        self.save_settings();
        self.apply_orientation();
    }

    pub fn toggle_battle_orientation(&mut self) {
        let currently_landscape = self.battle_orientation_override.unwrap_or(!self.scale.phone);
        self.battle_orientation_override = Some(!currently_landscape);
        self.touch.forget();
        self.show_pad();
        self.apply_orientation();
    }

    pub fn set_spectating(&mut self, active: bool) {
        if self.spectating != active {
            self.spectating = active;
            self.apply_orientation();
        }
    }

    pub fn set_watching_replay(&mut self, active: bool) {
        if self.watching_replay != active {
            self.watching_replay = active;
            self.apply_orientation();
        }
    }

    pub fn set_gp_in_battle(&mut self, active: bool) {
        if self.gp_in_battle != active {
            self.touch.forget();
            self.show_pad();
            self.gp_in_battle = active;
            self.apply_orientation();
        }
    }

    pub fn toggle_editor_orientation(&mut self) {
        let currently_landscape = self.editor_orientation_override.unwrap_or(!self.scale.phone);
        self.editor_orientation_override = Some(!currently_landscape);
        self.apply_orientation();
    }

    pub fn clear_editor_orientation(&mut self) {
        if self.editor_orientation_override.take().is_some() {
            self.apply_orientation();
        }
    }

    pub fn check_updates_now(&mut self, manual: bool) {
        #[cfg(gp_editor)]
        if self.gp_blocks_restart() {
            return;
        }
        if self.updates.check_now() {
            self.manual_update = manual;
            if manual {
                let ui = self.ui();
                let view = ui.global::<saito_ui::SettingsView>();
                let note = view.get_update_checking_note();
                view.set_update_note(note);
            }
        }
    }

    pub fn apply_update_prompt(&mut self) {
        #[cfg(gp_editor)]
        if self.gp_blocks_restart() {
            return;
        }
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_update_prompt_title("".into());
        shell.set_update_prompt_version("".into());
        shell.set_update_prompt_summary("".into());
        shell.set_update_prompt_action("".into());
        self.updates.apply_prompted();
    }

    pub fn dismiss_update_prompt(&mut self) {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_update_prompt_title("".into());
        shell.set_update_prompt_version("".into());
        shell.set_update_prompt_summary("".into());
        shell.set_update_prompt_action("".into());
        self.updates.dismiss_prompt();
    }

    /// Tell the UI which of the on-screen pad's buttons are held, if that changed: it draws them pressed.
    pub(crate) fn show_pad(&mut self) {
        let held = self.touch.held();
        if held != self.pad_shown {
            self.pad_shown = held;
            let buttons: Vec<bool> = (0..16).map(|bit| held & 1 << bit != 0).collect();
            self.ui().global::<saito_ui::Shell>().set_pad_held(ModelRc::new(VecModel::from(buttons)));
        }
    }

    /// The battle's buttons bound anew: kept, and told to the hints.
    pub fn set_bindings(&mut self, bindings: Bindings) {
        self.settings.set_bindings(&bindings);
        self.bindings = bindings;
        self.keys.release();
        self.save_settings();
        self.show_bindings();
    }

    fn show_bindings(&self) {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_key_l(bind_cap(self.bindings.key(keys::L)).into());
        shell.set_key_r(bind_cap(self.bindings.key(keys::R)).into());
        // (The keys that confirm and go back are Enter and Esc; the pad's, the buttons bound to A and B.)
        shell.set_key_a("Enter".into());
        shell.set_key_b("Esc".into());
        shell.set_pad_a(crate::input::pad_face(self.bindings.confirm_button()));
        shell.set_pad_b(crate::input::pad_face(self.bindings.back_button()));
        shell.set_pad_delete(crate::input::pad_face(self.bindings.delete_button()));
    }

    /// Whether the latest mouse cursor position lies inside the displayed battle picture (in logical units).
    pub(crate) fn in_battle_picture(&self) -> bool {
        let Some((cx, cy)) = self.cursor_pos else { return false };
        let ui = self.ui();
        let s = ui.global::<saito_ui::Shell>();
        let x0 = s.get_safe_left() + s.get_picture_room_x() + s.get_picture_x();
        let y0 = s.get_safe_top() + s.get_picture_room_y() + s.get_picture_y();
        let (w, h) = (s.get_picture_width(), s.get_picture_height());
        w > 0.0 && h > 0.0 && cx >= x0 && cx < x0 + w && cy >= y0 && cy < y0 + h
    }

    // ---- Motion ------------------------------------------------------------------------------------------

    /// Whether motion is turned down (the player's Reduce motion, else the system's).
    pub fn reduces_motion(&self) -> bool {
        self.reduce_motion
    }

    /// Turn motion down or up, and keep the choice.
    pub fn set_reduce_motion(&mut self, reduce: bool) {
        self.settings.reduce_motion = Some(reduce);
        self.save_settings();
        self.apply_motion();
    }

    /// Tell the UI whether things move: not with motion turned down, and not in the screenshot pass (where not
    /// even what Reduce motion keeps does: the jack-in's fade).
    pub(crate) fn apply_motion(&mut self) {
        self.reduce_motion = self.settings.reduce_motion.unwrap_or_else(crate::settings::system_reduces_motion);
        let ui = self.ui();
        let theme = ui.global::<Theme>();
        theme.set_motion(if self.still { self.probe_motion } else { !self.reduce_motion });
        theme.set_still(self.still && !self.probe_motion);
    }

    /// Have something fly over the layout from one control to another (a chip from its library row to its
    /// slot): `image` at 16 by 16 with `text` beside it, for the theme's `settle`. Each is a control's name and
    /// index; nothing flies if either isn't on screen.
    pub fn fly(&mut self, from: (&str, i32), to: (&str, i32), image: slint::Image, text: &str) {
        let registry = self.nav.registry();
        let registry = registry.borrow();
        let (Some(a), Some(b)) = (registry.rect(&Key::new(from.0, from.1)), registry.rect(&Key::new(to.0, to.1))) else { return };
        let ui = self.ui();
        let fx = ui.global::<saito_ui::Fx>();
        fx.set_fly_from_x(a.x + 8.0);
        fx.set_fly_from_y(a.y + (a.h - 20.0) / 2.0);
        fx.set_fly_to_x(b.x + 8.0);
        fx.set_fly_to_y(b.y + (b.h - 20.0) / 2.0);
        fx.set_fly_image(image);
        fx.set_fly_text(text.into());
        self.flights += 1;
        fx.set_fly_seq(self.flights);
    }

    /// A screen is leaving (docs/app.md §10): the screen shown is still the one before.
    pub(crate) fn leaving(&self) -> bool {
        self.swap.is_some()
    }

    /// The screen that was leaving has left (or is cut short): the next is shown.
    fn finish_swap(&mut self) {
        let Some(swap) = self.swap.take() else { return };
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        // (What is made next is made at rest: not leaving.)
        shell.set_leaving(false);
        match swap.to {
            Swapped::Screen(to) => shell.set_screen(to.view()),
            Swapped::Page(open) => ui.global::<saito_ui::RulesetView>().set_open(open),
        }
        self.nav.hold(false);
    }

    /// The ruleset's page opens over the screen shown (`open`), or closes off it, exactly as a screen is gone to (the
    /// user: "the transition is so weird, it doesn't seem to be the same as the other transitions"): what is shown
    /// leaves first, its body sliding and fading for the theme's `leave`, the header and the footer staying; then the
    /// page, or the screen under it, is made anew (app.slint), its title wiping in and its parts arriving. Both ways
    /// go as the lobby and the build editor go to each other: Back's way is the main menu's alone.
    pub fn swap_page(&mut self, open: bool) {
        // (A screen that was still leaving is gone at once.)
        self.finish_swap();
        let ui = self.ui();
        let leave = ui.global::<Theme>().get_leave();
        if leave > 0 {
            ui.global::<saito_ui::Shell>().set_leaving(true);
            self.nav.hold(true);
            self.swap = Some(Swap { to: Swapped::Page(open), at: Instant::now() + std::time::Duration::from_millis(leave as u64) });
        } else {
            ui.global::<saito_ui::RulesetView>().set_open(open);
        }
    }

    // ---- Dialogs and lists of choices --------------------------------------------------------------------

    /// Ask the player something: the screen shown hears the answer (`Screen::answered`).
    pub fn ask(&mut self, dialog: Dialog) {
        let owner = Some(self.battle.as_ref().map_or(self.screen, |b| b.owner));
        self.open_dialog(dialog, owner, false);
    }

    pub(crate) fn open_dialog(&mut self, dialog: Dialog, owner: Option<ScreenId>, shake: bool) {
        self.finish_swap();
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        self.close_picker();
        self.close_game_picker();
        shell.set_dialog_title(dialog.title.as_str().into());
        shell.set_dialog_message(dialog.message.as_str().into());
        shell.set_dialog_buttons(ModelRc::new(VecModel::from(dialog.buttons)));
        shell.set_dialog_shake(shake);
        shell.set_dialog_bar(false);
        shell.set_dialog(true);
        self.dialog = Some(Asked { tag: dialog.tag, owner, cancel: dialog.cancel });
        self.keys.release();
        self.nav.close("dialog.");
        self.nav.open("dialog.", Key::new("dialog.button", dialog.focus as i32));
    }

    /// Say that something failed, in the player's words: a dialog with one button. What the code said of it
    /// is the caller's to log (`crate::errors::log`).
    pub fn fail(&mut self, error: UserError) {
        let ui = self.ui();
        let (title, message) = error.dialog(&ui);
        let ok = ui.global::<saito_ui::Errors>().invoke_ok();
        self.sound.play(Cue::Refused);
        self.open_dialog(Dialog { tag: "", title, message, buttons: vec![button(&ok, ButtonKind::Main)], focus: 0, cancel: 0 }, None, true);
    }

    /// As [`Shell::fail`], with the screen's own button (BACK TO PLAY) and the answer told to it by `tag`.
    pub fn fail_with(&mut self, error: UserError, tag: &'static str, button_text: &str) {
        let (title, message) = error.dialog(&self.ui());
        self.sound.play(Cue::Refused);
        let owner = Some(self.battle.as_ref().map_or(self.screen, |b| b.owner));
        self.open_dialog(Dialog { tag, title, message, buttons: vec![button(button_text, ButtonKind::Main)], focus: 0, cancel: 0 }, owner, true);
    }

    /// Change the shell's own dialog in place, if the one up is tagged as `dialog` is (no arrival again): its words,
    /// its buttons, the one focused and the one Esc presses.
    pub(crate) fn change_dialog(&mut self, dialog: Dialog) {
        if !self.dialog_is(dialog.tag) {
            return;
        }
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_dialog_title(dialog.title.as_str().into());
        shell.set_dialog_message(dialog.message.as_str().into());
        shell.set_dialog_buttons(ModelRc::new(VecModel::from(dialog.buttons)));
        self.dialog = Some(Asked { tag: dialog.tag, owner: None, cancel: dialog.cancel });
        self.keys.release();
        self.nav.close("dialog.");
        self.nav.open("dialog.", Key::new("dialog.button", dialog.focus as i32));
    }

    /// The bar under the shell's own dialog `tag`'s message, if it is up: how far (0 to 1), or none.
    pub(crate) fn dialog_progress(&self, tag: &str, progress: Option<f32>) {
        if !self.dialog_is(tag) {
            return;
        }
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_dialog_bar(progress.is_some());
        shell.set_dialog_progress(progress.unwrap_or(0.0));
    }

    /// Whether the dialog up is the shell's own, tagged `tag`.
    pub(crate) fn dialog_is(&self, tag: &str) -> bool {
        self.dialog.as_ref().is_some_and(|asked| asked.owner.is_none() && asked.tag == tag)
    }

    pub(crate) fn close_dialog(&mut self) -> Option<Asked> {
        let asked = self.dialog.take()?;
        self.ui().global::<saito_ui::Shell>().set_dialog(false);
        self.nav.close("dialog.");
        Some(asked)
    }

    /// Open a select's choices as a list by it (on a phone, a sheet from the bottom): `id` and `index` are the
    /// select's own, and the screen hears the choice as `Screen::choose(id, index, choice)`. The list shows as
    /// many rows as it has, up to [`PICKER_ROWS`] and to what the window has room for by the select; more
    /// scroll, the chosen one in view as it opens.
    pub fn pick(&mut self, id: &str, index: i32, options: Vec<String>, chosen: usize) {
        let by = self.rect_of(&Key::new(id, index));
        self.open_picker(Key::new(id, index), by, options, Look::Select, chosen as i32);
    }

    /// Open a menu of actions (Play's build menu) as a select's list, by the control `at` (its ⋯ button, or the
    /// row a right click opened it on), [`MENU_WIDTH`] wide with its right edge at `at`'s: the screen hears the
    /// choice as `Screen::choose(id, index, choice)`. The rows from `apart` on are set apart under a line, in the
    /// error color (DELETE). No row is marked; the cursor starts on the first.
    pub fn pick_menu(&mut self, id: &str, index: i32, at: &Key, options: Vec<String>, apart: Option<usize>) {
        let by = self.rect_of(at);
        self.open_picker(Key::new(id, index), by, options, Look::Menu { apart, under: false, width: MENU_WIDTH }, -1);
    }

    /// Open a menu whose rows have marks (the replay viewer's ⋯: `saito_ui::PickMark`), by the control `at` with its
    /// right edge at `at`'s (over it where there is more room), [`MARKED_WIDTH`] wide: a check by a switch that is on
    /// or the one chosen of a set, a line over the first of a group, and dim the rows that can't be chosen now, which
    /// are refused with the menu staying open. Else as [`Shell::pick_menu`].
    pub fn pick_marked(&mut self, id: &str, index: i32, at: &Key, rows: Vec<(String, saito_ui::PickMark)>) {
        let by = self.rect_of(at);
        let (options, marks): (Vec<String>, Vec<saito_ui::PickMark>) = rows.into_iter().unzip();
        self.open_picker(Key::new(id, index), by, options, Look::Menu { apart: None, under: false, width: MARKED_WIDTH }, -1);
        if let Some(picking) = &mut self.picking {
            picking.dim = marks.iter().map(|m| m.dim).collect();
        }
        self.ui().global::<saito_ui::Shell>().set_picker_marks(ModelRc::new(VecModel::from(marks)));
    }

    /// A list of choices is open over the screen.
    pub fn picker_open(&self) -> bool {
        self.picking.is_some()
    }

    /// Open a split button's menu (Replays' WATCH and its arrow, `at`): as [`Shell::pick_menu`], under the two
    /// from the first's left edge, as wide as both or [`MENU_WIDTH`], whichever is more.
    pub fn pick_split(&mut self, id: &str, index: i32, at: [&Key; 2], options: Vec<String>) {
        let (first, second) = (self.rect_of(at[0]), self.rect_of(at[1]));
        let right = first.right().max(second.right());
        let by = Rect { x: first.x, y: first.y.min(second.y), w: right - first.x, h: first.h.max(second.h) };
        self.open_picker(Key::new(id, index), by, options, Look::Menu { apart: None, under: true, width: MENU_WIDTH }, -1);
    }

    /// Where a control is in the window, as it was last laid out (nowhere: the window's corner).
    pub fn rect_of(&self, key: &Key) -> Rect {
        self.nav.registry().borrow().rect(key).unwrap_or_default()
    }

    /// The room the screens and what opens over them have, in the window: the window less a phone's safe area's
    /// insets (app.slint), the whole window elsewhere. What opens by a control is placed in it ([`Rect::within`]).
    pub fn room(&self) -> Rect {
        let ui = self.ui();
        let window = ui.window().size().to_logical(ui.window().scale_factor());
        let ((left, right), top) = (self.sides(self.scale.sideways), ui.get_safe_top());
        Rect { x: left, y: top, w: (window.width - left - right).max(0.0), h: (window.height - top - ui.get_safe_bottom()).max(0.0) }
    }

    /// The room kept at the window's left and right, in the UI's units as they are now: the safe area's insets, and
    /// on a phone held sideways [`SIDEWAYS_EDGE`] at least at each (app.slint's box keeps the same), so that where
    /// its safe area keeps less (an iPhone SE's, an Android phone's side without its camera) the panes don't run onto
    /// the screen's edge.
    fn sides(&self, sideways: bool) -> (f32, f32) {
        let ui = self.ui();
        let (left, right) = (ui.get_safe_left(), ui.get_safe_right());
        if sideways { (left.max(SIDEWAYS_EDGE), right.max(SIDEWAYS_EDGE)) } else { (left, right) }
    }

    /// Open a select's choices as a grid of their pictures by it (Practice's Arena and Background; on a phone, a
    /// sheet from the bottom), as [`Shell::pick`] opens a list: each choice its picture (`pictures`, which may
    /// fill in as they are drawn) over its name, five to a row (a phone's three), as many rows shown as there
    /// are, up to [`GRID_ROWS`] and to what the window has room for; more scroll, the chosen one in view.
    pub fn pick_grid(&mut self, id: &str, index: i32, options: Vec<String>, chosen: usize, pictures: ModelRc<slint::Image>) {
        let by = self.rect_of(&Key::new(id, index));
        self.open_picker(Key::new(id, index), by, options, Look::Grid(pictures), chosen as i32);
    }

    /// Open the list of `key`'s choices by the rectangle `by` (its control's), `chosen` marked (-1: none, the
    /// cursor on the first).
    fn open_picker(&mut self, key: Key, by: Rect, options: Vec<String>, look: Look, chosen: i32) {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        // (In the room the screens have: the list is laid out in it, as they are.)
        let room = self.room();
        let (by, window) = (by.within(&room), slint::LogicalSize::new(room.w, room.h));
        // (A phone's sheet is at the window's foot, three fifths of it at the most: upright the window's width,
        // sideways at most [`SHEET_WIDTH`], in the middle.)
        let sheet = self.scale.handheld();
        let sheet_width = if self.scale.sideways { window.width.min(SHEET_WIDTH) } else { window.width };
        let grid = matches!(look, Look::Grid(_)).then(|| Grid::of(sheet, sheet_width));
        let (under, over) = if sheet { (window.height * 0.6, 0.0) } else { (window.height - by.bottom() - 8.0, by.y - 8.0) };
        let (rows, under, height) = match grid {
            Some(grid) => {
                let (rows, under) = grid.rows(options.len(), under, over);
                (rows, under, grid.height(rows))
            }
            None => {
                let (rows, under) = picker_rows(options.len(), under, over);
                (rows, under, rows as f32 * PICKER_ROW + 2.0)
            }
        };
        let y = if under { by.bottom() + 4.0 } else { by.y - 4.0 - height };
        let (width, x) = match &look {
            _ if sheet => (sheet_width, (window.width - sheet_width) / 2.0),
            Look::Select => (by.w, by.x),
            Look::Menu { under: true, width, .. } => (width.max(by.w), by.x),
            Look::Menu { width, .. } => (*width, by.right() - width),
            Look::Grid(_) => (grid.map_or(0.0, |g| g.width()), by.x),
        };
        let (columns, cell) = grid.map_or((GRID_COLUMNS, GRID_CELL), |g| (g.columns, g.cell));
        shell.set_picker_grid(grid.is_some());
        shell.set_picker_columns(columns as i32);
        shell.set_picker_cell(cell);
        shell.set_picker_pictures(match &look {
            Look::Grid(pictures) => pictures.clone(),
            _ => ModelRc::default(),
        });
        shell.set_picker_rows(rows as i32);
        shell.set_picker_options(ModelRc::new(VecModel::from(options.into_iter().map(Into::into).collect::<Vec<slint::SharedString>>())));
        shell.set_picker_menu(matches!(look, Look::Menu { .. }));
        shell.set_picker_apart(match &look {
            Look::Menu { apart: Some(apart), .. } => *apart as i32,
            _ => -1,
        });
        shell.set_picker_marks(ModelRc::default());
        shell.set_picker_chosen(chosen);
        // (Inside the room, a list wider than what it opens from.)
        shell.set_picker_x(x.min(window.width - width - 8.0).max(0.0));
        shell.set_picker_y(y);
        shell.set_picker_width(width);
        shell.set_picker(true);
        // (The battle's menu's list is its owner's, as the menu is: `App::hearer_of`.)
        let owner = match &self.battle {
            Some(b) if b.full || key.id.starts_with("menu.") => b.owner,
            _ => self.screen,
        };
        self.picking = Some(Picking { owner, key, dim: Vec::new() });
        let row = chosen.max(0);
        let focus = if grid.is_some() { GRID_CELL_KEY } else { "pick.option" };
        self.nav.open("pick.", Key::new(focus, row));
        // (The chosen row, scrolled into view once the list is there.)
        self.nav.focus(focus, row);
    }

    fn close_picker(&mut self) -> Option<Picking> {
        let picking = self.picking.take()?;
        self.ui().global::<saito_ui::Shell>().set_picker(false);
        self.nav.close("pick.");
        Some(picking)
    }

    /// Open the 2A 3-tab categorized game switcher anchored to the header switcher (or bottom sheet on phones).
    pub(crate) fn open_game_picker(&mut self) {
        if self.game_locked() || self.battle.is_some() || self.dialog.is_some() {
            return;
        }
        let main_menu = self.screen == ScreenId::Menu;
        if self.games.sections(main_menu).is_empty() {
            return;
        }
        if self.game_picker.is_some() {
            self.close_game_picker();
            return;
        }
        self.close_picker();
        let tab = self.game.as_deref().map(category_of).unwrap_or(GameCategory::Mainline);
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let room = self.room();
        let by = self.rect_of(&Key::new("game", 0)).within(&room);
        let sheet = self.scale.handheld();
        let width = if self.scale.phone {
            room.w
        } else if self.scale.sideways {
            room.w.min(SHEET_WIDTH)
        } else {
            GAME_PICKER_WIDTH.min((room.w - 16.0).max(260.0))
        };
        let x = if sheet {
            (room.w - width) / 2.0
        } else {
            (by.right() - width).min(room.w - width - 8.0).max(8.0)
        };
        let y = (by.bottom() + 6.0).max(8.0);
        shell.set_game_picker_width(width);
        shell.set_game_picker_x(x);
        shell.set_game_picker_y(y);
        self.game_picker = Some(GamePickerState { tab, tabs: Vec::new(), recent_ids: Vec::new(), item_ids: Vec::new() });
        let initial_focus = self.sync_game_picker_view(tab);
        shell.set_game_picker(true);
        self.nav.open("gpick.", initial_focus.clone());
        self.nav.focus(&initial_focus.id, initial_focus.index);
    }

    fn sync_game_picker_view(&mut self, requested_tab: GameCategory) -> Key {
        let ui = self.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let main_menu = self.screen == ScreenId::Menu;
        let all_sections = self.games.sections(main_menu);

        let visible_cats = visible_game_picker_tabs(&all_sections, requested_tab);
        let tab = if visible_cats.contains(&requested_tab) { requested_tab } else { visible_cats[0] };
        let tab_idx = visible_cats.iter().position(|&c| c == tab).unwrap_or(0);

        let tabs: Vec<GamePickerTab> = visible_cats
            .iter()
            .map(|&cat| {
                let label = match cat {
                    GameCategory::Mainline => shell.get_cat_mainline(),
                    GameCategory::Spinoff => shell.get_cat_spinoff(),
                    GameCategory::Minigame => shell.get_cat_minigame(),
                };
                let count = all_sections.iter().filter(|id| category_of(id) == cat).count() as i32;
                GamePickerTab { label, count }
            })
            .collect();

        let make_item = |id: &str| GamePickerItem {
            id: id.into(),
            name: Shell::game_name(id).into(),
            color: self.looks.look_of_opt(Some(id)).cursor,
            current: self.game.as_deref() == Some(id),
            ready: self.is_section_ready(id),
            warming: self.is_section_warming(id),
        };

        let mut recent_ids: Vec<String> = self
            .settings
            .recent_games
            .iter()
            .filter(|id| all_sections.iter().any(|s| s == *id))
            .take(4)
            .cloned()
            .collect();
        if let Some(cur) = self.game.as_deref()
            && all_sections.iter().any(|s| s == cur)
            && !recent_ids.iter().any(|r| r == cur)
        {
            recent_ids.insert(0, cur.to_string());
            recent_ids.truncate(4);
        }
        let recent_items: Vec<GamePickerItem> = recent_ids.iter().map(|id| make_item(id)).collect();

        let item_ids = self.games.sections_in_category(main_menu, tab);
        let items: Vec<GamePickerItem> = item_ids.iter().map(|id| make_item(id)).collect();

        let focus = if let Some(pos) = self.game.as_deref().and_then(|cur| item_ids.iter().position(|id| id == cur)) {
            Key::new("gpick.item", pos as i32)
        } else if !item_ids.is_empty() {
            Key::new("gpick.item", 0)
        } else {
            Key::new("gpick.tab", tab_idx as i32)
        };

        shell.set_game_picker_tab(tab_idx as i32);
        shell.set_game_picker_tabs(ModelRc::new(VecModel::from(tabs)));
        shell.set_game_picker_recent(ModelRc::new(VecModel::from(recent_items)));
        shell.set_game_picker_items(ModelRc::new(VecModel::from(items)));
        if let Some(state) = &mut self.game_picker {
            state.tab = tab;
            state.tabs = visible_cats;
            state.recent_ids = recent_ids;
            state.item_ids = item_ids;
        }
        focus
    }

    pub(crate) fn switch_game_picker_tab(&mut self, tab: GameCategory) {
        if self.game_picker.as_ref().is_none_or(|s| s.tab == tab) {
            return;
        }
        let focus = self.sync_game_picker_view(tab);
        self.nav.focus(&focus.id, focus.index);
    }

    pub(crate) fn step_game_picker_tab(&mut self, by: i32) {
        let Some((cur, tabs)) = self.game_picker.as_ref().map(|s| (s.tab, s.tabs.clone())) else { return };
        if tabs.len() < 2 {
            return;
        }
        let pos = tabs.iter().position(|&c| c == cur).unwrap_or(0) as i32;
        let next = tabs[(pos + by).rem_euclid(tabs.len() as i32) as usize];
        self.switch_game_picker_tab(next);
    }

    pub(crate) fn refresh_game_picker_status(&mut self) {
        let Some(tab) = self.game_picker.as_ref().map(|s| s.tab) else { return };
        let _ = self.sync_game_picker_view(tab);
    }

    pub(crate) fn close_game_picker(&mut self) -> bool {
        if self.game_picker.take().is_none() {
            return false;
        }
        self.ui().global::<saito_ui::Shell>().set_game_picker(false);
        self.nav.close("gpick.");
        true
    }

    // ---- The system's ------------------------------------------------------------------------------------

    /// Copy `text` to the system's clipboard (an invite's code, an address).
    pub fn copy(&self, text: &str) {
        saito_dialogs::clipboard::copy(text);
    }

    /// Ask the player for files to open, one or more, in the system's dialog: `kind` names what is asked for (in
    /// the language shown), `extensions` are those they may have, `purpose` what they are for. The screen shown
    /// hears those chosen with `purpose` (`Screen::chosen`), once this call is done: the browser's dialog answers
    /// later, and the desktop's is heard the same way.
    pub fn choose_files(&self, kind: &str, extensions: &[&str], purpose: &'static str) {
        saito_dialogs::open_files(Filter { kind, extensions }, move |paths| {
            if !paths.is_empty() {
                let _ = slint::invoke_from_event_loop(move || {
                    crate::with_app(|app| app.chosen(purpose, &paths));
                    if !saito_dialogs::FOLDERS_READ_AGAIN && matches!(purpose, "exe45-rom" | "exegp-rom" | "exen1b-rom" | "exews-rom" | "pon-sp" | "lon-sp") {
                        let root = saito_files::folders::temporary().unwrap_or_else(|| "/".into()).join("picked");
                        discard_extra_gba_picks(&root, &paths);
                    }
                });
            }
        });
    }

    /// Ask the player for a folder in the system's dialog (`wanted` filters files copied in sandboxed phone/web
    /// environments; ignored on desktop where the chosen directory path is returned directly). The screen shown
    /// hears the chosen folder path with `purpose` (`Screen::chosen`).
    pub fn choose_folder(&self, wanted: &[&str], purpose: &'static str) {
        saito_dialogs::open_folder(wanted, move |folder| {
            if let Some(folder) = folder {
                let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| app.chosen(purpose, &[folder])));
            }
        });
    }

    /// Ask the player where to save a file named `name`; once it is written there, [`Shell::saved`]. (In the
    /// browser it is a path in the app's files, and `saved` downloads it.)
    pub fn choose_save(&self, kind: &str, extensions: &[&str], name: &str) -> Option<std::path::PathBuf> {
        saito_dialogs::save_path(Filter { kind, extensions }, name, None)
    }

    /// The file [`Shell::choose_save`] said is written.
    pub fn saved(&self, path: &std::path::Path) {
        saito_dialogs::saved(path);
    }

    // ---- The window's scale ------------------------------------------------------------------------------

    /// The layout's fit to the window as it is now (its size and the system's scale less a phone's safe area's
    /// insets: [`Shell::fit_window`]), none for a window of no size yet.
    fn window_fit(&self) -> Option<Scale> {
        let ui = self.ui();
        let window = ui.window();
        #[cfg(target_os = "android")]
        let size = crate::activity::live_size(&ui).unwrap_or_else(|| window.size());
        #[cfg(not(target_os = "android"))]
        let size = window.size();
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let os = window.with_winit_window(|w| w.scale_factor() as f32).unwrap_or(1.0).max(0.1);
        #[cfg(target_os = "android")]
        crate::activity::safe_area(&ui);
        // The room the screens have: the window less a phone's safe area's insets (none elsewhere), which Slint
        // gives in the UI's units as they are now, in the system's points.
        let inset = |a: f32, b: f32| (a + b) * self.scale.unit;
        let (across, down) = (inset(ui.get_safe_left(), ui.get_safe_right()), inset(ui.get_safe_top(), ui.get_safe_bottom()));
        let (width, height) = ((size.width as f32 / os - across).max(1.0), (size.height as f32 / os - down).max(1.0));
        let phone = width < 0.8 * height;
        // (Sideways: a phone's app, its window wider than tall and short. A desktop's window never is, however
        // short: its layout scales down. Its sides keep a little room at least: `Shell::sides`.)
        let sideways = ui.global::<Theme>().get_phone_app() && !phone && height < SIDEWAYS_TALLEST;
        let width = match sideways {
            true => {
                let (left, right) = self.sides(true);
                (size.width as f32 / os - inset(left, right)).max(1.0)
            }
            false => width,
        };
        let unit = if phone {
            width / 390.0
        } else if sideways {
            (width / SIDEWAYS_WIDTH).min(height / SIDEWAYS_HEIGHT)
        } else {
            (width / 1280.0).min(height / 800.0)
        }
        .max(0.2);
        Some(Scale { os, unit, phone, sideways, size: (size.width, size.height), ground: self.scale.ground })
    }

    /// Whether `fit` differs from the layout's: another window size, or another scale for Slint.
    fn unfitted(&self, fit: &Scale) -> bool {
        let ui = self.ui();
        let cached = ui.window().size();
        fit.size != self.scale.size
            || fit.size != (cached.width, cached.height)
            || (ui.window().scale_factor() - fit.os * fit.unit).abs() > 0.0005
    }

    /// Whether the layout no longer fits the window (a phone's safe area changed, which no window event says).
    pub fn refit_wanted(&self) -> bool {
        self.window_fit().is_some_and(|fit| self.unfitted(&fit) || fit.layout() != self.scale.layout())
    }

    /// Fit the layout to the window: one unit is a 1280th of its width or an 800th of its height, whichever is
    /// less (upright, a 390th of its width; a phone's held sideways, a 734th of its width or a 372nd of its height),
    /// and the window's scale is set to that. A short window makes the whole layout smaller: no screen is laid out
    /// shorter than the reference and scrolled. True if the layout turned between the desktop's, the upright
    /// phone's and the sideways one.
    fn fit_window(&mut self) -> bool {
        #[cfg(target_os = "android")]
        {
            let ui = self.ui();
            let window = ui.window();
            if let Some(live) = crate::activity::live_size(&ui)
                && live != window.size()
            {
                // Sync Slint's cached WinitWindowAdapter size with the live ANativeWindow size
                // when winit dropped MainEvent::WindowResized while paused.
                window.set_size(live);
            }
        }
        let Some(fit) = self.window_fit() else { return false };
        let ui = self.ui();
        let window = ui.window();
        let size = window.size();
        let (phone, sideways, factor) = (fit.phone, fit.sideways, fit.os * fit.unit);
        let turned = fit.layout() != self.scale.layout();
        if turned {
            self.touch.forget();
        }
        let resized = self.unfitted(&fit);
        self.scale = Scale { size: (size.width, size.height), ground: self.scale.ground, ..fit };
        if resized {
            // (Slint's own scale is the system's times the unit: its `px` are the UI's units.)
            window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: factor });
            window.dispatch_event(slint::platform::WindowEvent::Resized { size: size.to_logical(factor) });
            #[cfg(target_os = "android")]
            crate::activity::safe_area(&ui);
        }
        ui.global::<Theme>().set_phone(phone);
        ui.global::<Theme>().set_sideways(sideways);
        let shell = ui.global::<saito_ui::Shell>();
        let (left, right) = self.sides(sideways);
        shell.set_safe_left(left);
        shell.set_safe_top(ui.get_safe_top());
        shell.set_safe_right(right);
        // The ground's patterns, for the window in units.
        let units = ((size.width as f32 / factor).ceil() as i32, (size.height as f32 / factor).ceil() as i32);
        if turned || units != self.scale.ground {
            self.scale.ground = units;
            ui.global::<saito_ui::Shell>().set_patterns(crate::look::patterns(units.0, units.1, self.scale.handheld()));
        }
        if resized || turned {
            self.close_picker();
            self.close_game_picker();
        }
        turned
    }
}

fn to_ui_pad_pos(pos: &TouchControlLayout) -> saito_ui::PadControlPos {
    saito_ui::PadControlPos { dx: pos.dx, dy: pos.dy, scale: pos.scale, hidden: false }
}

fn to_ui_pad_layout(layout: &TouchPadLayout) -> saito_ui::PadLayout {
    saito_ui::PadLayout {
        dpad: to_ui_pad_pos(&layout.dpad),
        a: to_ui_pad_pos(&layout.a),
        b: to_ui_pad_pos(&layout.b),
        l: to_ui_pad_pos(&layout.l),
        r: to_ui_pad_pos(&layout.r),
        select: to_ui_pad_pos(&layout.select),
        start: to_ui_pad_pos(&layout.start),
        back_special: to_ui_pad_pos(&layout.back_special),
        modern: to_ui_pad_pos(&layout.modern),
        pad_toggle: saito_ui::PadControlPos { hidden: layout.pad_toggle.hidden, ..to_ui_pad_pos(&layout.pad_toggle.pos) },
        rotate: saito_ui::PadControlPos { hidden: layout.rotate.hidden, ..to_ui_pad_pos(&layout.rotate.pos) },
        menu: saito_ui::PadControlPos { hidden: layout.menu.hidden, ..to_ui_pad_pos(&layout.menu.pos) },
    }
}

/// Interactive edits from `TouchLayoutEditor` (`SettingsView`).
pub enum TouchLayoutEdit {
    Select(i32),
    ToggleAction(i32),
    Move { landscape: bool, index: i32, dx: f32, dy: f32 },
    Scale { landscape: bool, index: i32, delta: f32 },
    Reset { landscape: bool },
    Rotate,
    Commit,
    Close,
}

/// What the UI's callbacks tell the app (`main::wire`).
pub enum NavInput {
    /// A click or a tap on a control.
    Activate(String, i32),
    /// A click on a stepper's arrow.
    Step(String, i32, i32),
    /// A choice clicked.
    Choose(String, i32, i32),
    /// The pointer went down on a control.
    Point(String, i32),
    /// The pointer came onto a row that describes what it holds (true), or left it.
    Hover(String, i32, bool),
    /// A field's edit began with this text, changed to this text, ended on this text.
    EditBegan(String),
    Edited(String),
    EditDone(String),
    /// The on-screen pad: a GBA button's bit number, held or let go.
    Touch(i32, bool),
    /// The UI laid one of the on-screen pad's buttons out: its bit number and its place.
    PadKey(i32, Rect),
    /// The pointer on the battle's picture, for the custom screen (`Shell.picture-pointer`): its kind, its button,
    /// its place in the picture (logical pixels), whether it is a finger.
    Picture { kind: i32, button: i32, x: f32, y: f32 },
    /// Mouse wheel or trackpad scroll on the battle's picture (`Shell.picture-scroll`).
    PictureScroll { x: f32, y: f32, delta_y: f32 },
    /// On-screen EXE5DS Crisis Shout HUD button clicked/tapped.
    QuickShout,
    /// On-screen Modern Mode command HUD button pressed/released.
    TouchModern(bool),
    /// On-screen standalone `B+←` shortcut HUD button pressed/released.
    TouchBackSpecial(bool),
    /// Interactive virtual touch pad layout adjustments from Settings.
    TouchLayout(TouchLayoutEdit),
}

pub struct App {
    pub shell: Shell,
    /// The screens' modules, by [`ScreenId::ALL`]'s order. One is taken out while it is called.
    screens: Vec<Option<Box<dyn Screen>>>,
    /// Presses that came before the controls they are for existed (a screen just shown): done at the next
    /// frames, in order, each with the frames it has waited.
    pending: Vec<(Action, u8)>,
    /// When the window last drew a frame.
    drawn_at: Option<Instant>,
    /// When the pad's right stick last scrolled, while it is tilted.
    tilted: Option<Instant>,
    /// A battle's slow frames, for the log: when the last frame began and how long the app's part of it took,
    /// when the one before was drawn, and how many have been logged (a few, then no more).
    slow: SlowFrames,
    /// The motion probe's watch on a press: when it was made, and when the window's first frame after it began and
    /// when the app's work for it ended, before Slint drew it (docs/app.md §13).
    pub(crate) first_frame_after: Option<(Instant, Option<(Instant, Instant)>)>,
    /// `SAITO_PLAY_STATS`: since when, the frames the window drew and the frames the timer ran since.
    clock_stats: Option<(Instant, u32, u32)>,
    /// A refit of the layout is asked for after this frame ([`App::resized`]).
    refitting: bool,
}

impl App {
    pub fn new(ui: &AppWindow, still: bool) -> App {
        let mut settings = if still { Settings::default() } else { Settings::load() };
        let i18n = crate::lang::select(ui, crate::lang::initial(settings.language.as_deref()));
        let mut sound = if still { Sound::silent() } else { Sound::open() };
        sound.set_levels(settings.effective_music(), settings.effective_effects());
        let bindings = settings.bindings();
        // (The screenshot pass leaves the player's data folder as it is.)
        let mut sources = settings.legacy_collection_paths();
        if crate::contents::oss_enabled() || crate::contents::exe1_enabled() {
            sources.extend(settings.oss_rom.iter().cloned());
        }
        let mut games = Games::find(&sources, &settings.extra_gba_roms, settings.exen1b_rom.as_deref(), settings.exews_rom.as_deref(), settings.exetm_rom.as_deref(), !still);
        for game in [saito_audio::mfi::Game::Pon, saito_audio::mfi::Game::Lon] {
            games.configure_doja(game, settings.doja_sp.get(game.id()).map(|path| path.as_path()));
        }
        let custom_themes_allowed = if still { false } else { crate::geo::initial_allowed() };
        let initial_theme = if custom_themes_allowed { settings.ui_theme.as_str() } else { crate::themes::DEFAULT_THEME };
        let initial_backdrop = if still { None } else { games.backdrop_source() };
        let looks = crate::look::Looks::new(ui, initial_theme, settings.ui_color_config(), settings.animated_backdrop, initial_backdrop);
        ui.global::<Theme>().set_performance_mode(settings.performance_mode);
        if custom_themes_allowed && !still && settings.ui_theme != looks.theme_id() {
            settings.ui_theme = looks.theme_id().to_string();
            if let Err(why) = settings.save() {
                crate::errors::log("keeping the settings", &why);
            }
        }
        let shell = Shell {
            ui: ui.as_weak(),
            games,
            #[cfg(gp_editor)]
            gp: Default::default(),
            gp_in_battle: false,
            settings,
            sound,
            nav: Nav::new(),
            keys: Keys::default(),
            pad: Pad::start(),
            bindings,
            touch: Default::default(),
            menu_swipe: Default::default(),
            suppress_menu_click: false,
            pad_shown: 0,
            i18n,
            scale: Scale { os: 1.0, unit: 1.0, ..Scale::default() },
            sharp: std::env::var_os("SAITO_PHYSICAL_PIXELS").is_some(),
            max_density: std::env::var("SAITO_MAX_DENSITY").ok().and_then(|v| v.parse::<u32>().ok()).filter(|&n| n >= 1),
            showing: Default::default(),
            own_samples: Vec::new(),
            own_ticks: None,
            game: None,
            looks,
            custom_themes_allowed,
            announced: None,
            runtime_due: 0,
            game_load_due: None,
            last_bg_runtime_prewarm: None,
            screen: ScreenId::Menu,
            screen_bgm_override: None,
            swap: None,
            reduce_motion: false,
            flights: 0,
            asks: Vec::new(),
            edit_selection: None,
            dialog: None,
            picking: None,
            game_picker: None,
            tournament_color_dialog: None,
            ui_color_dialog: None,
            battle: None,
            loading: None,
            practice: Default::default(),
            hold_cards: false,
            hold_loading: None,
            still,
            probe_motion: false,
            stay_awake: false,
            // (saito's releases: Cloudflare R2 mirror first, falling back to GitHub's masuexe/saito.)
            updates: {
                let mut releases = saito_updater::Releases::github("masuexe", "saito")
                    .with_mirror("https://releases.saito.exessrhub.top")
                    .with_mirror_channel(crate::canary::MIRROR_CHANNEL);
                if let Some(tag) = crate::canary::RELEASE_TAG {
                    releases = releases.with_release_tag(tag);
                }
                saito_updater::Updater::new(releases).with_current_version(crate::canary::VERSION)
            },
            manual_update: false,
            last_bg_update_check: Instant::now(),
            awake: None,
            drawing: true,
            chord: false,
            primary: false,
            shift: false,
            composing: false,
            keep_nothing: still,
            nearby: Default::default(),
            cursor_pos: None,
            swallow_mouse_up: Vec::new(),
            spectating: false,
            watching_replay: false,
            battle_orientation_override: None,
            editor_orientation_override: None,
            last_orientation_lock: None,
            last_input: None,
        };
        App {
            shell,
            screens: screens::all().into_iter().map(Some).collect(),
            pending: Vec::new(),
            drawn_at: None,
            tilted: None,
            slow: SlowFrames::default(),
            first_frame_after: None,
            clock_stats: std::env::var_os("SAITO_PLAY_STATS").map(|_| (Instant::now(), 0, 0)),
            refitting: false,
        }
    }

    /// The app starts: on the main menu, the game last used loading first.
    pub fn start(&mut self) {
        let ui = self.shell.ui();
        let shell = ui.global::<saito_ui::Shell>();
        shell.set_canary(crate::canary::IS_CANARY);
        shell.set_gp_editor(cfg!(gp_editor));
        // Pick once, independently of battle RNG. Keep screenshot runs reproducible.
        let seed = if self.shell.still { 0 } else { screens::menu::clock_seed() };
        let tip = saito_match::pick::Picks::new(seed).below(shell.get_startup_tips().row_count());
        shell.set_startup_tip_index(tip as i32);
        shell.set_version(crate::canary::display_version().into());
        shell.set_player(self.shell.settings.name.as_str().into());
        shell.set_landscape_pad(self.shell.settings.landscape_touch_pad);
        shell.set_search_match_description(self.shell.settings.search_match_description);
        shell.set_search_fuzzy_multilang(self.shell.settings.search_fuzzy_multilang);
        shell.set_folder_merge_codes(self.shell.settings.folder_merge_codes);
        shell.set_can_rotate(cfg!(target_os = "android"));
        self.shell.apply_touch_pad_layout();
        self.shell.apply_orientation();
        #[cfg(target_os = "android")]
        crate::activity::set_hide_landscape_status_bar(self.shell.settings.hide_landscape_status_bar);
        // (The games' content the store hasn't is downloaded whatever the settings say: there is nothing to play
        // without it. A newer revision of what it has is looked for unless Settings turned that off.)
        let newer = self.shell.settings.check_updates && !self.shell.still;
        self.shell.games.download(newer);
        // (An installed app asks for an update, the loading screen waiting on it, unless Settings turned that off;
        // the screenshot pass never does.)
        if self.shell.settings.check_updates && !self.shell.still {
            self.shell.updates.check();
        }
        ui.global::<saito_ui::SettingsView>().set_custom_themes_allowed(self.shell.custom_themes_allowed);
        crate::screens::settings::sync_tournament_intro_color_view(&self.shell);
        if !self.shell.still {
            let persist = !self.shell.keep_nothing;
            let _ = slint::spawn_local(async move {
                match crate::geo::check(persist).await {
                    Ok(allowed) => crate::with_app(|app| {
                        app.shell.apply_custom_themes_allowed(allowed);
                        app.settle();
                    }),
                    Err(why) => crate::errors::log("checking region for UI themes", &why),
                }
            });
        }
        if ui.window().is_fullscreen() != self.shell.settings.full_screen {
            ui.window().set_fullscreen(self.shell.settings.full_screen);
        }
        self.shell.apply_motion();
        self.shell.show_bindings();
        self.shell.name_games();
        let first = self.shell.first_section(self.shell.settings.game.as_deref());
        match first {
            Some(id) => {
                self.shell.game = Some(id.clone());
                self.shell.settings.record_recent_game(&id);
                self.shell.show_section(&id, 0, true);
                // The menu can be constructed before the Slint navigation callbacks are wired.
                // Start under the loading screen even for a section with no runtime to load.
                if self.shell.standalone() {
                    shell.set_loading(true);
                }
            }
            None => shell.set_no_games(true),
        }
        shell.set_screen(ScreenId::Menu.view());
        let main = self.screen(ScreenId::Menu).map_or("back", |s| s.main());
        self.shell.nav.enter(ScreenId::Menu.name(), main);
        self.call(ScreenId::Menu, |s, shell| s.show(shell));
        self.settle();
    }

    fn slot(id: ScreenId) -> usize {
        ScreenId::ALL.iter().position(|s| *s == id).expect("every screen is listed")
    }

    fn screen(&self, id: ScreenId) -> Option<&dyn Screen> {
        self.screens[App::slot(id)].as_deref()
    }

    /// Call screen `id`'s module with the shell. (None: it is the one calling, which the shell never does.)
    fn call<R>(&mut self, id: ScreenId, f: impl FnOnce(&mut dyn Screen, &mut Shell) -> R) -> Option<R> {
        let mut screen = self.screens[App::slot(id)].take()?;
        let r = f(screen.as_mut(), &mut self.shell);
        self.screens[App::slot(id)] = Some(screen);
        Some(r)
    }

    /// The screen that hears what happens: the battle's owner while one is on, else the screen shown.
    fn hearer(&self) -> ScreenId {
        self.shell.battle.as_ref().map_or(self.shell.screen, |b| b.owner)
    }

    /// The screen that hears of the control `id`: the battle's owner for the battle's own (its menu's, whose
    /// names begin `menu.`, and everything while it fills the window), else the screen shown. A screen that
    /// shows a battle another owns in a `Picture` of its own (Play, the practice battle beside a waiting
    /// invite) keeps its own controls.
    fn hearer_of(&self, id: &str) -> ScreenId {
        match &self.shell.battle {
            Some(b) if b.full || id.starts_with("menu.") => b.owner,
            _ => self.shell.screen,
        }
    }

    /// Do what the screens asked of the app while they were called.
    pub(crate) fn settle(&mut self) {
        while !self.shell.asks.is_empty() {
            for ask in std::mem::take(&mut self.shell.asks) {
                match ask {
                    Ask::Go(to) => self.show_screen(to),
                    #[cfg(any(gp_editor, pon))]
                    Ask::Room { game, code, action } => {
                        let Some(from) = self.shell.game().map(str::to_owned) else { continue };
                        if is_pon_game(&game) && !self.shell.pon_available(&game) {
                            let title = Shell::game_name(&game);
                            let message = UserError::OtherGame { game: title.clone() }.line(&self.shell.ui());
                            let ok = self.shell.ui().global::<saito_ui::Errors>().invoke_ok();
                            let dialog = Dialog { tag: "", title, message, buttons: vec![button(&ok, ButtonKind::Main)], focus: 0, cancel: 0 };
                            self.shell.open_dialog(dialog, None, true);
                            continue;
                        }
                        let to = room_screen(&game);
                        let reenter = should_reenter_room_screen(to, Some(from.as_str()), &game);
                        self.transition_screen(to, Some(&game), reenter);
                        self.call(to, |s, shell| s.enter_listed_room(shell, code, action, from));
                    }
                    #[cfg(any(gp_editor, pon))]
                    Ask::WatchReturn { game, notice } => {
                        let title = Shell::game_name(self.shell.game().unwrap_or_default());
                        if is_pon_game(&game) && !self.shell.pon_available(&game) {
                            if let Some(message) = notice {
                                let ok = self.shell.ui().global::<saito_ui::Errors>().invoke_ok();
                                let dialog = Dialog { tag: "", title, message, buttons: vec![button(&ok, ButtonKind::Main)], focus: 0, cancel: 0 };
                                self.shell.open_dialog(dialog, None, false);
                            }
                            continue;
                        }
                        let to = room_screen(&game);
                        let reenter = should_reenter_room_screen(to, self.shell.game(), &game);
                        self.transition_screen(to, Some(&game), reenter);
                        // The departing screen clears its status and navigation on hide.
                        if let Some(message) = notice {
                            let ok = self.shell.ui().global::<saito_ui::Errors>().invoke_ok();
                            let dialog = Dialog { tag: "", title, message, buttons: vec![button(&ok, ButtonKind::Main)], focus: 0, cancel: 0 };
                            self.shell.open_dialog(dialog, None, false);
                        }
                    }
                    Ask::Refresh => {
                        let shown = self.shell.screen;
                        self.call(shown, |s, shell| s.show(shell));
                    }
                    Ask::Tell(to, tag, choice) => {
                        self.call(to, |s, shell| s.answered(shell, &tag, choice));
                    }
                    Ask::Quit => {
                        #[cfg(gp_editor)]
                        if self.shell.gp_intercept_quit() {
                            continue;
                        }
                        let _ = slint::quit_event_loop();
                    }
                }
            }
        }
    }

    fn show_screen(&mut self, to: ScreenId) {
        self.transition_screen(to, None, false);
    }

    fn transition_screen(&mut self, to: ScreenId, select_game: Option<&str>, reenter: bool) {
        let from = self.shell.screen;
        if from == to && !reenter {
            if let Some(game) = select_game {
                self.shell.select_game(game);
            }
            return;
        }
        // (A screen that was still leaving is gone at once.)
        self.shell.finish_swap();
        self.call(from, |s, shell| s.hide(shell));
        self.shell.close_picker();
        self.shell.close_game_picker();
        self.shell.flush_game_load_debounce();
        crate::screens::settings::close_tournament_color_dialog(&mut self.shell);
        crate::screens::settings::close_ui_color_dialog(&mut self.shell);
        // (What was shown this frame is the screen before's.)
        self.shell.showing.reset();
        #[cfg(gp_editor)]
        self.shell.gp_cancel_open();
        if let Some(game) = select_game {
            self.shell.select_game(game);
        }
        self.shell.screen = to;
        self.shell.sync_menu_bgm();
        self.shell.lock_game(false);
        let ui = self.shell.ui();
        // Back's way: its screens leave and arrive the other way.
        ui.global::<Theme>().set_back(to == ScreenId::Menu);
        let main = self.screen(to).map_or("back", |s| s.main());
        self.shell.nav.enter(to.name(), main);
        self.call(to, |s, shell| s.show(shell));
        if from != to {
            // On screen, the one before leaves first: its body slides and fades for the theme's `leave`, and
            // then this one is shown. What the player presses meanwhile cuts that short (`App::act`).
            let leave = ui.global::<Theme>().get_leave();
            if leave > 0 {
                ui.global::<saito_ui::Shell>().set_leaving(true);
                self.shell.nav.hold(true);
                self.shell.swap = Some(Swap { to: Swapped::Screen(to), at: Instant::now() + std::time::Duration::from_millis(leave as u64) });
            } else {
                ui.global::<saito_ui::Shell>().set_screen(to.view());
            }
        }
    }

    /// Go to a screen at once (the screenshot pass, and the development variables).
    #[cfg_attr(not(feature = "tour"), allow(dead_code))]
    pub fn go_now(&mut self, to: ScreenId) {
        self.shell.go(to);
        self.settle();
    }

    /// Call the screen shown (the screenshot pass sets a screen up through its own module).
    #[cfg_attr(not(feature = "tour"), allow(dead_code))]
    pub fn with_screen(&mut self, id: ScreenId, f: impl FnOnce(&mut dyn Screen, &mut Shell)) {
        self.call(id, f);
        self.settle();
    }

    // ---- What happens ------------------------------------------------------------------------------------

    /// What a key did to the focused control, carried to whose it is.
    fn did(&mut self, did: Did) {
        match did {
            Did::Nothing => {}
            Did::Activate(key) => {
                // (A menu's row that can't be chosen now is refused, the menu staying open.)
                let dim = key.id == "pick.option" && self.shell.picking.as_ref().is_some_and(|p| p.dim.get(key.index.max(0) as usize) == Some(&true));
                self.shell.sound.play(if dim { Cue::Refused } else { Cue::Pick });
                match key.id.as_str() {
                    _ if dim => {}
                    "dialog.button" => self.answer(key.index as usize),
                    "pick.option" | GRID_CELL_KEY => self.picked(Some(key.index)),
                    "pick.close" => self.picked(None),
                    "back" => self.back(),
                    "pad.menu" => self.shell.open_menu(),
                    "pad.rotate" => self.shell.toggle_battle_orientation(),
                    "pad.toggle" => self.shell.set_landscape_touch_pad(!self.shell.settings.landscape_touch_pad),
                    #[cfg(gp_editor)]
                    "source.gp" if self.shell.ui().global::<saito_ui::Shell>().get_no_games() => {
                        // Removing the last playable image can put setup over another screen.
                        self.shell.select_game(EXEGP.game);
                        self.shell.go(ScreenId::Menu);
                    }
                    CHOOSE_SOURCE | "set.collection" => self.choose_source(),
                    "source.exe45" => self.shell.choose_files(crate::games::EXE45.label, &["gba"], "exe45-rom"),
                    CHOOSE_OSS | "set.oss-rom" => self.shell.choose_files("EXEOSS (B6XJ)", &["nds"], CHOOSE_OSS),
                    "game" => self.shell.open_game_picker(),
                    "gpick.close" => {
                        self.shell.close_game_picker();
                    }
                    "gpick.tab" => {
                        if let Some(cat) = self.shell.game_picker.as_ref().and_then(|s| s.tabs.get(key.index.max(0) as usize).copied()) {
                            self.shell.switch_game_picker_tab(cat);
                        }
                    }
                    "gpick.recent" => {
                        let picked = self.shell.game_picker.as_ref().and_then(|s| s.recent_ids.get(key.index.max(0) as usize).cloned());
                        self.shell.close_game_picker();
                        if let Some(id) = picked {
                            self.shell.select_game(&id);
                            #[cfg(gp_editor)]
                            if !self.shell.gp_section() && self.shell.ui().global::<saito_ui::Shell>().get_gp_opening() {
                                self.shell.gp_cancel_open();
                            }
                        }
                    }
                    "gpick.item" => {
                        let picked = self.shell.game_picker.as_ref().and_then(|s| s.item_ids.get(key.index.max(0) as usize).cloned());
                        self.shell.close_game_picker();
                        if let Some(id) = picked {
                            self.shell.select_game(&id);
                            #[cfg(gp_editor)]
                            if !self.shell.gp_section() && self.shell.ui().global::<saito_ui::Shell>().get_gp_opening() {
                                self.shell.gp_cancel_open();
                            }
                        }
                    }
                    "" => {}
                    id if id.starts_with("tcolor.") => {
                        crate::screens::settings::activate_tournament_color(&mut self.shell, id, key.index);
                    }
                    id if id.starts_with("ucolor.") => {
                        crate::screens::settings::activate_ui_color(&mut self.shell, id, key.index);
                    }
                    id => {
                        let hearer = self.hearer_of(id);
                        if !self.shell.game_switch_debouncing() || hearer == ScreenId::Menu {
                            self.call(hearer, |s, shell| s.activate(shell, id, key.index));
                        }
                    }
                }
            }
            Did::Step(key, by) => {
                self.shell.sound.play(Cue::Cursor);
                // (The value slides the way the step went.)
                self.shell.ui().global::<saito_ui::Nav>().set_step_dir(by.signum());
                if key.id == "game" {
                    self.shell.step_game(by);
                    #[cfg(gp_editor)]
                    if !self.shell.gp_section() && self.shell.ui().global::<saito_ui::Shell>().get_gp_opening() {
                        self.shell.gp_cancel_open();
                    }
                } else if key.id.starts_with("tcolor.") {
                    crate::screens::settings::step_tournament_color(&mut self.shell, &key.id, by);
                } else if key.id.starts_with("ucolor.") {
                    crate::screens::settings::step_ui_color_dialog(&mut self.shell, &key.id, by);
                } else if !self.shell.game_switch_debouncing() {
                    let hearer = self.hearer_of(&key.id);
                    self.call(hearer, |s, shell| s.step(shell, &key.id, key.index, by));
                }
            }
            Did::Edit { key, text, done } => {
                if key.id.starts_with("tcolor.") {
                    crate::screens::settings::edit_tournament_color(&mut self.shell, &key.id, &text, done);
                } else if key.id.starts_with("ucolor.") {
                    crate::screens::settings::edit_ui_color(&mut self.shell, &key.id, &text, done);
                } else if !self.shell.game_switch_debouncing() {
                    let hearer = self.hearer_of(&key.id);
                    self.call(hearer, |s, shell| s.edit(shell, &key.id, key.index, &text, done));
                }
            }
        }
        self.settle();
    }

    /// A dialog's button: the dialog closes, and the screen that asked hears which. (The nearby dialog's buttons are
    /// its own: Send keeps it up, to show the send.)
    fn answer(&mut self, choice: usize) {
        if self.shell.dialog_is(crate::nearby::DIALOG) {
            crate::nearby::pressed(&mut self.shell, choice);
            return;
        }
        let Some(asked) = self.shell.close_dialog() else { return };
        match asked.owner {
            Some(owner) => {
                self.call(owner, |s, shell| s.answered(shell, asked.tag, choice));
            }
            #[cfg(gp_editor)]
            None if asked.tag == crate::gp::CHOOSE && choice == 0 => self.shell.choose_files(crate::games::EXEGP.label, &["gba"], crate::gp::CHOOSE),
            None if asked.tag == SOURCE && choice == 0 => self.choose_source(),
            None => {}
        }
    }

    fn oss_chosen(&mut self, path: &std::path::Path) {
        if let Err(why) = self.shell.games.import_oss(path) {
            crate::errors::log("selecting an OSS image", &why);
            self.shell.fail(UserError::LoadFailed { game: format!("{} (B6XJ)", Shell::game_name(oss_compat::ROOT)) });
            return;
        }
        if saito_dialogs::FOLDERS_READ_AGAIN {
            self.shell.settings.oss_rom = Some(path.to_path_buf());
            self.shell.save_settings();
        }
        self.shell.sound.play(Cue::Pick);
        if self.shell.screen == ScreenId::Settings {
            self.call(ScreenId::Settings, |s, shell| s.show(shell));
        }
        self.settle();
    }

    /// The player chooses the Legacy Collection's folder, in the system's dialog (the app's frames wait while it
    /// is up). A folder that holds the collection is kept in the settings, and the games whose ROMs it has are
    /// played from it; one that doesn't is said, and nothing is kept.
    fn choose_source(&mut self) {
        // (Heard once this call is done: the browser's dialog answers later, its archives read into the app's
        // files first.)
        saito_dialogs::open_folder(&saito_extract::source::ARCHIVES, |folder| {
            if let Some(folder) = folder {
                let _ = slint::invoke_from_event_loop(move || crate::with_app(|app| app.source_chosen(folder)));
            }
        });
    }

    /// The Legacy Collection's folder chosen: merged and played from if it holds any game's ROMs or HD art,
    /// else said (a collection that lacks some is told as the games' notice: `Notice::Incomplete`).
    fn source_chosen(&mut self, folder: std::path::PathBuf) {
        let keep_copies = !saito_dialogs::FOLDERS_READ_AGAIN;
        let mut save_collection_dir = !keep_copies;
        let accepted = match Games::source_folder(&folder) {
            Some(source) => self.shell.games.import_source(source, &folder, keep_copies),
            None => {
                let mut backdrop_ok = false;
                if let Some(backdrop) = saito_extract::backdrop::find_backdrop_in_folder(&folder) {
                    match saito_extract::backdrop::stow_backdrop(&backdrop, &crate::games::copies()) {
                        Ok(_) => {
                            backdrop_ok = true;
                            save_collection_dir = false;
                        }
                        Err(why) => crate::errors::log("keeping the Legacy Collection's animated backdrop", &why),
                    }
                }
                if keep_copies {
                    let _ = saito_files::remove_dir_all(&folder);
                }
                backdrop_ok
            }
        };
        if !accepted {
            crate::errors::log("choosing the Legacy Collection's folder", &format_args!("{} holds no game wanted whole", folder.display()));
            if self.shell.games.incomplete().is_none() {
                self.shell.ask_for_source(UserError::NoLegacyCollection);
            }
            return;
        }
        if save_collection_dir {
            self.shell.settings.add_legacy_collection(folder);
            self.shell.save_settings();
        }
        #[cfg(gp_editor)]
        self.shell.gp_reload_hd_art();
        self.shell.looks.reset_backdrop_retry();
        if !self.shell.still {
            let source = self.shell.games.backdrop_source();
            self.shell.looks.sync_backdrop_source(&self.shell.ui(), source);
        }
        let shown = self.shell.screen;
        if shown == ScreenId::Settings {
            self.call(shown, |s, shell| s.show(shell));
        }
        self.settle();
    }

    /// A choice of a select's list (none: the list closed without one).
    fn picked(&mut self, choice: Option<i32>) {
        let Some(picking) = self.shell.close_picker() else { return };
        if let Some(choice) = choice {
            self.call(picking.owner, |s, shell| s.choose(shell, &picking.key.id, picking.key.index, choice));
        }
    }

    /// Esc, the pad's east button, the header's Back: out of what is open over the screen, else back within
    /// the screen, else to the menu.
    fn back(&mut self) {
        if self.shell.picking.is_some() {
            self.picked(None);
        } else if self.shell.close_game_picker() {
            self.shell.sound.play(Cue::Back);
        } else if let Some(cancel) = self.shell.dialog.as_ref().map(|d| d.cancel) {
            self.answer(cancel);
        } else if self.shell.tournament_color_dialog.is_some() {
            crate::screens::settings::close_tournament_color_dialog(&mut self.shell);
            self.shell.sound.play(Cue::Back);
        } else if self.shell.ui_color_dialog.is_some() {
            crate::screens::settings::close_ui_color_dialog(&mut self.shell);
            self.shell.sound.play(Cue::Back);
        } else if self.shell.battle.as_ref().is_some_and(Battle::menu_open) {
            if !crate::screens::practice::close_cs_prob_dialog(&mut self.shell) {
                self.shell.close_menu();
            }
        } else {
            let shown = self.shell.screen;
            let within = self.call(shown, |s, shell| s.back(shell)).unwrap_or(false);
            if !within && shown != ScreenId::Menu {
                self.shell.go(ScreenId::Menu);
            }
            if within || shown != ScreenId::Menu {
                self.shell.sound.play(Cue::Back);
            }
        }
        self.settle();
    }

    /// Android system Back button / gesture: steps back in EXE4.5 Tactics when supported, opens the battle menu
    /// in-fight, dismisses overlays/edits/sub-views or returns to the main menu, and returns `false` at the root
    /// menu so Android can move the task to background.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn system_back(&mut self) -> bool {
        self.shell.finish_swap();
        let has_overlay = self.shell.picking.is_some()
            || self.shell.game_picker.is_some()
            || self.shell.dialog.is_some()
            || self.shell.tournament_color_dialog.is_some()
            || self.shell.ui_color_dialog.is_some()
            || self.shell.nav.editing()
            || self.shell.nav.grabbed()
            || self.shell.battle.as_ref().is_some_and(Battle::menu_open);
        let (versus, loading) = {
            let ui = self.shell.ui();
            let shell_ui = ui.global::<saito_ui::Shell>();
            (shell_ui.get_versus(), shell_ui.get_loading())
        };
        let battle_has_keys = self.shell.battle_has_keys();
        let tactics_back = if battle_has_keys && !self.shell.keys_kept() {
            self.shell
                .battle
                .as_ref()
                .map_or(saito_frontend::player::TacticsBack::Unhandled, |b| b.stage.player.tactics_back_state())
        } else {
            saito_frontend::player::TacticsBack::Unhandled
        };
        match decide_system_back(battle_has_keys, tactics_back, has_overlay, versus, loading, self.shell.screen) {
            SystemBackAction::TacticsBack => {
                if let Some(b) = self.shell.battle.as_mut() {
                    b.stage.player.press_tactics_back();
                }
                true
            }
            SystemBackAction::OpenBattleMenu => {
                self.shell.open_menu();
                self.settle();
                true
            }
            SystemBackAction::Back => {
                self.act(Action::Back);
                true
            }
            SystemBackAction::Ignore => true,
            SystemBackAction::Background => false,
        }
    }

    /// One of the menus' actions, from a key or a pad's button. It acts at once: a screen still leaving is
    /// gone, and if the controls it is for don't exist yet (the screen was shown this frame) it is done as
    /// soon as they do.
    pub fn act(&mut self, action: Action) {
        self.shell.finish_swap();
        if self.shell.nav.waiting() {
            if self.pending.len() < 8 {
                self.pending.push((action, 0));
            }
            return;
        }
        // A field being edited is left first: Back restores its text, anything else confirms it; a move then
        // moves on, and a press was the edit's own.
        if self.shell.nav.editing() {
            let did = self.shell.nav.end_edit(action != Action::Back);
            self.did(did);
            if matches!(action, Action::Back | Action::Confirm | Action::Menu) {
                return;
            }
        }
        // A setting taken (Enter on it): Left and Right change it, Enter and Back let it go; anything else lets it go
        // and does what it does.
        if self.shell.nav.grabbed() {
            match action {
                Action::Left | Action::Right => {}
                Action::Confirm | Action::Back => {
                    self.shell.nav.let_go();
                    self.shell.sound.play(if action == Action::Back { Cue::Back } else { Cue::Pick });
                    self.settle();
                    return;
                }
                _ => self.shell.nav.let_go(),
            }
        }
        let ui = self.shell.ui();
        let over = self.shell.dialog.is_some()
            || self.shell.picking.is_some()
            || self.shell.game_picker.is_some()
            || self.shell.tournament_color_dialog.is_some()
            || self.shell.ui_color_dialog.is_some();
        let debouncing = self.shell.game_switch_debouncing();
        // (A view whose keys are its own takes them first: `Screen::claim`.)
        if !over && !debouncing && !self.shell.nav.grabbed() {
            let hearer = self.hearer();
            if self.call(hearer, |s, shell| s.claim(shell, action)).unwrap_or(false) {
                self.settle();
                return;
            }
        }
        // (A page that scrolls with nothing in it to move to is the screen's to scroll: `Screen::scroll`.)
        if !over && matches!(action, Action::Up | Action::Down | Action::PageUp | Action::PageDown | Action::Home | Action::End) {
            let hearer = self.hearer();
            if self.call(hearer, |s, shell| s.scroll(shell, action)).unwrap_or(false) {
                self.settle();
                return;
            }
        }
        // (A move the screen makes itself, where the controls' places don't say where it goes: `Screen::route`.)
        if !over && !self.shell.nav.grabbed() && matches!(action, Action::Up | Action::Down | Action::Left | Action::Right | Action::NextFocus | Action::PreviousFocus) {
            let hearer = self.hearer();
            if self.call(hearer, |s, shell| s.route(shell, action)).unwrap_or(false) {
                self.shell.sound.play(Cue::Cursor);
                self.settle();
                return;
            }
        }
        match action {
            Action::Up | Action::Down | Action::Left | Action::Right => {
                let dir = match action {
                    Action::Up => Direction::Up,
                    Action::Down => Direction::Down,
                    Action::Left => Direction::Left,
                    _ => Direction::Right,
                };
                let before = self.shell.nav.focused().cloned();
                let did = self.shell.nav.go(&ui, dir);
                if self.shell.nav.focused() != before.as_ref() {
                    self.shell.sound.play(Cue::Cursor);
                }
                self.did(did);
            }
            Action::NextFocus | Action::PreviousFocus => {
                self.shell.nav.tab(&ui, action == Action::PreviousFocus);
                self.shell.sound.play(Cue::Cursor);
            }
            Action::PageUp => self.shell.nav.rows(&ui, -1, true),
            Action::PageDown => self.shell.nav.rows(&ui, 1, true),
            Action::Home => self.shell.nav.rows(&ui, i32::MIN, false),
            Action::End => self.shell.nav.rows(&ui, i32::MAX, false),
            Action::Confirm => {
                self.shell.nav.pressed(&ui);
                let did = self.shell.nav.confirm(&ui);
                // (A setting taken: its own sound, as a choice's.)
                if self.shell.nav.grabbed() {
                    self.shell.sound.play(Cue::Pick);
                }
                self.did(did);
            }
            // (The pad's START: it shuts the battle's menu it opened. Elsewhere it does nothing: A confirms.)
            Action::Menu if self.shell.battle.as_ref().is_some_and(Battle::menu_open) && !over => self.shell.close_menu(),
            Action::Menu => {}
            Action::Back => self.back(),
            Action::Previous | Action::Next if self.shell.game_picker.is_some() => {
                self.shell.sound.play(Cue::Cursor);
                self.shell.step_game_picker_tab(if action == Action::Previous { -1 } else { 1 });
            }
            Action::Previous | Action::Next | Action::Delete | Action::Alternate if !over => {
                let taken = if debouncing {
                    false
                } else {
                    let hearer = self.hearer();
                    self.call(hearer, |s, shell| s.action(shell, action)).unwrap_or(false)
                };
                // The shoulders change the game where the header offers it.
                if !taken && self.shell.battle.is_none() && self.shell.screen != ScreenId::Settings {
                    match action {
                        Action::Previous => self.did(Did::Step(Key::new("game", 0), -1)),
                        Action::Next => self.did(Did::Step(Key::new("game", 0), 1)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        self.settle();
    }

    /// What the UI's callbacks say: a click, an arrow, a field's edit.
    pub fn input(&mut self, input: NavInput) {
        // (A click on a screen that is leaving is on nothing: its controls are going.)
        if self.shell.swap.is_some() && matches!(input, NavInput::Activate(..) | NavInput::Step(..) | NavInput::Choose(..) | NavInput::Point(..) | NavInput::Hover(..)) {
            return;
        }
        if self.shell.suppress_menu_click && matches!(input, NavInput::Activate(..) | NavInput::Step(..) | NavInput::Choose(..)) {
            return;
        }
        let ui = self.shell.ui();
        match input {
            NavInput::Activate(id, index) => {
                let did = self.shell.nav.clicked(&ui, &id, index);
                self.did(did);
            }
            NavInput::Step(id, index, by) => {
                if self.shell.nav.editing() {
                    let did = self.shell.nav.end_edit(true);
                    self.did(did);
                }
                self.did(Did::Step(Key::new(&id, index), by));
            }
            NavInput::Choose(id, index, choice) => {
                if id.starts_with("tcolor.") {
                    crate::screens::settings::choose_tournament_color(&mut self.shell, &id, index, choice);
                } else if id.starts_with("ucolor.") {
                    crate::screens::settings::choose_ui_color_dialog(&mut self.shell, &id, index, choice);
                } else if !self.shell.game_switch_debouncing() {
                    let hearer = self.hearer_of(&id);
                    self.call(hearer, |s, shell| s.choose(shell, &id, index, choice));
                }
            }
            NavInput::Point(id, index) => {
                self.shell.nav.used_pointer();
                let did = self.shell.nav.pointed(&id, index);
                self.did(did);
            }
            // (A phone has no hover: a tap's touch isn't one. A row that comes under a pointer left still, as the
            // keys scroll its list, isn't one the pointer went to: the keys were used last.)
            NavInput::Hover(id, index, on) => {
                if !self.shell.scale.handheld() && (!on || self.shell.nav.pointing()) {
                    let hearer = self.hearer_of(&id);
                    self.call(hearer, |s, shell| s.hovered(shell, &id, index, on));
                }
            }
            NavInput::EditBegan(text) => {
                let did = self.shell.nav.edit_began(&text);
                self.did(did);
                #[cfg(target_arch = "wasm32")]
                self.lay_entry();
            }
            NavInput::Edited(text) => {
                let did = self.shell.nav.edited(&text);
                self.did(did);
            }
            NavInput::EditDone(text) => {
                self.shell.nav.edited(&text);
                let did = self.shell.nav.end_edit(true);
                let entered = if let Did::Edit { key, .. } = &did { Some(key.clone()) } else { None };
                self.did(did);
                // (Enter, which is what ends an edit here: the field's purpose follows.)
                if let Some(key) = entered
                    && !key.id.starts_with("tcolor.")
                    && !key.id.starts_with("ucolor.")
                {
                    let hearer = self.hearer_of(&key.id);
                    self.call(hearer, |s, shell| s.submitted(shell, &key.id, key.index));
                    self.settle();
                }
            }
            // (The mouse on the on-screen pad: one pointer, through the UI. Fingers come by `touched`.)
            // (A button's bit: the GBA's ten, and the party battle's switches, 14 and 15.)
            NavInput::Touch(bit, down) => {
                let before = self.shell.touch.held();
                self.shell.touch.press(down.then_some(bit.clamp(0, 15) as u8));
                self.shell.show_pad();
                if self.gp_pad_active() {
                    self.gp_pad_press(before);
                }
            }
            NavInput::PadKey(bit, rect) => self.shell.touch.place(bit.clamp(0, 15) as u8, rect),
            NavInput::Picture { kind, button, x, y } => self.shell.picture_pointer(kind, button, x, y),
            NavInput::PictureScroll { x, y, delta_y } => self.shell.picture_scroll(x, y, delta_y),
            NavInput::QuickShout => self.shell.quick_shout(),
            NavInput::TouchModern(down) => self.shell.set_touch_modern(down),
            NavInput::TouchBackSpecial(down) => self.shell.set_touch_back_special(down),
            NavInput::TouchLayout(edit) => self.edit_touch_layout(edit),
        }
        self.settle();
    }

    fn edit_touch_layout(&mut self, edit: TouchLayoutEdit) {
        if self.shell.dialog.is_some() {
            return;
        }
        match edit {
            TouchLayoutEdit::Select(idx) => {
                let clamped = idx.clamp(0, TouchPadLayout::LAST_CONTROL);
                let ui = self.shell.ui();
                let view = ui.global::<saito_ui::SettingsView>();
                if view.get_touch_selected() != clamped {
                    view.set_touch_selected(clamped);
                    crate::haptics::tap();
                }
            }
            TouchLayoutEdit::ToggleAction(index) => {
                if let Some(action) = self.shell.settings.touch_pad_layout.landscape.action_mut(index) {
                    action.hidden = !action.hidden;
                    self.shell.apply_touch_pad_layout();
                    self.shell.save_settings();
                    crate::haptics::tap();
                }
            }
            TouchLayoutEdit::Move { landscape, index, dx, dy } => {
                if !dx.is_finite() || !dy.is_finite() {
                    return;
                }
                if let Some(ctrl) = self.shell.settings.touch_pad_layout.for_orientation_mut(landscape).get_mut(index) {
                    ctrl.dx = dx.clamp(-1.0, 1.0);
                    ctrl.dy = dy.clamp(-1.0, 1.0);
                    self.shell.apply_touch_pad_layout();
                }
            }
            TouchLayoutEdit::Scale { landscape, index, delta } => {
                if !delta.is_finite() {
                    return;
                }
                if let Some(ctrl) = self.shell.settings.touch_pad_layout.for_orientation_mut(landscape).get_mut(index) {
                    let next = ((ctrl.scale + delta) * 10.0).round() / 10.0;
                    let clamped = next.clamp(TOUCH_SCALE_MIN, TOUCH_SCALE_MAX);
                    if (clamped - ctrl.scale).abs() > f32::EPSILON {
                        ctrl.scale = clamped;
                        self.shell.apply_touch_pad_layout();
                        self.shell.save_settings();
                        self.shell.sound.play(Cue::Cursor);
                        crate::haptics::tap();
                    }
                }
            }
            TouchLayoutEdit::Reset { landscape } => {
                self.shell.sound.play(Cue::Pick);
                crate::screens::settings::ask_reset_touch_layout(&mut self.shell, landscape);
            }
            TouchLayoutEdit::Rotate => {
                self.shell.toggle_editor_orientation();
                self.shell.sound.play(Cue::Pick);
                crate::haptics::tap();
            }
            TouchLayoutEdit::Commit => {
                self.shell.save_settings();
            }
            TouchLayoutEdit::Close => {
                if self.shell.ui().global::<saito_ui::SettingsView>().get_touch_editor() {
                    self.shell.save_settings();
                    self.back();
                }
            }
        }
    }

    /// The modifiers held changed.
    pub fn modifiers(&mut self, shift: bool, primary: bool, chord: bool) {
        self.shell.shift = shift;
        self.shell.primary = primary;
        self.shell.chord = chord;
    }

    /// What the field being edited says (its keys that leave it, on the desktop; the browser's input laid over it,
    /// all it says: `crate::page::text_entry`).
    pub fn entry(&mut self, entry: Entry) {
        if !self.shell.nav.editing() {
            return;
        }
        let ui = self.shell.ui();
        match entry {
            Entry::Changed(text) => {
                self.input(NavInput::Edited(text));
                // (The field says what the app kept of it, which the input over it shows: `Nav.edit-kept`.)
                let nav = ui.global::<saito_ui::Nav>();
                nav.set_edit_heard(nav.get_edit_heard() + 1);
            }
            Entry::Done(text) => self.input(NavInput::EditDone(text)),
            Entry::Canceled => {
                let did = self.shell.nav.end_edit(false);
                self.did(did);
            }
            Entry::Left => {
                let did = self.shell.nav.end_edit(true);
                self.did(did);
            }
            Entry::Up | Entry::Down => {
                let did = self.shell.nav.end_edit(true);
                self.did(did);
                self.shell.nav.go(&ui, if entry == Entry::Up { Direction::Up } else { Direction::Down });
            }
            Entry::Tab { back } => {
                let did = self.shell.nav.end_edit(true);
                self.did(did);
                self.shell.nav.tab(&ui, back);
            }
        }
    }

    /// In the browser, a field's edit just begun gets the input laid over it (the canvas has no input method), in
    /// the field's place, with its text.
    #[cfg(target_arch = "wasm32")]
    fn lay_entry(&mut self) {
        let Some((place, text, all)) = self.entry_place() else { return };
        crate::page::text_entry::open(place, &text, all, |entry| {
            crate::with_app(|app| {
                app.entry(entry);
                app.settle();
            })
        });
    }

    /// Where the field being edited is, in the window's units, with its text and whether all of it is selected.
    #[cfg(target_arch = "wasm32")]
    fn entry_place(&self) -> Option<(crate::page::text_entry::Place, String, bool)> {
        let (rect, text, all) = self.shell.nav.edited_field()?;
        let ui = self.shell.ui();
        let window = ui.window();
        let width = window.size().to_logical(window.scale_factor()).width;
        Some((crate::page::text_entry::Place { x: rect.x, y: rect.y, width: rect.w, height: rect.h, window_width: width }, text, all))
    }

    /// The input method started or stopped composing.
    pub fn composing(&mut self, composing: bool) {
        self.shell.composing = composing;
    }

    /// The window's size or the display's scale changed: the layout is fitted to it before the next frame.
    pub fn resized(&mut self) {
        let had_picker = self.shell.picker_open();
        let turned = self.shell.fit_window();
        if turned {
            self.shell.refresh();
        }
        if turned || (had_picker && !self.shell.picker_open()) {
            self.settle();
        }
        // (In the browser, an edit's input goes where its field is laid out now: after the layout has placed it.)
        #[cfg(target_arch = "wasm32")]
        if crate::page::text_entry::is_open() {
            slint::Timer::single_shot(std::time::Duration::from_millis(100), || {
                crate::with_app(|app| {
                    if let Some((place, _, _)) = app.entry_place() {
                        crate::page::text_entry::place(place);
                    }
                })
            });
        }
    }

    /// The pointer moved, clicked or scrolled: the cursor hides. False in the screenshot pass, which takes no
    /// pointer (a mouse left over its window would light what it is on).
    pub fn pointer(&mut self) -> bool {
        if self.shell.still {
            return false;
        }
        self.shell.nav.used_pointer();
        self.shell.last_input = Some(Instant::now());
        true
    }

    /// Update the tracked cursor position (in logical window units), or clear it when leaving the window.
    pub fn cursor_moved(&mut self, pos: Option<(f32, f32)>) {
        self.shell.cursor_pos = pos;
    }

    /// A mouse button pressed or released on the window, before Slint sees it.
    /// Returns true if the event should be swallowed (`PreventDefault`) instead of reaching Slint.
    pub fn mouse_input(&mut self, button: MouseButton, state: ElementState) -> bool {
        if !self.pointer() {
            return true;
        }
        let now = Instant::now();
        if state == ElementState::Released {
            self.shell.keys.mouse(&self.shell.bindings, button, false, now);
            if let Some(i) = self.shell.swallow_mouse_up.iter().position(|&b| b == button) {
                self.shell.swallow_mouse_up.swap_remove(i);
                return true;
            }
            return false;
        }
        self.shell.suppress_menu_click = false;
        if self.shell.battle_has_keys() {
            let custom_open = self
                .shell
                .battle
                .as_ref()
                .is_some_and(|b| b.stage.player.battle().round.mode == saito_battle::battle::mode::CUSTOM);
            let full = self.shell.battle.as_ref().is_some_and(|b| b.full);
            let ui = self.shell.ui();
            let shell = ui.global::<saito_ui::Shell>();
            // Bound left/right mouse buttons must not fire battle inputs while
            // Slint's pointer handler owns Tactics clicks and right-click back.
            let tactics_click = matches!(button, MouseButton::Left | MouseButton::Right) && shell.get_screen_pointer()
                && self.shell.battle.as_ref().is_some_and(|b| b.stage.player.battle().tactics.is_some());
            if !self.shell.keys_kept() && !custom_open && !tactics_click && !shell.get_connection_open() && (full || self.shell.in_battle_picture()) {
                self.shell.keys.mouse(&self.shell.bindings, button, true, now);
            }
            return false;
        }
        let over = self.shell.dialog.is_some() || self.shell.picking.is_some() || self.shell.nav.editing();
        if !over {
            let hearer = self.hearer();
            let taken = self.call(hearer, |s, shell| s.mouse(shell, button)).unwrap_or(false);
            self.settle();
            if taken {
                if !self.shell.swallow_mouse_up.contains(&button) {
                    self.shell.swallow_mouse_up.push(button);
                }
                return true;
            }
        }
        false
    }

    /// The window lost the keyboard: nothing is held.
    pub fn unfocused(&mut self) {
        self.shell.keys.release();
        self.shell.cursor_pos = None;
        self.shell.swallow_mouse_up.clear();
        self.shell.touch.clear();
        self.shell.menu_swipe.clear();
        self.shell.suppress_menu_click = false;
        self.shell.show_pad();
    }

    fn menu_touch(&mut self, finger: u64, phase: TouchPhase, x: f64, y: f64) {
        if matches!(phase, TouchPhase::Started) {
            self.shell.suppress_menu_click = false;
        }
        if !self.screen(self.shell.screen).is_some_and(Screen::can_swipe_game) || !self.shell.can_swipe_menu() {
            self.shell.menu_swipe.clear();
            return;
        }
        let unit = (self.shell.scale.os * self.shell.scale.unit).max(0.01);
        if let Some(by) = self.shell.menu_swipe.event(finger, phase, x as f32 / unit, y as f32 / unit) {
            self.shell.suppress_menu_click = true;
            self.did(Did::Step(Key::new("game", 0), by));
            crate::haptics::tap();
        }
    }

    fn gp_pad_active(&self) -> bool {
        if !self.shell.gp_in_battle || self.shell.dialog.is_some() || self.hearer() != ScreenId::Gp {
            return false;
        }
        let ui = self.shell.ui();
        let gp = ui.global::<saito_ui::GpView>();
        gp.get_touch_pad() && !gp.get_battle_menu() && !gp.get_result_shown()
    }

    fn gp_pad_press(&mut self, before: u16) {
        let pressed = self.shell.touch.held() & !before;
        if pressed != 0 {
            self.call(ScreenId::Gp, |s, shell| s.activate(shell, "gp.touch", i32::from(pressed)));
            self.settle();
        }
    }

    /// A finger on the window (`main`'s winit hook, before Slint; `x` and `y` in the display's pixels): the
    /// on-screen pad's, if it came down on one of its buttons while the battle has them. True if it was the
    /// pad's (Slint doesn't get it); false and it goes on to Slint, as a pointer.
    pub fn touched(&mut self, finger: u64, phase: TouchPhase, x: f64, y: f64) -> bool {
        // (The pad is on screen upright, and over the picture on a phone held sideways while enabled.)
        let pad = self.shell.scale.phone
            || (self.shell.ui().global::<Theme>().get_phone_app() && self.shell.settings.landscape_touch_pad);
        let gp_pad = self.gp_pad_active();
        if !gp_pad && !(pad && self.shell.battle_has_keys()) {
            self.shell.touch.clear();
            self.shell.show_pad();
            self.menu_touch(finger, phase, x, y);
            let ui = self.shell.ui();
            let drag = ui.global::<saito_ui::Drag>();
            if drag.get_on() {
                let scale = ui.window().scale_factor().max(0.01);
                let (lx, ly) = (x as f32 / scale, y as f32 / scale);
                let from = drag.get_from();
                match phase {
                    TouchPhase::Moved => {
                        let at = drag.invoke_touch_move(lx, ly);
                        if at >= 0 {
                            self.input(NavInput::Choose("drag-over".into(), from, at));
                        }
                        return true;
                    }
                    TouchPhase::Ended => {
                        let at = drag.invoke_touch_move(lx, ly);
                        if at >= 0 {
                            self.input(NavInput::Choose("drag-drop".into(), from, at));
                        }
                        drag.invoke_finish_touch_drop();
                        return false;
                    }
                    TouchPhase::Cancelled => {
                        drag.invoke_end();
                        return false;
                    }
                    TouchPhase::Started => {}
                }
            } else if drag.get_holding() {
                match phase {
                    TouchPhase::Moved => {
                        let scale = ui.window().scale_factor().max(0.01);
                        drag.invoke_touch_hold_move(x as f32 / scale, y as f32 / scale);
                    }
                    TouchPhase::Cancelled => drag.invoke_end(),
                    TouchPhase::Started | TouchPhase::Ended => {}
                }
            } else if matches!(phase, TouchPhase::Cancelled) && !drag.get_list().is_empty() {
                drag.invoke_end();
            }
            return false;
        }
        self.shell.menu_swipe.clear();
        let unit = (self.shell.scale.os * self.shell.scale.unit).max(0.01);
        let (x, y) = (x as f32 / unit, y as f32 / unit);
        let (before, was_under) = (self.shell.touch.held(), self.shell.touch.under(finger));
        let taken = match phase {
            TouchPhase::Started => self.shell.touch.down(finger, x, y),
            TouchPhase::Moved => self.shell.touch.moved(finger, x, y),
            TouchPhase::Ended | TouchPhase::Cancelled => self.shell.touch.up(finger),
        };
        // (A button newly held is a press, timed as a key's is.)
        if self.shell.touch.held() & !before != 0 {
            self.shell.keys.pressed.push(Instant::now());
            self.shell.nav.used_pointer();
        }
        // (The finger came down on a button, or slid onto another: a light tap felt, on a phone.)
        let under = self.shell.touch.under(finger);
        if under.is_some() && under != was_under {
            crate::haptics::tap();
        }
        self.shell.show_pad();
        if gp_pad {
            self.gp_pad_press(before);
        }
        taken
    }

    /// A key of the window, before Slint sees it. True if it was the app's (Slint doesn't get it); false and
    /// it goes on to Slint (a text field being typed in, a shortcut of the system's).
    pub fn key(&mut self, event: &KeyEvent) -> bool {
        let PhysicalKey::Code(code) = event.physical_key else { return false };
        self.key_of(code, event.state == ElementState::Pressed, event.text.as_ref().map(|t| t.to_string()), event.repeat)
    }

    /// [`App::key`], of a key's parts: what it is, whether it went down, the text it types, whether it is a
    /// held key's repeat. (The screenshot pass presses keys through here, as the window does.)
    pub fn key_of(&mut self, code: KeyCode, pressed: bool, text: Option<String>, repeat: bool) -> bool {
        let now = Instant::now();
        // The battle's buttons follow the keys whatever has them, so none sticks.
        self.shell.keys.key(&self.shell.bindings, code, pressed, repeat, now);
        let editing = self.shell.nav.editing();
        if !pressed {
            self.shell.keys.moving.let_go(code);
            return !editing;
        }
        // A move held repeats on the app's clock (`App::repeat_key`), not the system's; a text field being edited
        // keeps the system's.
        if self.moves(code) {
            if !repeat {
                self.shell.keys.moving.start(code, now);
            } else if !editing {
                return true;
            }
        }
        self.key_down(code, text, repeat, now)
    }

    /// Whether `code` held repeats as a move does in the menus (`Action::repeats`, a scroll; while a battle's owner
    /// keeps the keys from it, the keys bound to Up and Down too).
    fn moves(&self, code: KeyCode) -> bool {
        let (shift, bindings) = (self.shell.shift, &self.shell.bindings);
        scroll_key(code, shift).is_some()
            || menu_action(code, shift, bindings).is_some_and(Action::repeats)
            || (self.shell.battle_has_keys() && self.shell.keys_kept() && matches!(bindings.of_key(code), Some(keys::UP | keys::DOWN)))
    }

    /// The move key held, repeated on the app's clock (`Keys::moving`), while no text field is being edited.
    fn repeat_key(&mut self, now: Instant) {
        if self.shell.nav.editing() {
            return;
        }
        if let Some(code) = self.shell.keys.moving.due(now) {
            self.key_down(code, None, true, now);
        }
    }

    /// A key pressed, or a held one's repeat: the battle's, a text field's, a screen's, or the menus'.
    fn key_down(&mut self, code: KeyCode, text: Option<String>, repeat: bool, now: Instant) -> bool {
        let editing = self.shell.nav.editing();
        self.shell.last_input = Some(now);
        let press = KeyPress { code, text, repeat, shift: self.shell.shift, primary: self.shell.primary };
        // The battle has the keys: Esc is saito's menu, a key bound to no button may be its owner's.
        if self.shell.battle_has_keys() {
            self.shell.nav.used_keys(false);
            if code == KeyCode::Escape {
                self.shell.open_menu();
            } else if self.shell.keys_kept() {
                // (Kept from the battle by its owner: the moves scroll what it shows, the arrows or the keys bound
                // to Up and Down, and so do Shift's scrolls.)
                if let Some(by) = scroll_key(code, self.shell.shift) {
                    self.scroll(by);
                    return true;
                }
                let action = match self.shell.bindings.of_key(code) {
                    Some(keys::UP) => Some(Action::Up),
                    Some(keys::DOWN) => Some(Action::Down),
                    _ => menu_action(code, self.shell.shift, &self.shell.bindings),
                };
                if let Some(action) = action {
                    self.scroll_kept(action);
                }
            } else if self.shell.bindings.of_key(code).is_none() && !repeat {
                let hearer = self.hearer();
                self.call(hearer, |s, shell| s.key(shell, &press));
                self.settle();
            }
            return true;
        }
        // A text field being edited: the keys are its own, but those that leave it.
        if editing {
            if self.shell.composing {
                return false;
            }
            let entry = match code {
                KeyCode::Escape => Entry::Canceled,
                KeyCode::ArrowUp => Entry::Up,
                KeyCode::ArrowDown => Entry::Down,
                KeyCode::Tab => Entry::Tab { back: self.shell.shift },
                _ => return false,
            };
            self.entry(entry);
            self.shell.nav.used_keys(false);
            return true;
        }
        let over = self.shell.dialog.is_some()
            || self.shell.picking.is_some()
            || self.shell.game_picker.is_some()
            || self.shell.tournament_color_dialog.is_some()
            || self.shell.ui_color_dialog.is_some();
        let debouncing = self.shell.game_switch_debouncing();
        if self.shell.chord {
            // Ctrl and Alt can themselves be GBA buttons, including either half of GP's L+R.
            if !over && !debouncing && self.shell.gp_in_battle && self.hearer() == ScreenId::Gp
                && self.shell.bindings.of_key(code).is_some()
            {
                let taken = self.call(ScreenId::Gp, |s, shell| s.key(shell, &press)).unwrap_or(false);
                self.settle();
                if taken {
                    self.shell.nav.used_keys(false);
                    return true;
                }
            }
            if press.primary && !over && !debouncing {
                let hearer = self.hearer();
                let taken = self.call(hearer, |s, shell| s.shortcut(shell, &press)).unwrap_or(false);
                self.settle();
                if taken {
                    self.shell.nav.used_keys(false);
                    return true;
                }
            }
            return false;
        }
        // The screen may want the key for itself (a key being bound, a letter that acts on a row).
        if !over && !debouncing {
            let hearer = self.hearer();
            let taken = self.call(hearer, |s, shell| s.key(shell, &press)).unwrap_or(false);
            self.settle();
            if taken {
                self.shell.nav.used_keys(false);
                return true;
            }
        }
        // A letter typed on a text field starts editing it.
        if self.shell.nav.on_field()
            && let Some(text) = press.text.as_deref().filter(|t| !t.is_empty() && t.chars().all(|c| !c.is_control()))
        {
            self.shell.nav.used_keys(false);
            self.shell.nav.begin_edit(&self.shell.ui(), text);
            return true;
        }
        // Shift with Page Up, Page Down, Home or End scrolls, the focus left where it is.
        if let Some(by) = scroll_key(code, self.shell.shift) {
            self.shell.nav.used_keys(false);
            self.scroll(by);
            return true;
        }
        let Some(action) = menu_action(code, self.shell.shift, &self.shell.bindings) else { return false };
        // (A key held repeats a move; a choice or a way back is pressed once.)
        if repeat && !action.repeats() {
            return true;
        }
        self.shell.nav.used_keys(false);
        self.act(action);
        true
    }

    // ---- The frame ---------------------------------------------------------------------------------------

    /// Before a frame is drawn at `now`: the window's scale, the pad, the games loading, the screens, the
    /// battle's ticks and its picture, the sound, the focus.
    /// A frame the window is about to draw: the app's clock (docs/app.md §1).
    pub fn frame(&mut self, now: Instant) {
        // (A phone's dialogs answer on the system's threads: what came is heard here, on the app's.)
        saito_dialogs::poll();
        self.shell.suppress_menu_click = false;
        // (The browser's input over a field goes once its edit has ended, however it ended.)
        #[cfg(target_arch = "wasm32")]
        if !self.shell.nav.editing() && crate::page::text_entry::is_open() {
            crate::page::text_entry::close();
        }
        let began = Instant::now();
        self.drawn_at = Some(now);
        let first = self.first_frame_after.as_ref().is_some_and(|(at, first)| first.is_none() && now > *at);
        self.shell.drawing = true;
        self.count(now, true);
        self.run(now);
        if first && let Some((_, seen)) = &mut self.first_frame_after {
            *seen = Some((now, Instant::now()));
        }
        self.slow.began = Some((began, began.elapsed()));
    }

    /// How long the window may go without drawing a frame before the timer runs the app's: three of a 60 Hz
    /// display's frames.
    const UNDRAWN: Duration = Duration::from_millis(50);

    /// The timer's turn (every 16 ms: `main.rs`): if the window hasn't drawn a frame for a while (it is
    /// minimized, hidden, covered or on another desktop: the system draws no frames for it) and something must
    /// go on all the same (a battle, the cards before one, a screen's link), the frame is run here, without
    /// its picture. So an online match keeps ticking and its link keeps being polled, and the other player
    /// doesn't see a stalled peer. True if it ran one. While the window draws, this does nothing: the frames
    /// are the window's, at its rate.
    pub fn idle(&mut self, now: Instant) -> bool {
        let wanted = self.shell.battle.is_some() || self.shell.loading_battle() || self.shell.stay_awake;
        if !wanted || self.drawn_at.is_some_and(|at| now.saturating_duration_since(at) < App::UNDRAWN) {
            return false;
        }
        self.shell.drawing = false;
        self.count(now, false);
        self.run(now);
        self.shell.drawing = true;
        true
    }

    /// `SAITO_PLAY_STATS`: every two seconds, how many frames the window drew and how many the timer ran.
    fn count(&mut self, now: Instant, drawn: bool) {
        let Some((since, by_window, by_timer)) = &mut self.clock_stats else { return };
        if drawn {
            *by_window += 1;
        } else {
            *by_timer += 1;
        }
        if now.saturating_duration_since(*since) >= Duration::from_secs(2) {
            eprintln!("clock stats: {by_window} frames drawn by the window, {by_timer} run by the timer");
            (*since, *by_window, *by_timer) = (now, 0, 0);
        }
    }

    fn run(&mut self, now: Instant) {
        // (The last frame was drawn, if the renderer didn't say so.)
        self.drawn();
        self.shell.showing.reset();
        // (A change no window event said, a phone's safe area: fitted just after this frame, as the window's events
        // are, since a renderer mustn't be resized while it draws, which this frame is part of.)
        if !self.refitting && self.shell.refit_wanted() {
            self.refitting = true;
            slint::Timer::single_shot(Duration::ZERO, || {
                crate::with_app(|app| {
                    app.refitting = false;
                    app.resized();
                })
            });
        }
        self.read_pad(now);
        self.repeat_key(now);
        self.tilt(now);
        self.follow_games();
        crate::nearby::frame(&mut self.shell, now);
        // (A change of game's colors a step further, plus live-tinted Legacy Collection animated backdrop.)
        if !self.shell.still {
            let source = self.shell.games.backdrop_source();
            self.shell.looks.sync_backdrop_source(&self.shell.ui(), source);
        }
        let pause_backdrop = self.shell.battle.as_ref().is_some_and(|b| b.full)
            && !self.shell.settings.animated_backdrop_in_battle;
        self.shell.looks.frame(&self.shell.ui(), now, pause_backdrop);
        let shown = self.shell.screen;
        for id in ScreenId::ALL {
            self.call(id, |s, shell| s.frame(shell, now, id == shown && shell.battle.as_ref().is_none_or(|b| !b.full)));
        }
        self.settle();
        // What must keep its time whatever covers the window: a battle, a screen's link, the screenshot pass.
        let awake = self.shell.battle.is_some()
            || self.shell.gp_in_battle
            || self.shell.loading_battle()
            || self.shell.stay_awake
            || self.shell.still;
        if awake != self.shell.awake.is_some() {
            self.shell.awake = awake.then(crate::lifecycle::Awake::new);
        }
        // The battle: loading behind the cards, or running.
        if let Some((owner, event)) = self.shell.load_battle(now) {
            self.call(owner, |s, shell| s.battle(shell, event));
            self.settle();
        }
        let mut samples = Vec::new();
        let (mut ticks, event) = self.shell.run_battle(now, &mut samples);
        // (What a screen played of its own this frame: a replay's viewer.)
        if let Some(own) = self.shell.own_ticks.take() {
            samples.append(&mut self.shell.own_samples);
            ticks = Some(ticks.unwrap_or(0) + own);
        }
        if let Some((owner, event)) = event {
            self.call(owner, |s, shell| s.battle(shell, event));
            self.settle();
        }
        for id in ScreenId::ALL {
            self.call(id, |s, shell| s.frame_end(shell, now));
        }
        self.settle();
        // The title / menu music plays on menu screens, muted inside the Music Library and during battles.
        let silent = |m: crate::battle::BattleMusic| m == crate::battle::BattleMusic::None;
        let in_battle = self.shell.battle.as_ref().is_some_and(|b| !silent(b.music))
            || self.shell.loading.as_ref().is_some_and(|l| !silent(l.music()))
            || (ticks.is_some() && !self.shell.battle.as_ref().is_some_and(|b| silent(b.music)));
        let in_music_library = self.shell.screen == ScreenId::Settings
            && self.shell.ui().global::<saito_ui::SettingsView>().get_music_library();
        let has_menu_audio = if self.shell.standalone() {
            self.shell.sound.custom_menu_music_key().is_some()
        } else {
            self.shell.ready().is_some()
        };
        self.shell.sound.want_music(!in_battle && !self.shell.gp_in_battle && !in_music_library && has_menu_audio);
        self.shell.sound.frame(now, ticks, &mut samples);
        // The screen that was leaving has left.
        if self.shell.swap.as_ref().is_some_and(|s| now >= s.at) {
            self.shell.finish_swap();
        }
        let ui = self.shell.ui();
        // The window's picture, only if something was shown in it this frame (`stage::Showing`): a screen with
        // nothing of its own shows its `Picture`'s ground, not what another presented last. (While a screen
        // leaves, it keeps what it had.)
        if self.shell.drawing
            && !self.shell.leaving()
            && let Some(shown) = self.shell.showing.tell()
        {
            ui.global::<saito_ui::Shell>().set_picture_shown(shown);
        }
        // The one focus, and where it is.
        let moved = self.shell.nav.settle(&ui, now, ui.global::<Theme>().get_motion());
        // What was pressed before its controls existed, now that they do (or after a few frames without).
        if !self.pending.is_empty() && self.shell.swap.is_none() {
            let waiting = self.shell.nav.waiting();
            let pending = std::mem::take(&mut self.pending);
            for (action, waited) in pending {
                if !waiting {
                    self.act(action);
                } else if waited < 6 {
                    self.pending.push((action, waited + 1));
                }
            }
        }
        if let Some(key) = moved
            && !matches!(key.id.as_str(), "back" | "game")
            && !key.id.starts_with("dialog.")
            && !key.id.starts_with("pick.")
            && !key.id.starts_with("gpick.")
        {
            let hearer = self.hearer_of(&key.id);
            self.call(hearer, |s, shell| s.focused(shell, &key.id, key.index));
            self.settle();
        }
    }

    /// The frame was drawn.
    pub fn drawn(&mut self) {
        if let Some(b) = &mut self.shell.battle {
            b.stage.drawn();
        }
        self.slow.drawn(self.shell.battle.as_ref());
    }

    /// The pad's presses: the battle's (its bound buttons are read as held), a screen's, or the menus'.
    fn read_pad(&mut self, now: Instant) {
        let events = self.shell.pad.poll(&self.shell.bindings, now);
        #[cfg(gp_editor)]
        if self.shell.gp_focused() {
            return;
        }
        if events.buttons.is_empty() && events.actions.is_empty() {
            return;
        }
        self.shell.last_input = Some(now);
        self.shell.nav.used_keys(true);
        if self.shell.battle_has_keys() {
            if let Some(at) = events.at {
                self.shell.keys.pressed.push(at);
            }
            // (Kept from the battle by its owner: the moves scroll what it shows.)
            if self.shell.keys_kept() {
                for action in events.actions {
                    self.scroll_kept(action);
                }
            }
            // (The guide button is saito's menu, as Esc is; a button bound to nothing may be the owner's.)
            for button in events.buttons {
                if button == saito_gamepad::Button::Guide {
                    self.shell.open_menu();
                } else if !self.shell.bindings.pad.contains(&button) {
                    let hearer = self.hearer();
                    self.call(hearer, |s, shell| s.button(shell, button));
                }
            }
            self.settle();
            return;
        }
        let over = self.shell.dialog.is_some()
            || self.shell.picking.is_some()
            || self.shell.game_picker.is_some()
            || self.shell.tournament_color_dialog.is_some()
            || self.shell.ui_color_dialog.is_some();
        let mut taken = false;
        if !over && !self.shell.game_switch_debouncing() && !self.shell.nav.editing() {
            for button in &events.buttons {
                let hearer = self.hearer();
                taken |= self.call(hearer, |s, shell| s.button(shell, *button)).unwrap_or(false);
            }
            self.settle();
        }
        if taken {
            return;
        }
        for action in events.actions {
            self.act(action);
        }
    }

    /// A scroll that leaves the focus where it is (the pad's right stick; Shift with Page Up, Page Down, Home or
    /// End): a view of the screen's own that the nav doesn't know of, if it has one (`Screen::scroll_view`), else
    /// the nav's page or list ([`crate::nav::Nav::scroll`]). Nothing under a battle that has the keys, unless its
    /// owner keeps them. A key's scroll that moves something sounds as a move does; the stick's is silent, as the
    /// wheel is.
    fn scroll(&mut self, by: Scroll) {
        if self.shell.battle_has_keys() && !self.shell.keys_kept() {
            return;
        }
        let over = self.shell.dialog.is_some()
            || self.shell.picking.is_some()
            || self.shell.game_picker.is_some()
            || self.shell.tournament_color_dialog.is_some()
            || self.shell.ui_color_dialog.is_some();
        let hearer = self.hearer();
        let mine = if over { None } else { self.call(hearer, |s, shell| s.scroll_view(shell, by)).flatten() };
        let moved = mine.unwrap_or_else(|| {
            let ui = self.shell.ui();
            self.shell.nav.scroll(&ui, by)
        });
        if moved && !matches!(by, Scroll::By(_)) {
            self.shell.sound.play(Cue::Cursor);
        }
        self.settle();
    }

    /// The pad's right stick, each frame: tilted, it scrolls by its tilt for the time since the frame before
    /// (`App::scroll`).
    fn tilt(&mut self, now: Instant) {
        let Some(speed) = self.shell.pad.scroll_speed() else {
            self.tilted = None;
            return;
        };
        // (Its first frame, and one after a stall, as one frame's worth.)
        let dt = self.tilted.map_or(FRAME, |at| now.saturating_duration_since(at)).min(3 * FRAME);
        self.tilted = Some(now);
        self.shell.last_input = Some(now);
        self.shell.nav.used_keys(true);
        self.scroll(Scroll::By(speed * dt.as_secs_f32()));
    }

    /// A move while the battle's owner keeps the keys from it: the owner's to scroll with.
    fn scroll_kept(&mut self, action: Action) {
        if matches!(action, Action::Up | Action::Down | Action::PageUp | Action::PageDown | Action::Home | Action::End) {
            let hearer = self.hearer();
            self.call(hearer, |s, shell| s.scroll(shell, action));
            self.settle();
        }
    }

    /// The loading screen as the games load (`follow_game_loading`), and, as the app starts, while its update is
    /// checked for, downloaded and installed (saito-updater): the bar the download's, and the line the update's. An
    /// update that failed is said in the footer; the app goes on as it is.
    fn follow_games(&mut self) {
        if saito_updater::supported()
            && self.shell.settings.check_updates
            && !self.shell.still
            && self.shell.last_bg_update_check.elapsed() >= Duration::from_secs(300)
        {
            let ui = self.shell.ui();
            let shell_ui = ui.global::<saito_ui::Shell>();
            let in_active_match = shell_ui.get_battle() != saito_ui::BattleKind::None || shell_ui.get_versus() || shell_ui.get_loading();
            if !in_active_match {
                self.shell.last_bg_update_check = Instant::now();
                let _ = self.shell.updates.check_background();
            }
        }
        let status = self.shell.updates.poll();
        let held = matches!(status, Status::Downloading { .. } | Status::Installing { .. }) || (status == Status::Checking && !self.shell.manual_update);
        self.follow_game_loading(held);
        let ui = self.shell.ui();
        let shell = ui.global::<saito_ui::Shell>();
        let words = ui.global::<saito_ui::UpdateWords>();
        shell.set_update_checking(status == Status::Checking);
        match status {
            Status::Idle => {
                shell.set_update_line("".into());
                if !shell.get_update_prompt_title().is_empty() {
                    shell.set_update_prompt_title("".into());
                    shell.set_update_prompt_version("".into());
                    shell.set_update_prompt_summary("".into());
                    shell.set_update_prompt_action("".into());
                }
                if self.shell.manual_update {
                    self.shell.manual_update = false;
                    ui.global::<saito_ui::SettingsView>().set_update_note("".into());
                }
            }
            Status::UpToDate => {
                self.shell.manual_update = false;
                shell.set_update_line("".into());
                let view = ui.global::<saito_ui::SettingsView>();
                let note = view.get_update_latest_note();
                view.set_update_note(note);
            }
            Status::CheckFailed => {
                let was_manual = std::mem::take(&mut self.shell.manual_update);
                shell.set_update_line("".into());
                if was_manual {
                    let view = ui.global::<saito_ui::SettingsView>();
                    let note = view.get_update_failed_note();
                    view.set_update_note(note);
                }
                shell.set_updating(words.get_failed());
            }
            Status::Failed => {
                let was_manual = std::mem::take(&mut self.shell.manual_update);
                shell.set_update_line("".into());
                if was_manual {
                    let view = ui.global::<saito_ui::SettingsView>();
                    let note = view.get_update_failed_note();
                    view.set_update_note(note);
                }
                shell.set_updating(words.get_failed());
                if self.shell.scale.handheld() && !self.shell.still && self.shell.dialog.is_none() {
                    self.shell.fail(UserError::UpdateFailed);
                }
            }
            Status::Checking => {
                if !self.shell.manual_update {
                    shell.set_loading(true);
                    shell.set_update_line(words.get_checking());
                }
            }
            Status::Available { version, summary } => {
                shell.set_update_line("".into());
                let title = words.get_available_label();
                if shell.get_update_prompt_title() != title || shell.get_update_prompt_version() != version.as_str() {
                    shell.set_update_prompt_title(title);
                    shell.set_update_prompt_version(version.into());
                    shell.set_update_prompt_summary(summary.into());
                    shell.set_update_prompt_action(words.get_update_now());
                }
            }
            Status::ReadyToRestart { version, summary } => {
                shell.set_update_line("".into());
                let title = words.get_ready_label();
                if shell.get_update_prompt_title() != title || shell.get_update_prompt_version() != version.as_str() {
                    shell.set_update_prompt_title(title);
                    shell.set_update_prompt_version(version.into());
                    shell.set_update_prompt_summary(summary.into());
                    shell.set_update_prompt_action(words.get_restart_now());
                }
            }
            Status::Downloading { version, progress } => {
                if std::mem::take(&mut self.shell.manual_update) {
                    ui.global::<saito_ui::SettingsView>().set_update_note("".into());
                }
                if !shell.get_update_prompt_title().is_empty() {
                    shell.set_update_prompt_title("".into());
                    shell.set_update_prompt_version("".into());
                    shell.set_update_prompt_summary("".into());
                    shell.set_update_prompt_action("".into());
                }
                shell.set_loading(true);
                shell.set_loading_progress(progress);
                shell.set_update_line(words.invoke_updating(version.into()));
            }
            Status::Installing { version } => {
                if std::mem::take(&mut self.shell.manual_update) {
                    ui.global::<saito_ui::SettingsView>().set_update_note("".into());
                }
                if !shell.get_update_prompt_title().is_empty() {
                    shell.set_update_prompt_title("".into());
                    shell.set_update_prompt_version("".into());
                    shell.set_update_prompt_summary("".into());
                    shell.set_update_prompt_action("".into());
                }
                shell.set_loading(true);
                shell.set_loading_progress(1.0);
                shell.set_update_line(words.invoke_updating(version.into()));
            }
        }
    }

    /// The games as they load: the bar while the selected one does, the screens shown again once it is ready (not
    /// while the app's update holds the loading screen: `update_held`), the others loaded behind it; one that can't
    /// load is passed over.
    fn follow_game_loading(&mut self, update_held: bool) {
        let ui = self.shell.ui();
        let shell = ui.global::<saito_ui::Shell>();
        self.shell.games.poll_downloads();
        // Settings also needs the OSS picker when a playable collection skips the no-games screen.
        shell.set_oss_enabled(self.shell.games.get(oss_compat::ROOT).is_some());
        shell.set_exe45_enabled(self.shell.games.get(exe45_compat::ROOT).is_some());
        // What the player is to be told of a game, once, by the game's name (the others go on loading, and
        // play): one that couldn't be loaded; no Legacy Collection to read its ROMs from, or one that lacks some
        // (where a game can be played: else the loading screen says it, with the way to its folder); content that
        // couldn't be downloaded (likewise). Not over another dialog, nor over a battle.
        if self.shell.dialog.is_none()
            && self.shell.battle.is_none()
            && !self.shell.loading_battle()
            && let Some(notice) = self.shell.games.take_notice()
        {
            match notice {
                Notice::LoadFailed(game) => self.shell.fail(UserError::LoadFailed { game: Shell::game_name(&game) }),
                Notice::NoSource if !self.shell.games.playable().is_empty() => self.shell.ask_for_source(UserError::NoLegacyCollection),
                Notice::NoSource => {}
                Notice::Incomplete(game) if !self.shell.games.playable().is_empty() => {
                    self.shell.ask_for_source(UserError::IncompleteCollection { game: Shell::game_name(&game) })
                }
                Notice::Incomplete(_) => {}
                Notice::DownloadFailed(game) if !self.shell.games.playable().is_empty() => {
                    self.shell.fail(UserError::DownloadFailed { game: Shell::game_name(&game) })
                }
                Notice::DownloadFailed(_) => {}
            }
        }
        if let Some(held) = self.shell.hold_loading {
            shell.set_loading(true);
            shell.set_loading_progress(held);
            return;
        }
        let Some(id) = self.shell.game.clone() else {
            // (A game that can be played since: its ROMs in a folder just chosen.)
            match self.shell.first_section(self.shell.settings.game.as_deref()) {
                Some(first) => self.shell.select_game(&first),
                // (The first start: the catalog of games is being read, and no game is known yet.)
                None if self.shell.games.reading_catalog() => {
                    shell.set_no_games(false);
                    shell.set_downloading(true);
                    shell.set_loading(true);
                    shell.set_loading_progress(0.0);
                }
                None => {
                    shell.set_no_games(true);
                    self.shell.show_no_content(&shell);
                    shell.set_loading(true);
                }
            }
            return;
        };
        // Standalone games load their own resources when opened.
        if self.shell.standalone() {
            if !update_held {
                shell.set_downloading(false);
                shell.set_loading(false);
                shell.set_loading_progress(1.0);
                if self.shell.announced.as_deref() != Some(id.as_str()) {
                    self.shell.announced = Some(id);
                    shell.set_startup_tip_index(-1);
                    self.shell.sync_menu_bgm();
                    self.shell.refresh();
                    self.settle();
                }
                self.step_background_preload();
            }
            return;
        }
        if let Some(due) = self.shell.game_load_due {
            if Instant::now() < due {
                return;
            }
            self.shell.flush_game_load_debounce();
        }
        // Start loading any cross-game custom main-menu BGM pack in parallel as soon as its ROMs are ready.
        self.shell.preload_menu_bgm_game();
        shell.set_downloading(matches!(self.shell.games.get(&id).map(|e| &e.state), Some(State::Downloading(_))));
        match self.shell.games.get(&id).map(|e| &e.state) {
            Some(State::Downloading(_)) => {
                shell.set_loading(true);
                shell.set_loading_progress(self.shell.games.progress(&id));
            }
            Some(State::Ready(_)) if self.shell.games.ready(&id).is_none() => {
                // Importing a volume can reload the selected game under the same id.
                self.shell.announced = None;
                // Its parts are read: build its Luau runtime off the UI thread so the loading bar stays live,
                // falling back to a synchronous load only if threading is unavailable (e.g. WASI).
                shell.set_loading(true);
                shell.set_loading_progress(self.shell.games.progress(&id));
                if !self.shell.games.is_loading_runtime(&id) && !self.shell.prewarm_runtime(&id, false) {
                    self.shell.runtime_due += 1;
                    if self.shell.runtime_due > 2 {
                        self.shell.runtime_due = 0;
                        self.shell.games.load_runtime(&id);
                    }
                }
            }
            // (Ready, and shown once the update lets the loading screen go.)
            Some(State::Ready(_)) if update_held => {}
            Some(State::Ready(ready)) => {
                shell.set_loading(false);
                shell.set_loading_progress(1.0);
                if self.shell.announced.as_deref() != Some(id.as_str()) {
                    shell.set_startup_tip_index(-1);
                    let ready = ready.clone();
                    self.shell.announced = Some(id.clone());
                    self.shell.sound.use_game(&id, &ready.loaded);
                    self.shell.sync_menu_bgm();
                    // In the look of the content it plays: content downloaded after the game was shown, or a newer
                    // revision of it, may state another (the same look changes nothing).
                    self.shell.looks.show(&ui, Some(&id), 0);
                    self.shell.refresh();
                    self.settle();
                }
                self.step_background_preload();
            }
            state @ (Some(State::Failed) | Some(State::NoRoms) | Some(State::NoContent { .. }) | None) => {
                // It can't be played: BN6 if it can be, else the first that can (`Games::first_choice`). One that
                // couldn't be loaded, whose ROMs aren't found, or
                // whose content couldn't be downloaded, is told above, by its name; one asked for that isn't there,
                // as something gone wrong.
                let told = state.is_some();
                self.shell.game = None;
                match self.shell.first_section(None) {
                    Some(next) => self.shell.select_game(&next),
                    None => {
                        shell.set_no_games(true);
                        self.shell.show_no_content(&shell);
                    }
                }
                if !told {
                    self.shell.fail(UserError::Other);
                }
            }
            Some(State::NotLoaded) => self.shell.load(&id),
            Some(State::Loading(_) | State::Reading | State::AwaitingRoms) => {
                shell.set_loading(true);
                shell.set_loading_progress(self.shell.games.progress(&id));
            }
        }
    }

    /// 4OK / S-405: serialized, low-priority off-thread background preloading + on-demand cross-game
    /// asset reads for Settings/Practice/Play/Replays. At most one background worker (disk load or
    /// runtime build) runs at a time, and Luau runtimes are built off the UI thread and installed instantaneously.
    fn step_background_preload(&mut self) {
        let preload = self.shell.settings.preload_games;
        let need_cross_game_assets = matches!(self.shell.screen, ScreenId::Settings | ScreenId::Practice);
        let idle_lobby_or_replays = matches!(self.shell.screen, ScreenId::Play | ScreenId::Replays)
            && self.shell.battle.is_none()
            && !self.shell.loading_battle()
            && !self.shell.spectating
            && !self.shell.watching_replay;
        if preload == PreloadGamesPref::Off && !need_cross_game_assets && !idle_lobby_or_replays {
            return;
        }
        let any_disk_loading = self.shell.games.list.iter().any(|e| matches!(e.state, State::Loading(_)));
        if any_disk_loading || self.shell.games.any_loading_runtime() {
            return;
        }
        let candidates = self.shell.games.preload_candidates(&self.shell.settings.recent_games);
        let now = Instant::now();
        let spaced = self.shell.last_bg_runtime_prewarm.is_none_or(|t| now.saturating_duration_since(t) >= BG_RUNTIME_SPACING);
        if preload != PreloadGamesPref::Off {
            let input_idle = self.shell.last_input.is_none_or(|t| now.saturating_duration_since(t) >= BG_RUNTIME_IDLE);
            let menu_idle = can_prewarm_runtime(
                self.shell.screen,
                self.shell.still,
                self.shell.stay_awake,
                self.shell.spectating,
                self.shell.watching_replay,
                self.shell.battle.is_some() || self.shell.loading_battle(),
                self.shell.dialog.is_some()
                    || self.shell.picking.is_some()
                    || self.shell.game_picker.is_some()
                    || self.shell.tournament_color_dialog.is_some()
                    || self.shell.ui_color_dialog.is_some(),
                self.shell.swap.is_some() || self.shell.game_load_due.is_some() || self.shell.looks.is_transitioning(),
            );
            if input_idle && spaced && menu_idle {
                // Finish the highest-priority game's runtime before starting the next game's disk extraction,
                // so the most likely next switch becomes instant-ready first.
                let next_runtime = candidates.iter().find(|gid| {
                    preload.includes(category_of(gid))
                        && self.shell.games.read(gid).is_some()
                        && self.shell.games.ready(gid).is_none()
                });
                if let Some(other) = next_runtime {
                    if self.shell.prewarm_runtime(other, true) {
                        self.shell.refresh_game_picker_status();
                    } else {
                        // Back off so persistent thread-spawn failures do not spin every idle frame.
                        self.shell.last_bg_runtime_prewarm = Some(now);
                    }
                    return;
                }
                let next_disk = candidates.iter().find(|gid| {
                    preload.includes(category_of(gid))
                        && matches!(self.shell.games.get(gid).map(|e| &e.state), Some(State::NotLoaded))
                });
                if let Some(other) = next_disk {
                    self.shell.load_background(other);
                    self.shell.refresh_game_picker_status();
                    return;
                }
            }
        }
        // Keep cross-game audio/backgrounds loading in Settings, Practice, and non-battle Play/Replays screens
        // (e.g. players entering a lobby right after launch with cross-game favorites or stage BGM).
        if need_cross_game_assets || (idle_lobby_or_replays && spaced) {
            let next_disk = candidates.iter().find(|gid| {
                let wanted = need_cross_game_assets
                    || (preload != PreloadGamesPref::Off && preload.includes(category_of(gid)))
                    || self.shell.settings.favorite_music.iter().any(|k| {
                        crate::music::parse_track_key(k).is_some_and(|(g, _)| g == gid.as_str())
                    });
                wanted && matches!(self.shell.games.get(gid).map(|e| &e.state), Some(State::NotLoaded))
            });
            if let Some(other) = next_disk {
                self.shell.load_background(other);
                self.shell.refresh_game_picker_status();
            }
        }
    }

    /// A key probe's press (`SAITO_KEY_PROBE`): the right arrow, as a key event of the window would press it.
    pub fn probe(&mut self, down: bool) {
        if !self.shell.battle_has_keys() {
            return;
        }
        if down {
            if self.shell.keys.held & keys::RIGHT == 0 {
                self.shell.keys.pressed.push(Instant::now());
            }
            self.shell.keys.held |= keys::RIGHT;
        } else {
            self.shell.keys.held &= !keys::RIGHT;
        }
    }

    /// Files the player chose for `purpose` ([`Shell::choose_files`]): the screen shown hears them.
    pub fn chosen(&mut self, purpose: &str, paths: &[std::path::PathBuf]) {
        if self.shell.battle.is_some() || self.shell.dialog.is_some() {
            return;
        }
        #[cfg(gp_editor)]
        if purpose == crate::gp::CHOOSE {
            self.shell.gp_chosen(paths);
            return;
        }
        if purpose == CHOOSE_OSS {
            if let Some(path) = paths.first() {
                self.oss_chosen(path);
            }
            return;
        }
        // The loading screen uses the same validated picker and persistent copy as Settings.
        let owner = if purpose == "exe45-rom" { ScreenId::Settings } else { self.shell.screen };
        self.call(owner, |s, shell| s.chosen(shell, purpose, paths));
        self.settle();
    }

    /// A file or folder was dropped on the window. While a game's ROMs aren't found, a folder is the collection's, as if chosen in the dialog (its question, if
    /// open, closes: what comes of it is said as for the dialog's). Else the screen shown may want it (a save,
    /// for a build of it).
    pub fn dropped(&mut self, path: &std::path::Path) {
        if self.shell.battle.is_some() {
            return;
        }
        let asking = self.shell.dialog.as_ref().is_some_and(|d| d.tag == SOURCE);
        if (asking || self.shell.dialog.is_none())
            && self.shell.games.get(oss_compat::ROOT).is_some()
            && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("nds"))
            && saito_files::is_file(path)
        {
            if asking {
                self.shell.close_dialog();
            }
            self.oss_chosen(path);
            return;
        }
        if (asking || self.shell.dialog.is_none()) && self.shell.game.is_none()
            && self.shell.games.get(exe45_compat::ROOT).is_some()
            && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gba"))
            && saito_files::is_file(path)
        {
            if asking {
                self.shell.close_dialog();
            }
            self.chosen("exe45-rom", &[path.to_owned()]);
            return;
        }
        let wants_collection = self.shell.games.wants_source()
            || (!self.shell.games.has_hd_archives() && saito_files::is_dir(path) && saito_extract::Install::at(path).is_some());
        if (asking || self.shell.dialog.is_none()) && wants_collection && saito_files::is_dir(path) {
            if asking {
                self.shell.close_dialog();
            }
            self.source_chosen(path.to_path_buf());
            self.settle();
            return;
        }
        if self.shell.dialog.is_some() {
            return;
        }
        let shown = self.shell.screen;
        self.call(shown, |s, shell| s.dropped(shell, path));
        self.settle();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
enum SystemBackAction {
    TacticsBack,
    OpenBattleMenu,
    Back,
    Ignore,
    Background,
}

/// Categories shown as tabs in the 2A game picker: hides any empty category (such as Minigames until
/// minigame packs exist) and falls back to `[active]` only if `sections` is empty.
fn visible_game_picker_tabs(sections: &[String], active: GameCategory) -> Vec<GameCategory> {
    let tabs: Vec<GameCategory> = GameCategory::ALL
        .into_iter()
        .filter(|&cat| sections.iter().any(|id| category_of(id) == cat))
        .collect();
    if tabs.is_empty() { vec![active] } else { tabs }
}

/// Only allow synchronous main-thread runtime prewarming when sitting idle at the Main Menu with no live
/// session, overlay, or transition active.
#[allow(clippy::too_many_arguments)]
fn can_prewarm_runtime(
    screen: ScreenId,
    still: bool,
    stay_awake: bool,
    spectating: bool,
    watching_replay: bool,
    in_battle: bool,
    has_overlay: bool,
    transitioning: bool,
) -> bool {
    screen == ScreenId::Menu
        && !still
        && !stay_awake
        && !spectating
        && !watching_replay
        && !in_battle
        && !has_overlay
        && !transitioning
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn decide_system_back(
    battle_has_keys: bool,
    tactics_back: saito_frontend::player::TacticsBack,
    has_overlay: bool,
    versus: bool,
    loading: bool,
    screen: ScreenId,
) -> SystemBackAction {
    if battle_has_keys {
        match tactics_back {
            saito_frontend::player::TacticsBack::Back => SystemBackAction::TacticsBack,
            saito_frontend::player::TacticsBack::Busy => SystemBackAction::Ignore,
            saito_frontend::player::TacticsBack::Unhandled => SystemBackAction::OpenBattleMenu,
        }
    } else if has_overlay {
        SystemBackAction::Back
    } else if versus {
        SystemBackAction::Ignore
    } else if screen == ScreenId::Menu && loading {
        SystemBackAction::Background
    } else if screen == ScreenId::Menu {
        SystemBackAction::Background
    } else {
        SystemBackAction::Back
    }
}

/// Only the sandbox picker's own numbered lots contain disposable copies.
pub(crate) fn discard_extra_gba_picks(root: &std::path::Path, paths: &[std::path::PathBuf]) {
    for path in paths {
        let Some(lot) = path.parent() else { continue };
        if lot.parent() == Some(root) && lot.file_name().is_some_and(|n| n.to_string_lossy().parse::<u64>().is_ok()) {
            let _ = saito_files::remove_file(path);
            let _ = saito_files::remove_dir(lot);
        }
    }
}

#[cfg(any(gp_editor, pon))]
fn is_pon_game(game: &str) -> bool {
    matches!(game, "exepon" | "exelon")
}

#[cfg(any(gp_editor, pon))]
fn room_screen(game: &str) -> ScreenId {
    if cfg!(gp_editor) && game == EXEGP.game {
        ScreenId::Gp
    } else if cfg!(pon) && is_pon_game(game) {
        ScreenId::Pon
    } else {
        ScreenId::Play
    }
}

#[cfg(any(gp_editor, pon))]
fn should_reenter_room_screen(to: ScreenId, current_game: Option<&str>, target_game: &str) -> bool {
    to == ScreenId::Pon && current_game != Some(target_game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(gp_editor, pon))]
    #[test]
    fn room_routing_maps_gp_pon_and_play_and_reenters_between_doja_games() {
        assert_eq!(room_screen("exe6"), ScreenId::Play);
        assert_eq!(room_screen(EXEGP.game), if cfg!(gp_editor) { ScreenId::Gp } else { ScreenId::Play });
        assert_eq!(room_screen("exepon"), if cfg!(pon) { ScreenId::Pon } else { ScreenId::Play });
        assert_eq!(room_screen("exelon"), if cfg!(pon) { ScreenId::Pon } else { ScreenId::Play });
        assert!(should_reenter_room_screen(ScreenId::Pon, Some("exepon"), "exelon"));
        assert!(should_reenter_room_screen(ScreenId::Pon, Some("exelon"), "exepon"));
        assert!(should_reenter_room_screen(ScreenId::Pon, Some("exe6"), "exepon"));
        assert!(!should_reenter_room_screen(ScreenId::Pon, Some("exepon"), "exepon"));
        assert!(!should_reenter_room_screen(ScreenId::Play, Some("exe6"), "exe5"));
        assert!(!should_reenter_room_screen(ScreenId::Gp, Some("exepon"), EXEGP.game));
    }

    #[test]
    fn landscape_action_positions_and_visibility_reach_the_ui() {
        let mut layout = TouchPadLayout::default();
        for index in 9..=11 {
            let pos = layout.get_mut(index).unwrap();
            pos.dy = (index - 10) as f32 * 0.25;
            pos.scale = 1.2;
            layout.action_mut(index).unwrap().hidden = index == 10;
        }
        let ui = to_ui_pad_layout(&layout);
        assert_eq!([ui.pad_toggle.dy, ui.rotate.dy, ui.menu.dy], [-0.25, 0.0, 0.25]);
        assert_eq!([ui.pad_toggle.hidden, ui.rotate.hidden, ui.menu.hidden], [false, true, false]);
        assert_eq!([ui.pad_toggle.scale, ui.rotate.scale, ui.menu.scale], [1.2; 3]);
        assert_eq!(ui.start.scale, 1.0);
        assert!(!ui.start.hidden);
    }

    #[test]
    fn extra_gba_picker_only_discards_temporary_copies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("picked");
        let lot = root.join("12");
        std::fs::create_dir_all(&lot).unwrap();
        let original = dir.path().join("game.gba");
        let paths = [lot.join("a.gba"), lot.join("b.gba"), original.clone()];
        for path in &paths {
            std::fs::write(path, b"unchanged").unwrap();
        }
        discard_extra_gba_picks(&root, &paths);
        assert!(!lot.exists());
        assert_eq!(std::fs::read(original).unwrap(), b"unchanged");
    }

    #[test]
    fn system_back_routing_matches_screen_and_overlay_state() {
        use saito_frontend::player::TacticsBack;
        assert_eq!(decide_system_back(true, TacticsBack::Back, false, false, false, ScreenId::Play), SystemBackAction::TacticsBack);
        assert_eq!(decide_system_back(true, TacticsBack::Busy, false, false, false, ScreenId::Play), SystemBackAction::Ignore);
        assert_eq!(decide_system_back(true, TacticsBack::Unhandled, false, false, false, ScreenId::Play), SystemBackAction::OpenBattleMenu);
        assert_eq!(decide_system_back(false, TacticsBack::Unhandled, true, false, false, ScreenId::Menu), SystemBackAction::Back);
        assert_eq!(decide_system_back(false, TacticsBack::Unhandled, true, false, true, ScreenId::Menu), SystemBackAction::Back);
        assert_eq!(decide_system_back(false, TacticsBack::Unhandled, false, true, false, ScreenId::Play), SystemBackAction::Ignore);
        assert_eq!(decide_system_back(false, TacticsBack::Unhandled, false, false, true, ScreenId::Menu), SystemBackAction::Background);
        assert_eq!(decide_system_back(false, TacticsBack::Unhandled, false, false, false, ScreenId::Menu), SystemBackAction::Background);
        for screen in [ScreenId::Play, ScreenId::Practice, ScreenId::Builds, ScreenId::Replays, ScreenId::Settings] {
            assert_eq!(decide_system_back(false, TacticsBack::Unhandled, false, false, false, screen), SystemBackAction::Back, "{screen:?}");
        }
    }

    #[test]
    fn runtime_prewarm_only_runs_when_idle_on_main_menu() {
        assert!(can_prewarm_runtime(ScreenId::Menu, false, false, false, false, false, false, false));
        // Never prewarm outside the Main Menu (lobbies, replays, builds, practice, settings).
        for screen in [ScreenId::Play, ScreenId::Practice, ScreenId::Builds, ScreenId::Replays, ScreenId::Settings] {
            assert!(!can_prewarm_runtime(screen, false, false, false, false, false, false, false), "{screen:?}");
        }
        // Never prewarm during active links, spectating, replay playback, battles, overlays, or transitions.
        assert!(!can_prewarm_runtime(ScreenId::Menu, true, false, false, false, false, false, false));
        assert!(!can_prewarm_runtime(ScreenId::Menu, false, true, false, false, false, false, false));
        assert!(!can_prewarm_runtime(ScreenId::Menu, false, false, true, false, false, false, false));
        assert!(!can_prewarm_runtime(ScreenId::Menu, false, false, false, true, false, false, false));
        assert!(!can_prewarm_runtime(ScreenId::Menu, false, false, false, false, true, false, false));
        assert!(!can_prewarm_runtime(ScreenId::Menu, false, false, false, false, false, true, false));
        assert!(!can_prewarm_runtime(ScreenId::Menu, false, false, false, false, false, false, true));
    }

    #[test]
    fn game_picker_hides_empty_categories_until_populated() {
        let mainline_only: Vec<String> = ["exe1", "exe6"].into_iter().map(String::from).collect();
        assert_eq!(visible_game_picker_tabs(&mainline_only, GameCategory::Mainline), [GameCategory::Mainline]);

        let with_spinoffs: Vec<String> = ["exe6", "exe45", "oss"].into_iter().map(String::from).collect();
        assert_eq!(
            visible_game_picker_tabs(&with_spinoffs, GameCategory::Mainline),
            [GameCategory::Mainline, GameCategory::Spinoff]
        );

        let with_minigames: Vec<String> = ["exe6", "exe45", "mg-star"].into_iter().map(String::from).collect();
        assert_eq!(
            visible_game_picker_tabs(&with_minigames, GameCategory::Mainline),
            [GameCategory::Mainline, GameCategory::Spinoff, GameCategory::Minigame]
        );
    }

    /// A select's list is as tall as its rows, up to ten and to the room the window has by the select: under
    /// it, or over it where it doesn't fit under and there is more room over. It is never taller than its room.
    #[test]
    fn a_selects_list_fits_the_window() {
        assert_eq!(picker_rows(3, 600.0, 100.0), (3, true));
        assert_eq!(picker_rows(24, 600.0, 100.0), (10, true), "more than ten scroll");
        assert_eq!(picker_rows(24, 300.0, 100.0), (6, true), "as many whole rows as there is room for");
        assert_eq!(picker_rows(24, 100.0, 500.0), (10, false), "over the select, where the room is");
        assert_eq!(picker_rows(24, 100.0, 200.0), (4, false));
        assert_eq!(picker_rows(3, 100.0, 500.0), (3, false));
        assert_eq!(picker_rows(2, 100.0, 500.0), (2, true), "what fits under goes under");
        assert_eq!(picker_rows(0, 10.0, 5.0), (1, true));
        for options in 0..40 {
            for (under, over) in [(700.0, 60.0), (60.0, 700.0), (380.0, 380.0), (150.0, 240.0), (800.0 * 0.6, 0.0), (372.0 * 0.6, 0.0)] {
                let (rows, is_under) = picker_rows(options, under, over);
                let room: f32 = if is_under { under } else { over };
                assert!((1..=PICKER_ROWS).contains(&rows) && rows <= options.max(1));
                assert!(rows as f32 * PICKER_ROW + 2.0 <= room, "{options} choices in {under} under, {over} over: {rows} rows");
            }
        }
    }
}

/// A battle's frames that took long enough to be seen as a stutter (the user: "why does entering custom for the
/// first time stutter sometimes?"), each written to the log with where the time went: the app's part of the frame
/// (the battle's ticks and picture, the screens) or the window's drawing, and whether the custom screen was up.
/// The battle's own work on a custom screen's first frames was measured at 2 to 6 ms (docs/app.md §5), so a
/// stutter the log shows is the window's or the app's around it.
#[derive(Default)]
struct SlowFrames {
    began: Option<(Instant, Duration)>,
    last: Option<Instant>,
    logged: u32,
}

impl SlowFrames {
    /// Longer than this between two frames drawn is a stutter at any refresh rate.
    const SLOW: Duration = Duration::from_millis(40);
    /// How many are logged in a run.
    const MOST: u32 = 40;

    fn drawn(&mut self, battle: Option<&crate::battle::Battle>) {
        let now = Instant::now();
        let (last, began) = (self.last.replace(now), self.began.take());
        let (Some(battle), Some(last), Some((began, work))) = (battle, last, began) else { return };
        let gap = now - last;
        // (Over a second is the window not drawing at all, hidden or minimized: not a stutter.)
        if gap < Self::SLOW || gap > Duration::from_secs(1) || self.logged >= Self::MOST {
            return;
        }
        self.logged += 1;
        let custom = battle.stage.player.battle().round.mode == saito_battle::battle::mode::CUSTOM;
        let drawing = now.saturating_duration_since(began + work);
        let why = format!(
            "{:.1} ms since the frame before: the app's part {:.1} ms, the window's drawing {:.1} ms, the rest waiting; the custom screen {}",
            gap.as_secs_f64() * 1e3,
            work.as_secs_f64() * 1e3,
            drawing.as_secs_f64() * 1e3,
            if custom { "up" } else { "not up" }
        );
        crate::errors::log("a slow frame in a battle", &why);
    }
}
