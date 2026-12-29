//! Practice (docs/design/app-ui.md §6): you against a dummy set up from a menu while practicing. Its UI is
//! `ui/screens/practice.slint`: the practice menu and the input display, over the battle.
//!
//! **A practice session** is a battle against a dummy with the practice menu over it, and any screen may start
//! one ([`start`]): Practice does when the build editor's PRACTICE opens it, and Play does beside a waiting invite, with rows
//! of its own at the top of the menu in place of EXIT, the menu otherwise the same (but for Music and EDIT). It has no end and is not recorded: its battles are single battles, and one that ends is followed by another on a seed of its own. The session
//! is held by the shell (`Shell::practice`) and its battle is always this screen's (`ScreenId::Practice` owns
//! it), so this module hears its menu and its events whatever screen is shown.
//!
//! **The screen** ([`Practice`]) has no page of its own: its battle fills the window. The build editor's PRACTICE
//! opens it ([`open`]) with the build edited as the player's (the user: "the practice button should probably be
//! moved into the build editor"; it was Play's), and it goes straight into a session (the user: "i
//! feel like the practice button is in a weird place", then the whole play/build/practice flow rethought):
//! the dummy on the player's own build, Arena and Background Random, the backgrounds' music, every option at its
//! normal value, and the practice menu open over the battle as it starts ("when practice mode starts you should
//! also bring up the menu immediately"), its focus on RESUME. The menu's EXIT, or Back, goes back to the editor
//! on that build ([`go_back`]). A [`Visit`] is the time from PRACTICE to leaving: what the menu sets lasts
//! through it, and the next starts on the defaults.
//!
//! **The practice menu** (Start or Esc; the game's own pause never runs) has the battle held behind it, its music
//! going on and its scenery moving as the game's pause shows them (`battle/hold.rs`). Its
//! rows are a label and a value between arrows, changed at once by Left and Right (Dummy's build, Arena,
//! Background and Music a dropdown: Enter opens its list, Arena's and Background's a grid of pictures): [`ROWS`]
//! lists them, and a row is added there. HP and Emotion are rows of two columns, the player's value and the
//! dummy's side by side under YOU and DUMMY, each a control of its own (`menu.rows.option` and
//! `menu.rows.dummys`). EDIT, under the Dummy's build, opens it in Builds' editor, whose Back comes back to the
//! session, started again on the build as the edit left it, the menu open. Under the rows RESUME, RESTART and,
//! in a session of Practice's own, EXIT.

use crate::battle::{BattleEvent, BattleStart, Play};
use crate::builds::{self, words};
use crate::errors::UserError;
use crate::games::{Names, Ready};
use crate::input::{Action, KeyPress};
use crate::screens::menu::clock_seed;
use crate::screens::{Screen, ScreenId};
use crate::settings::MAX_INPUT_DELAY;
use crate::shell::Shell;
use crate::sound::Cue;
use saito_frontend::driver::{CatalogAdvance, ChipCatalog, ChipDraw, HpMode, InFight, LivePlayer, OnCustomScreen, Opponent, Training as Options};
use saito_match::build::Builds;
use saito_battle::Content;
use saito_battle::content::{ActorEntry, ChipClass, ChipFlags, Emotion, EmotionWhen, StageData};
use saito_content::library::Section as LibrarySection;
use saito_content_api::{ChipHandle, StageHandle};
use saito_match::{Match, RoundSettings, Set, Side};
use saito_ui::{BattleKind, GettingReady, PracticeOption, PracticeRow, PracticeView, VersusCard};
use i_slint_backend_winit::winit::keyboard::KeyCode;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::rc::Rc;
use web_time::Instant;

#[cfg(feature = "ai")]
pub(crate) mod ai;
#[cfg(feature = "ai")]
mod weights;
mod thumbs;

// ---- A practice session, which any screen may start ----------------------------------------------------------

/// A build in a practice session: its name, as the cards and the menu say it, the primary side it brings,
/// and optionally the full stored build (for per-ABD-mode profile resolution in EXE4/EXE5).
#[derive(Clone, Debug)]
pub struct Build {
    pub name: String,
    pub side: Side,
    pub stored: Option<crate::builds::store::Build>,
}

impl Build {
    pub fn side_for(&self, content: &saito_battle::Content, abd_mode: saito_match::AbdMode) -> Side {
        self.stored
            .as_ref()
            .map_or_else(|| self.side.clone(), |b| b.side_for(content, abd_mode))
    }
}

/// A practice session to start ([`start`]).
pub struct Start {
    /// The game it is of (ready).
    pub game: String,
    /// The player's build, and the dummy's. Both can be played (`saito_match::build::Checked::ready`).
    pub you: Build,
    pub dummy: Build,
    /// What the dummy does at first, how well it fights (its place among the Level row's values), and what the battle's
    /// options are; the practice menu changes them.
    pub opponent: Opponent,
    pub level: usize,
    pub options: Options,
    /// Where each round is fought: an arena and a background of the game's ([`Places`]: one it hasn't is
    /// Random), each picked from the seed where it names none (Random).
    pub round: RoundSettings,
    /// What the places left to Random, each folder's order and the dummy's random presses are picked from.
    pub seed: u32,
    /// The screen that starts it, if not Practice itself, and the tag it hears of it by: a row it added was
    /// chosen (`Screen::answered(tag, row)`, the row's place in `rows`). Its session has no EXIT (the
    /// screen's own rows are the ways out), no Music and no EDIT ([`shown_rows`]), and what its menu sets lasts
    /// for that screen's wait ([`stop`]), not for a visit to Practice.
    pub from: Option<(ScreenId, &'static str)>,
    /// The rows that screen adds at the top of the practice menu: their texts, in the language shown.
    pub rows: Vec<String>,
    /// That screen's EXIT: its word, in EXIT's place under RESUME and RESTART (Play's beside an invite, CANCEL
    /// INVITE; the user: "the stop hosting button should be in the place of the exit button on the regular
    /// practice menu"), heard as `Screen::answered(tag, `[`EXIT`]`)`; none, no EXIT.
    pub exit: Option<String>,
    /// The picture fills the window. Else the screen shown has a `Picture` of its own for it, and the session
    /// lasts while that screen is shown.
    pub full: bool,
    /// The two cards show while it is made ready.
    pub cards: bool,
    /// The builds the menu's Dummy's build offers, and the one the dummy is on (its place among them): a session
    /// of Practice's own has them, and [`start`] gives one another screen started the game's (none: the menu has
    /// no Dummy's build).
    pub builds: Vec<Pick>,
    pub dummys: usize,
    /// The practice menu opens over the battle as it starts (the editor's PRACTICE, and back from the editor).
    pub menu: bool,
    /// EXE6 Legacy Collection ElcPuls2 hold time (`false` = Original GBA 5 ticks, `true` = LC 60 ticks).
    pub elcpuls2_lc: bool,
    /// EXE5 outdoor sunlight state (`true` = Outdoor/Sunny default, `false` = Indoor/Shade).
    pub sun_enabled: bool,
    /// EXE5DS Crisis Shout enabled (true only for 5DS rulesets; never enabled in pure GBA rulesets).
    pub ds_shout_enabled: bool,
    /// EXE5DS Crisis Shout forces Tier 3 / Full Synchro (`false` = Real 3-Tier, `true` = Always Max).
    pub ds_shout_max_only: bool,
    /// EXE5DS Practice-only easter egg: stepping onto a Sea panel plays the drag/hurt cry (`S-157`).
    pub ds_sea_step_cry: bool,
    /// EXE4.5 Real Operation Auto Charge: keep attack charge stance active until toggled off.
    pub real_op_auto_charge: bool,
    /// EXE3 rule: FoldrBak may only succeed once per round.
    pub foldrbak_once: bool,
    /// EXE3 rule: per-round Program Advance formation limit override.
    pub pa_limit: saito_battle::setup::PaLimit,
    /// EXE4 tournament hologram-grid battle intro mode (`Off` / `Auto` / `On`).
    pub tournament_intro: saito_battle::setup::TournamentIntroMode,
    /// Locked Modern Mode command preset (`None` = Classic).
    pub modern_preset: Option<&'static saito_frontend::modern::Preset>,
}

/// A build the menu's Dummy's build offers: one of the game's builds that can be played, by its name, with the
/// side it brings and its place among the game's files (`store::list`'s order, which Builds' editor opens it by;
/// none: the screenshot pass's own, which have no file).
#[derive(Clone, Debug)]
pub struct Pick {
    pub build: Build,
    pub file: Option<usize>,
}

impl Start {
    /// A session of `game` as Practice starts one: the dummy stands still and picks the first chips it can,
    /// the picture fills the window after the two cards.
    pub fn new(game: &str, you: Build, dummy: Build) -> Start {
        Start {
            game: game.to_string(),
            you,
            dummy,
            opponent: Opponent::default(),
            level: NORMAL,
            options: Options::default(),
            round: RoundSettings::default(),
            seed: clock_seed(),
            from: None,
            rows: Vec::new(),
            exit: None,
            full: true,
            cards: true,
            builds: Vec::new(),
            dummys: 0,
            menu: false,
            elcpuls2_lc: false,
            sun_enabled: true,
            ds_shout_enabled: false,
            ds_shout_max_only: false,
            ds_sea_step_cry: false,
            real_op_auto_charge: false,
            foldrbak_once: false,
            pa_limit: saito_battle::setup::PaLimit::Default,
            tournament_intro: saito_battle::setup::TournamentIntroMode::Off,
            modern_preset: None,
        }
    }

    /// A session screen `from` shows beside something of its own while the player waits (Play, by an invite's
    /// code): the dummy on the player's own build, standing still, every option at its normal value and the
    /// places Random (or, started again in the same wait, as the last session's menu was left); the picture in
    /// the screen's own `Picture`, with no cards before it; `rows` at the top of the practice menu, each heard by
    /// `tag`, in place of EXIT.
    pub fn beside(game: &str, build: Build, from: ScreenId, tag: &'static str, rows: Vec<String>) -> Start {
        Start { from: Some((from, tag)), rows, full: false, cards: false, ..Start::new(game, build.clone(), build) }
    }
}

/// What the shell holds of practice (`Shell::practice`).
#[derive(Default)]
pub struct Shared {
    /// The session on, if one is.
    session: Option<Session>,
    /// The screenshot pass: Practice lists the builds folder's files, as a player's are (the pass's own folder:
    /// what it made there to open in Builds), where it would list the pass's own builds.
    pub tour_files: bool,
    /// The visit to Practice on, and what it keeps.
    pub visit: Visit,
    /// The places' pictures, for the Arena and Background grids: made as they are needed, kept for the session.
    thumbs: thumbs::Thumbs,
    /// What the menu of a session another screen started was left at when that screen stopped it for a while
    /// ([`stop`]: a phone's STOP PRACTICE): its next session in the same wait starts on it. [`end`] forgets it.
    waiting: Option<Kept>,
    /// Per-effect ChargeShot Addition probability fix dialog open over the practice menu.
    cs_prob_dialog: bool,
    /// The network the dummy that fights plays with: asked for when Fights is first picked, the same after.
    #[cfg(feature = "ai")]
    weights: weights::Weights,
}

/// A session's choices, kept from one to the next of the same wait ([`Shared::waiting`]).
struct Kept {
    from: ScreenId,
    opponent: Opponent,
    level: usize,
    options: Options,
    place: [usize; 2],
    panel_style: (String, usize),
    dummys: Option<String>,
    music: crate::music::Music,
    ds_sea_step_cry: bool,
    all_chips: bool,
    chip_category: usize,
    chip_start: usize,
    chip_advance: CatalogAdvance,
}

/// A visit to Practice: from the build editor's PRACTICE until Practice is left other than by the menu's EDIT. The editor is part of it: the menu's EDIT goes there, and its Back comes back.
/// Through it the sessions keep the Dummy's build, Arena, Background and Music and the menu's choices the player
/// set; each visit starts on their defaults: the dummy on the player's own build, Random, Random, the backgrounds' music,
/// every option normal (the user: "going into practice should reset all the arena settings, there's no reason
/// for it to remember the last settings").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Visit {
    /// A visit is on.
    on: bool,
    /// It came from the build editor's PRACTICE, which Practice goes back to, on the player's build and the tab
    /// PRACTICE was pressed on, this one (else from Play's build menu's, and back to Play).
    from_editor: Option<usize>,
    /// The player's build, by its name, and the game it is of: PLAY's chosen one (none: the one Play remembers).
    yours: Option<(String, String)>,
    /// The place chosen, and the game it is of (each its list's place, 0 Random: [`Places`]).
    place: Option<(String, [usize; 2])>,
    panel_style: Option<(String, usize)>,
    /// The battle's music picked (`Shell::battle_music`).
    pub music: crate::music::Music,
    /// The practice menu's choices, kept for the visit as the place is, each visit starting on their defaults (the
    /// user: "yes for the practice options, they should all reset to default"; they had been kept between runs).
    menu: MenuChoices,
    /// The dummy's build chosen, by its name, and the game it is of: the visit's too, the user: "you should also
    /// not remember the last dummy build either" (none: the player's own).
    dummys_build: Option<(String, String)>,
}

/// The practice menu's choices in a visit: the dummy's Action and Level (none: Stands still, Normal), each side's
/// HP refilling, the custom gauge full, the chips drawn in the folder's order, the input display.
#[derive(Clone, Debug, Default, PartialEq)]
struct MenuChoices {
    action: Option<InFight>,
    level: Option<usize>,
    hp_mode: [HpMode; 2],
    /// Each side's emotion held, by its name in the game's rules (none: Normal); a game without it, Normal.
    emotions: [Option<String>; 2],
    full_gauge: bool,
    folder_order: bool,
    all_chips: bool,
    chip_category: usize,
    chip_start: usize,
    chip_advance: CatalogAdvance,
    random_battle: Option<saito_match::RandomRank>,
    abd_mode: Option<saito_match::AbdMode>,
    abd_chip_cap: Option<u8>,
    cs_prob_fix: saito_match::CsProbFix,
    /// EXE6 Legacy Collection ElcPuls2 hold time (`false` = Original GBA, `true` = Legacy Collection).
    elcpuls2_lc: bool,
    /// EXE5 indoor/shade mode (`false` = Outdoor/Sunny default, `true` = Indoor/Shade).
    indoor: bool,
    /// EXE5 battle rules override (`None` = inherit build's GBA/5DS ruleset, `Some(false)` = GBA, `Some(true)` = 5DS).
    ds_rules: Option<bool>,
    /// EXE5DS Shout volume mode (`false` = Real 3-Tier default, `true` = Always Max).
    ds_shout_max_only: bool,
    /// EXE5DS Practice-only easter egg: stepping onto a Sea panel plays the drag/hurt cry (`S-157`).
    ds_sea_step_cry: bool,
    /// EXE4.5 Practice-only Auto Charge toggle (independent of online `settings.real_op_auto_charge_enabled`).
    real_op_auto_charge: bool,
    /// EXE4 tournament hologram-grid battle intro mode (`Off` / `Auto` / `On`).
    tournament_intro: saito_battle::setup::TournamentIntroMode,
    /// EXE3 Practice arena weight-class filter (`0 = All`, `1 = Light`, `2 = Middle`, `3 = Heavy`).
    arena_weight_filter: u8,
    inputs: bool,
}

impl Visit {
    /// PRACTICE (the build editor's on its tab `tab`, or Play's build menu's): a visit starts, on the defaults, the
    /// player's build `yours` of `game` (its name).
    fn new(game: &str, yours: &str, tab: Option<usize>) -> Visit {
        Visit { on: true, from_editor: tab, yours: Some((game.to_string(), yours.to_string())), ..Visit::default() }
    }

    /// Practice is shown: a visit starts, on the defaults, unless one is on. Whether one started.
    pub fn arrive(&mut self) -> bool {
        if self.on {
            return false;
        }
        *self = Visit { on: true, ..Visit::default() };
        true
    }

    /// Screen `screen` is the one shown: one other than Practice and Builds' editor ends the visit.
    pub fn shown(&mut self, screen: ScreenId) {
        if !matches!(screen, ScreenId::Practice | ScreenId::Builds) {
            self.leave();
        }
    }

    /// The visit is over (Practice left, or the screenshot pass starting a walk): what it kept goes, and the next
    /// starts on the defaults.
    pub fn leave(&mut self) {
        *self = Visit::default();
    }

    /// `game`'s build `from` was renamed `to` (in the editor's header, which the menu's EDIT opened): the visit keeps
    /// it by its new name.
    pub fn renamed(&mut self, game: &str, from: &str, to: &str) {
        for (of, name) in [&mut self.yours, &mut self.dummys_build].into_iter().flatten() {
            if of == game && name == from {
                *name = to.to_string();
            }
        }
    }

    /// The name of `game`'s build the visit has for side `side` (0 the player's, 1 the dummy's), if it has one.
    fn build(&self, game: &str, side: usize) -> Option<&str> {
        let kept = if side == 0 { &self.yours } else { &self.dummys_build };
        kept.as_ref().filter(|(of, _)| of == game).map(|(_, name)| name.as_str())
    }

    /// The place chosen for `game` in this visit, in `places` (Random where none is, or for another game).
    fn place(&self, game: &str, places: &Places) -> [usize; 2] {
        match &self.place {
            Some((of, place)) if of == game => [ARENA, BACKGROUND].map(|part| if place[part] < places.len(part) { place[part] } else { 0 }),
            _ => [0; 2],
        }
    }

    /// Choose `place` for `game` for the rest of the visit.
    fn set_place(&mut self, game: &str, place: [usize; 2]) {
        self.place = Some((game.to_string(), place));
    }
}

/// The practice session on.
struct Session {
    /// The screen that started it, if not Practice, and the tag it hears of it by; whether that screen gave it an
    /// EXIT.
    from: Option<(ScreenId, &'static str)>,
    exit: bool,
    /// Its game, the match it plays (the two builds, every round on the place chosen) and the seed its set is
    /// picked from: an Arena or Background row changed plays the match's set again on the new place.
    game: String,
    m: Match,
    /// Player and dummy custom builds saved when toggling Random Battle on/off.
    custom_builds: [Build; 2],
    random_battle: Option<saito_match::RandomRank>,
    abd_mode: saito_match::AbdMode,
    abd_chip_cap: Option<u8>,
    cs_prob_fix: saito_match::CsProbFix,
    elcpuls2_lc: bool,
    sun_enabled: bool,
    ds_shout_enabled: bool,
    ds_shout_max_only: bool,
    ds_voices_available: bool,
    ds_sea_step_cry: bool,
    real_op_auto_charge: bool,
    tournament_intro: saito_battle::setup::TournamentIntroMode,
    modern_preset: Option<&'static saito_frontend::modern::Preset>,
    modern_preset_label: String,
    seed: u32,
    /// The game's places, what each is called in the language shown (Random not among them), and the two
    /// chosen (each its list's place, 0 Random).
    places: Places,
    place_labels: [Vec<String>; 2],
    place: [usize; 2],
    panel_styles: Vec<thumbs::PanelStyle>,
    panel_style: usize,
    /// EXE3 arena weight-class category filter (`0 = All`, `1 = Light`, `2 = Middle`, `3 = Heavy`).
    arena_weight_filter: u8,
    /// The battle's music, as its row says it (`crate::music::shown`: the player's one pick).
    music: String,
    music_revision: u64,
    /// Active draw-pool keys last observed in Practice so late-loading sound banks refresh `Music::Favorites`.
    favorite_draw_keys: Vec<String>,
    /// Display label for the Practice Favorites combo selector row (`S-146`).
    favorite_combo: String,
    /// Its picture fills the window.
    full: bool,
    /// The rows its starter added: the menu's first; and the menu's own shown under them ([`shown_rows`]).
    added: usize,
    rows: Vec<PracticeOption>,
    /// What the dummy does, how well it fights (its place among the Level row's values), the battle's options, and whether the
    /// input display is on.
    opponent: Opponent,
    level: usize,
    options: Options,
    catalog_deck: CatalogDeck,
    all_chips: bool,
    chip_category: usize,
    chip_start: usize,
    chip_advance: CatalogAdvance,
    inputs: bool,
    /// The game's emotions a side can be held in, in the menu's order, with their words ([`emotions_of`]): the
    /// Emotion row's values after Normal, each side's.
    emotions: Vec<(Emotion, String)>,
    /// The AI plugged into the dummy's live play, while one is (`ai::plug`); and what the corner over the battle was
    /// last told of its getting ready (`ai::watch`).
    #[cfg(feature = "ai")]
    ai: Option<ai::Plugged>,
    #[cfg(feature = "ai")]
    getting_ready: GettingReady,
    /// The builds the Dummy's build row offers, and the one the dummy is on (none: the row isn't there).
    builds: Vec<Pick>,
    dummys: usize,
    /// The menu is to open as the battle starts.
    menu_at_start: bool,
    /// The menu is open (it opens on RESUME every time).
    menu_open: bool,
    /// What the UI was last told: the round, and the buttons each side holds.
    round: Option<u8>,
    held: [u16; 2],
}

/// The practice menu's rows, in order, under whatever rows another screen added: each group's title, then its
/// options. A row is added here, worded in practice.slint (`PracticeView.label` and `value`), and given what it
/// does in [`values`], [`value`] and `Practice::change_option`. The dummy's Level is shown under its Action while
/// that is Fights alone, and its build and EDIT in a session of Practice's own ([`shown_rows`]). A row of two
/// columns ([`paired`]) is under the Columns row, its headings.
pub(crate) const ROWS: [PracticeOption; 37] = [
    PracticeOption::Dummy,
    // (Who the dummy is, then what it does: the user, "add Dummy's build to its DUMMY group".)
    PracticeOption::DummysBuild,
    PracticeOption::EditDummy,
    PracticeOption::Action,
    PracticeOption::Level,
    // Battle options before Stage (`S-263`): players tweak battle rules far more often than arena/BGM.
    PracticeOption::Options,
    // (Each side's on one row, the player's and the dummy's side by side: the user, "settings that are
    // player/dummy are in a 2 column view rather than sequentially".)
    PracticeOption::Columns,
    PracticeOption::Hp,
    PracticeOption::Emotion,
    PracticeOption::CustomGauge,
    PracticeOption::ChipDraw,
    PracticeOption::AllChips,
    PracticeOption::ChipCategory,
    PracticeOption::ChipStart,
    PracticeOption::ChipAdvance,
    PracticeOption::RandomBattle,
    PracticeOption::AbdMode,
    PracticeOption::AbdCap,
    PracticeOption::CsProbFix,
    PracticeOption::Elcpuls2Lc,
    PracticeOption::Sunlight,
    PracticeOption::DsRules,
    PracticeOption::DsShoutMode,
    PracticeOption::SeaStepCry,
    PracticeOption::RealOpAutoCharge,
    PracticeOption::TournamentIntro,
    PracticeOption::TournamentIntroColor,
    PracticeOption::ModernMode,
    PracticeOption::ModernPreset,
    PracticeOption::InputDisplay,
    // (Netplay's input delay, the one setting: the user, "practice mode should have the same input delay as netplay
    // and adjusting it should adjust the netplay delay".)
    PracticeOption::InputDelay,
    // (Where the battle is apart from the battle's options: the user, "you should split the practice menu settings
    // into arena and battle so the arena settings aren't mixed together"; and the groups named for neither of their
    // rows, none of one row: "having an "arena" field under "arena" is so weird".)
    PracticeOption::Stage,
    PracticeOption::WeightClass,
    PracticeOption::Arena,
    PracticeOption::Background,
    PracticeOption::Music,
    PracticeOption::FavoriteCombo,
];

/// What a session's starter hears when its EXIT is chosen ([`Start::exit`]): its rows are heard by their places.
pub const EXIT: usize = usize::MAX;

/// The practice menu's buttons under its rows (practice.slint's `PracticeMenu`): RESUME, RESTART, and in a session
/// of Practice's own EXIT, back to Play (the user: "you should also get rid of "quit to menu" and "change
/// builds" should just be "exit""). A session another screen started has its own rows as its ways out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuButton {
    Resume,
    Restart,
    Exit,
}

/// The menu's buttons by their controls' names.
const MENU_BUTTONS: [(&str, MenuButton); 3] = [("menu.resume", MenuButton::Resume), ("menu.restart", MenuButton::Restart), ("menu.exit", MenuButton::Exit)];

/// The menu's button whose control is `id`, if it is one.
fn menu_button(id: &str) -> Option<MenuButton> {
    MENU_BUTTONS.iter().find(|(name, _)| *name == id).map(|(_, b)| *b)
}

/// The rows of two columns, the player's side's value and the dummy's: the menu's controls of the dummy's column
/// are theirs alone.
fn paired(option: PracticeOption) -> bool {
    matches!(option, PracticeOption::Hp | PracticeOption::Emotion)
}

/// The side a control of an option's row is of: 1 for the dummy's column of a row of two (`menu.rows.dummys`),
/// else 0 (the player's column, or the row's one control: `menu.rows.option`).
fn side_of(id: &str) -> usize {
    (id == "menu.rows.dummys") as usize
}

/// How many values a row steps through, each side's of a row of two columns (none: a group's title, the columns'
/// headings, or EDIT; Arena and Background the game's `places` and Random; Emotion Normal and the game's
/// `emotions` it can hold a side in).
fn values(option: PracticeOption, places: &Places, emotions: usize, abd_modes: usize, actions: usize, chip_categories: usize) -> usize {
    match option {
        PracticeOption::Emotion => 1 + emotions,
        PracticeOption::WeightClass => 4,
        PracticeOption::Arena => places.len(ARENA),
        PracticeOption::Background => places.len(BACKGROUND),
        // (The battle's music steps through what `crate::music` offers, and the dummy's build through the session's
        // builds: `Practice::change_option`.)
        PracticeOption::Music | PracticeOption::DummysBuild | PracticeOption::ModernPreset | PracticeOption::ChipStart | PracticeOption::PanelStyle => 1,
        PracticeOption::Action => actions,
        PracticeOption::Level => LEVEL_COUNT,
        PracticeOption::Hp => 3,
        PracticeOption::CustomGauge | PracticeOption::ChipDraw | PracticeOption::AllChips | PracticeOption::ChipAdvance | PracticeOption::Elcpuls2Lc | PracticeOption::Sunlight | PracticeOption::DsRules | PracticeOption::DsShoutMode | PracticeOption::SeaStepCry | PracticeOption::RealOpAutoCharge | PracticeOption::ModernMode | PracticeOption::InputDisplay => 2,
        PracticeOption::ChipCategory => chip_categories.max(1),
        PracticeOption::TournamentIntro => 3,
        PracticeOption::RandomBattle => 4,
        PracticeOption::AbdMode => abd_modes,
        PracticeOption::AbdCap => 10,
        PracticeOption::InputDelay => MAX_INPUT_DELAY as usize + 1,
        PracticeOption::Added | PracticeOption::Dummy | PracticeOption::Stage | PracticeOption::Options | PracticeOption::Columns | PracticeOption::EditDummy | PracticeOption::CsProbFix | PracticeOption::FavoriteCombo | PracticeOption::TournamentIntroColor => 0,
    }
}

/// The values a row has, each its place among the row's values: a row of two columns' the player's side's and the
/// dummy's (Emotion's, each side's emotion's among `emotions`, after Normal); another row's its one, then 0.
fn value(
    option: PracticeOption,
    opponent: Opponent,
    level: usize,
    options: Options,
    all_chips: bool,
    chip_category: usize,
    chip_advance: CatalogAdvance,
    random_battle: Option<saito_match::RandomRank>,
    abd_mode: saito_match::AbdMode,
    abd_chip_cap: Option<u8>,
    elcpuls2_lc: bool,
    sun_enabled: bool,
    ds_shout_enabled: bool,
    ds_shout_max_only: bool,
    ds_sea_step_cry: bool,
    real_op_auto_charge: bool,
    tournament_intro: saito_battle::setup::TournamentIntroMode,
    inputs: bool,
    place: [usize; 2],
    arena_weight_filter: u8,
    emotions: &[(Emotion, String)],
    actions: &[InFight],
) -> [usize; 2] {
    let held = |side: usize| options.emotions[side].and_then(|e| emotions.iter().position(|(h, _)| *h == e)).map_or(0, |at| at + 1);
    let one = match option {
        PracticeOption::Hp => return options.hp_mode.map(HpMode::as_index),
        PracticeOption::Emotion => return [0, 1].map(held),
        PracticeOption::Level => level,
        PracticeOption::WeightClass => arena_weight_filter as usize,
        PracticeOption::Arena => place[ARENA],
        PracticeOption::Background => place[BACKGROUND],
        PracticeOption::Music | PracticeOption::DummysBuild | PracticeOption::ChipStart | PracticeOption::PanelStyle => 0,
        PracticeOption::Action => actions.iter().position(|a| *a == opponent.in_fight).unwrap_or(0),
        PracticeOption::CustomGauge => options.full_gauge as usize,
        PracticeOption::ChipDraw => (options.chip_draw == ChipDraw::FolderOrder) as usize,
        PracticeOption::AllChips => all_chips as usize,
        PracticeOption::ChipCategory => chip_category,
        PracticeOption::ChipAdvance => (chip_advance == CatalogAdvance::Keep) as usize,
        PracticeOption::RandomBattle => random_battle.map_or(0, |r| r.as_u8() as usize),
        PracticeOption::AbdMode => abd_mode.as_u8() as usize,
        PracticeOption::AbdCap => abd_chip_cap.map_or(0, usize::from),
        PracticeOption::Elcpuls2Lc => elcpuls2_lc as usize,
        PracticeOption::Sunlight => (!sun_enabled) as usize,
        PracticeOption::DsRules => ds_shout_enabled as usize,
        PracticeOption::DsShoutMode => ds_shout_max_only as usize,
        PracticeOption::SeaStepCry => ds_sea_step_cry as usize,
        PracticeOption::RealOpAutoCharge => real_op_auto_charge as usize,
        PracticeOption::TournamentIntro => tournament_intro.as_u8() as usize,
        PracticeOption::InputDisplay => inputs as usize,
        // (The setting's, not the session's: `row`.)
        PracticeOption::InputDelay => 0,
        PracticeOption::Added | PracticeOption::Dummy | PracticeOption::Stage | PracticeOption::Options | PracticeOption::Columns | PracticeOption::EditDummy | PracticeOption::CsProbFix | PracticeOption::FavoriteCombo | PracticeOption::TournamentIntroColor | PracticeOption::ModernMode | PracticeOption::ModernPreset => 0,
    };
    [one, 0]
}

/// A row as the menu shows it: its value's place (a row of two columns' each side's); for Arena and Background,
/// the name of the one chosen (none: Random) and its picture (`thumbs`'); for Music, the battle's music's name;
/// for the Dummy's build, its name; for Emotion, each side's emotion's words (none: Normal); for the Input delay,
/// the setting's ticks (`delay`).
fn row(option: PracticeOption, session: &Session, thumbs: &thumbs::Thumbs, delay: u32) -> PracticeRow {
    if option == PracticeOption::PanelStyle {
        let style = &session.panel_styles[session.panel_style];
        return PracticeRow {
            option,
            value: session.panel_style as i32,
            text: style.name.as_str().into(),
            picture: style.picture.clone(),
            ..Default::default()
        };
    }
    if option == PracticeOption::InputDelay {
        return PracticeRow { option, value: delay as i32, ..Default::default() };
    }
    if option == PracticeOption::DummysBuild {
        let name = session.builds.get(session.dummys).map(|p| p.build.name.as_str()).unwrap_or_default();
        return PracticeRow { option, value: session.dummys as i32, text: name.into(), ..Default::default() };
    }
    if option == PracticeOption::CsProbFix {
        let count = if session.cs_prob_fix.is_recommended(&session.game) {
            -1
        } else {
            session.cs_prob_fix.count(&session.game) as i32
        };
        let total = saito_match::cs_prob_fix::effects(&session.game).len() as i32;
        return PracticeRow { option, value: count, dummys_value: total, ..Default::default() };
    }
    if option == PracticeOption::ModernMode {
        return PracticeRow { option, value: session.modern_preset.is_some() as i32, ..Default::default() };
    }
    if option == PracticeOption::ModernPreset {
        return PracticeRow { option, text: session.modern_preset_label.as_str().into(), ..Default::default() };
    }
    if option == PracticeOption::Action {
        return PracticeRow { option, value: action_ui_value(session.opponent.in_fight), ..Default::default() };
    }
    if option == PracticeOption::ChipCategory {
        let kind = match session.catalog_deck.category_section(session.chip_category) {
            None => 0,
            Some(LibrarySection::Standard) => 1,
            Some(LibrarySection::Mega) => 2,
            Some(LibrarySection::Giga) => 3,
            Some(LibrarySection::Secret) => 4,
            Some(LibrarySection::Dark) => 5,
            Some(LibrarySection::ProgramAdvance) => 6,
        };
        return PracticeRow { option, value: kind, ..Default::default() };
    }
    if option == PracticeOption::ChipStart {
        let chips = session.catalog_deck.chips_for(session.chip_category);
        let at = if chips.is_empty() { 0 } else { session.chip_start % chips.len() };
        let text = session.catalog_deck.label_for(chips, at);
        return PracticeRow { option, value: at as i32, text: text.into(), ..Default::default() };
    }
    let [value, dummys] = value(option, session.opponent, session.level, session.options, session.all_chips, session.chip_category, session.chip_advance, session.random_battle, session.abd_mode, session.abd_chip_cap, session.elcpuls2_lc, session.sun_enabled, session.ds_shout_enabled, session.ds_shout_max_only, session.ds_sea_step_cry, session.real_op_auto_charge, session.tournament_intro, session.inputs, session.place, session.arena_weight_filter, &session.emotions, actions_for(&session.game));
    let part = match option {
        PracticeOption::Arena => Some(ARENA),
        PracticeOption::Background => Some(BACKGROUND),
        _ => None,
    };
    let text = part.and_then(|part| session.place[part].checked_sub(1).and_then(|at| session.place_labels[part].get(at))).map(|name| name.as_str().into()).unwrap_or_default();
    let text = if option == PracticeOption::Music {
        session.music.as_str().into()
    } else if option == PracticeOption::FavoriteCombo {
        session.favorite_combo.as_str().into()
    } else {
        text
    };
    // (Emotion's Normal is practice.slint's word; the game's emotions, the content's.)
    let words = |value: usize| -> slint::SharedString { value.checked_sub(1).and_then(|at| session.emotions.get(at)).map(|(_, w)| w.as_str().into()).unwrap_or_default() };
    let (text, dummys_text) = match option {
        PracticeOption::Emotion => (words(value), words(dummys)),
        _ => (text, Default::default()),
    };
    let picture = part.map(|part| thumbs.picture(&session.game, part, session.place[part])).unwrap_or_default();
    PracticeRow { option, value: value as i32, text, picture, dummys_value: dummys as i32, dummys_text }
}

/// The menu's rows shown with the dummy's Action `in_fight`: [`ROWS`], but for the Level (with Fights alone),
/// for the Dummy's build and its EDIT where the session offers no builds (`builds`), and beside a waiting invite
/// (`beside`, the user: "practice menu in the matchmaking waiting screen should be the same as the usual
/// practice menu") for EDIT alone, whose editor would leave the screen that holds the invite (Play leaves its link
/// as it is hidden).
fn shown_rows(in_fight: InFight, beside: bool, builds: bool, all_chips_supported: bool, all_chips_enabled: bool, all_chips_multi_category: bool, weight_class_supported: bool, random_supported: bool, abd_supported: bool, cs_prob_supported: bool, elcpuls2_lc_supported: bool, sun_supported: bool, ds_supported: bool, ds_shout_enabled: bool, ds_voices_available: bool, real_op_auto_charge_supported: bool, modern_supported: bool, modern_enabled: bool) -> Vec<PracticeOption> {
    ROWS.into_iter()
        .filter(|o| match o {
            PracticeOption::Level => in_fight == InFight::Ai,
            PracticeOption::DummysBuild => builds,
            PracticeOption::EditDummy => builds && !beside,
            PracticeOption::AllChips => all_chips_supported,
            PracticeOption::ChipCategory => all_chips_supported && all_chips_enabled && all_chips_multi_category,
            PracticeOption::ChipStart | PracticeOption::ChipAdvance => all_chips_supported && all_chips_enabled,
            PracticeOption::WeightClass => weight_class_supported,
            PracticeOption::RandomBattle => random_supported,
            PracticeOption::AbdMode | PracticeOption::AbdCap => abd_supported,
            PracticeOption::CsProbFix => cs_prob_supported,
            PracticeOption::Elcpuls2Lc => elcpuls2_lc_supported,
            PracticeOption::Sunlight => sun_supported,
            PracticeOption::DsRules => ds_supported,
            PracticeOption::DsShoutMode => ds_supported && ds_shout_enabled,
            PracticeOption::SeaStepCry => ds_voices_available,
            PracticeOption::RealOpAutoCharge => real_op_auto_charge_supported,
            PracticeOption::ModernMode => modern_supported,
            PracticeOption::ModernPreset => modern_supported && modern_enabled,
            _ => true,
        })
        .collect()
}

/// Show `options`' rows as `session` has them now (those shown).
fn tell_rows(shell: &Shell, session: &Session, options: &[PracticeOption]) {
    let rows = shell.ui().global::<PracticeView>().get_rows();
    for option in options {
        if let Some(at) = session.rows.iter().position(|o| o == option) {
            rows.set_row_data(session.added + at, row(*option, session, &shell.practice.thumbs, shell.settings.input_delay));
        }
    }
}

/// The rows shown as the dummy's Action now has them: a row its Action no longer has taken out, one it has
/// now put in under it (the rows above them, the Action's among them, staying where they are, and the focus
/// with them).
fn lay_out_rows(shell: &Shell, session: &mut Session) {
    let caps = saito_match::capabilities::for_game(&session.game);
    let mut wanted = shown_rows(
        session.opponent.in_fight,
        session.from.is_some(),
        !session.builds.is_empty(),
        !session.catalog_deck.all.is_empty(),
        session.all_chips,
        session.catalog_deck.sections.len() > 1,
        caps.stage_weight_class,
        saito_match::random_battle::supported(&session.game),
        saito_match::abd_mode::supported(&session.game),
        saito_match::cs_prob_fix::supported(&session.game),
        caps.elcpuls2_lc_toggle,
        caps.ds_sun_toggle,
        caps.ds_shout_toggle,
        caps.ds_shout_toggle && session.ds_shout_enabled,
        session.ds_voices_available,
        caps.real_op_auto_charge_toggle,
        !saito_frontend::modern::presets_for_game(&session.game).is_empty(),
        session.modern_preset.is_some(),
    );
    include_panel_styles(&mut wanted, &session.panel_styles);
    if wanted == session.rows {
        return;
    }
    let model = shell.ui().global::<PracticeView>().get_rows();
    let Some(rows) = model.as_any().downcast_ref::<VecModel<PracticeRow>>() else { return };
    // (Gone from the last, then new from the first: each at its place in the list it is in.)
    for at in (0..session.rows.len()).rev() {
        if !wanted.contains(&session.rows[at]) {
            rows.remove(session.added + at);
        }
    }
    session.rows.retain(|o| wanted.contains(o));
    for (at, option) in wanted.iter().enumerate() {
        if session.rows.get(at) != Some(option) {
            session.rows.insert(at, *option);
            rows.insert(session.added + at, row(*option, session, &shell.practice.thumbs, shell.settings.input_delay));
        }
    }
}

/// The dummy that does `in_fight`: its custom screen goes with it, the AI's for one that fights, PicksNothing
/// for AbdInspect and DarkInvs (which play from auto-battle data directly), and the first chip it can for any
/// other (a second pad's own on its screen).
fn dummy(in_fight: InFight) -> Opponent {
    let on_custom_screen = match in_fight {
        InFight::Ai => OnCustomScreen::Ai,
        InFight::AbdInspect | InFight::DarkInvs => OnCustomScreen::PicksNothing,
        _ => OnCustomScreen::PicksFirst,
    };
    Opponent { in_fight, on_custom_screen }
}

/// Where the menu shows `option` now, among its rows (another screen's added first), if it shows it: for the
/// screenshot pass.
#[cfg(any(test, feature = "tour"))]
pub(crate) fn row_of(shell: &Shell, option: PracticeOption) -> Option<i32> {
    let session = shell.practice.session.as_ref()?;
    session.rows.iter().position(|o| *o == option).map(|at| (session.added + at) as i32)
}

/// The place among its builds of the one the dummy of the session on is on, where it offers builds: for the
/// screenshot pass.
#[cfg(any(test, feature = "tour"))]
pub(crate) fn dummys_build(shell: &Shell) -> Option<usize> {
    shell.practice.session.as_ref().filter(|s| !s.builds.is_empty()).map(|s| s.dummys)
}

/// Stable UI kind ID for `PracticeOption::Action` (`practice.slint` `PracticeView.value`).
fn action_ui_value(in_fight: InFight) -> i32 {
    match in_fight {
        InFight::StandsStill => 0,
        InFight::MovesAround => 1,
        InFight::AttacksAtRandom => 2,
        InFight::Ai => 3,
        InFight::SecondPad => 4,
        InFight::AbdInspect => 5,
        InFight::DarkInvs => 6,
        InFight::Dodges => 7,
    }
}

/// The dummy's Actions, in the row's order (`action_ui_value` maps each variant to its stable
/// `practice.slint` label). EXE4.5 inserts `InFight::Dodges` right after `StandsStill`;
/// EXE4 and EXE5 append `InFight::AbdInspect`; EXE5 also appends `InFight::DarkInvs`.
#[cfg(feature = "ai")]
const ACTIONS: [InFight; 5] = [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::Ai, InFight::SecondPad];
#[cfg(not(feature = "ai"))]
const ACTIONS: [InFight; 4] = [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::SecondPad];
#[cfg(feature = "ai")]
const EXE45_ACTIONS: [InFight; 6] = [InFight::StandsStill, InFight::Dodges, InFight::MovesAround, InFight::AttacksAtRandom, InFight::Ai, InFight::SecondPad];
#[cfg(not(feature = "ai"))]
const EXE45_ACTIONS: [InFight; 5] = [InFight::StandsStill, InFight::Dodges, InFight::MovesAround, InFight::AttacksAtRandom, InFight::SecondPad];
#[cfg(feature = "ai")]
const ABD_ACTIONS: [InFight; 6] = [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::Ai, InFight::SecondPad, InFight::AbdInspect];
#[cfg(not(feature = "ai"))]
const ABD_ACTIONS: [InFight; 5] = [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::SecondPad, InFight::AbdInspect];
#[cfg(feature = "ai")]
const EXE5_ACTIONS: [InFight; 7] = [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::Ai, InFight::SecondPad, InFight::AbdInspect, InFight::DarkInvs];
#[cfg(not(feature = "ai"))]
const EXE5_ACTIONS: [InFight; 6] = [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::SecondPad, InFight::AbdInspect, InFight::DarkInvs];

fn actions_for(game: &str) -> &'static [InFight] {
    let caps = saito_match::capabilities::for_game(game);
    if caps.practice_dark_invs {
        &EXE5_ACTIONS
    } else if caps.practice_real_op_dodges {
        &EXE45_ACTIONS
    } else if saito_match::abd_mode::supported(game) {
        &ABD_ACTIONS
    } else {
        &ACTIONS
    }
}

/// The Level row's values (`ai::LEVELS`: Easy, Normal, Hard); Normal at first.
const LEVEL_COUNT: usize = 3;
const NORMAL: usize = 1;

/// The dummy's level as this visit last left it in one of Practice's own sessions.
fn kept_level(shell: &Shell) -> usize {
    shell.practice.visit.menu.level.unwrap_or(NORMAL)
}

/// The dummy's setup as this visit last left it in one of Practice's own sessions.
fn kept_opponent(shell: &Shell, game: &str) -> Opponent {
    let action = shell
        .practice
        .visit
        .menu
        .action
        .filter(|a| actions_for(game).contains(a))
        .unwrap_or(InFight::StandsStill);
    dummy(action)
}

/// The battle's options as this visit last left them in one of Practice's own sessions.
fn kept_options(shell: &Shell) -> Options {
    let menu = &shell.practice.visit.menu;
    let chip_draw = if menu.folder_order { ChipDraw::FolderOrder } else { ChipDraw::Shuffled };
    // (The emotions it holds, by name, are the game's: `start` finds them in it.)
    Options { hp_mode: menu.hp_mode, full_gauge: menu.full_gauge, chip_draw, ..Options::default() }
}

/// Start a practice session: the two cards while it is made ready (if it has them), then the battle, with the
/// practice menu behind Start and Esc. A session already on ends first. Err: why it can't start, as the player
/// reads it (what the code said is in the log).
pub fn start(shell: &mut Shell, mut start: Start) -> Result<(), UserError> {
    // A session another screen started (Play's, beside a waiting invite) has the usual menu: the Dummy's build
    // offers the game's builds that can be played, the dummy on the player's own at first; and one started
    // again in the same wait goes on with what the last was left at.
    let kept = start.from.and_then(|(from, _)| shell.practice.waiting.take().filter(|k| k.from == from));
    if start.from.is_some()
        && start.builds.is_empty()
        && let Some(kit) = builds::kit(shell).filter(|kit| kit.game == start.game)
    {
        start.builds = picks(&listed(shell, &kit));
        let named = |name: &str| start.builds.iter().position(|p| p.build.name == name);
        let dummys = kept.as_ref().and_then(|k| k.dummys.as_deref()).and_then(named);
        match (dummys, named(&start.you.name)) {
            (Some(at), _) => {
                start.dummys = at;
                start.dummy = start.builds[at].build.clone();
            }
            (None, Some(at)) => start.dummys = at,
            // (The player's own isn't among them: the menu offers none.)
            (None, None) => start.builds.clear(),
        }
    }
    if let Some(k) = &kept {
        (start.opponent, start.level, start.options, start.ds_sea_step_cry) = (k.opponent, k.level, k.options, k.ds_sea_step_cry);
        shell.set_battle_music(&k.music);
    } else if start.from.is_some() {
        shell.set_battle_music(&crate::music::Music::default());
    }
    let Some(ready) = shell.games.ready(&start.game) else {
        crate::errors::log("starting practice", &format_args!("{} isn't ready", start.game));
        return Err(UserError::Other);
    };
    let content = ready.content();
    let mut m = Match::empty(content, &start.game).map_err(|why| {
        crate::errors::log("making a practice match", &why);
        UserError::Other
    })?;
    let abd_mode = if start.from.is_none() && saito_match::abd_mode::supported(&start.game) {
        shell
            .practice
            .visit
            .menu
            .abd_mode
            .filter(|m| m.allowed_for(&start.game))
            .unwrap_or_else(|| saito_match::AbdMode::default_for(&start.game))
    } else {
        saito_match::AbdMode::default_for(&start.game)
    };
    let abd_chip_cap = if start.from.is_none() && saito_match::abd_mode::supported(&start.game) {
        shell.practice.visit.menu.abd_chip_cap.filter(|&c| saito_match::abd_mode::chip_cap_allowed(&start.game, Some(c)))
    } else {
        None
    };
    let custom_builds = [start.you.clone(), start.dummy.clone()];
    let custom_sides = [custom_builds[0].side_for(content, abd_mode), custom_builds[1].side_for(content, abd_mode)];
    let random_battle = if start.from.is_none() && saito_match::random_battle::supported(&start.game) {
        shell.practice.visit.menu.random_battle
    } else {
        None
    };
    if let Some(rank) = random_battle {
        match saito_match::random_battle::build_match_sides(content, rank, start.seed) {
            Ok(sides) => {
                m.sides = sides;
                m.random_battle = Some(rank);
            }
            Err(why) => {
                crate::errors::log("starting random battle practice", &why);
                m.sides = custom_sides;
            }
        }
    } else {
        m.sides = custom_sides;
    }
    m.abd_mode = abd_mode;
    m.abd_chip_cap = abd_chip_cap;
    let cs_prob_fix = if start.from.is_none() && saito_match::cs_prob_fix::supported(&start.game) {
        shell.practice.visit.menu.cs_prob_fix.clamp_for(&start.game)
    } else {
        saito_match::CsProbFix::NONE
    };
    m.cs_prob_fix = cs_prob_fix;
    let caps = saito_match::capabilities::for_game(&start.game);
    let elcpuls2_lc = caps.elcpuls2_lc_toggle && start.elcpuls2_lc;
    let sun_enabled = if caps.ds_sun_toggle { start.sun_enabled } else { true };
    let ds_shout_enabled = caps.ds_shout_toggle && start.ds_shout_enabled;
    let ds_shout_max_only = ds_shout_enabled && start.ds_shout_max_only;
    let ds_voices_available = start.game == "exe5" && ready.loaded.has_ds_voices();
    let ds_sea_step_cry = ds_voices_available && start.ds_sea_step_cry;
    let real_op_auto_charge = caps.real_op_auto_charge_toggle && start.real_op_auto_charge;
    let tournament_intro = start.tournament_intro;
    m.elcpuls2_lc = elcpuls2_lc;
    m.sun_enabled = sun_enabled;
    m.ds_shout_enabled = ds_shout_enabled;
    m.ds_shout_max_only = ds_shout_max_only;
    m.real_op_auto_charge = [real_op_auto_charge, false];
    m.tournament_intro = tournament_intro;
    m.foldrbak_once = caps.foldrbak_once_toggle && start.foldrbak_once;
    m.pa_limit = if caps.pa_limit_toggle { start.pa_limit } else { saito_battle::setup::PaLimit::Default };
    let arena_weight_filter = if caps.stage_weight_class && start.from.is_none() {
        shell.practice.visit.menu.arena_weight_filter.min(3)
    } else {
        0
    };
    m.stage_weight_class = if caps.stage_weight_class { practice_weight_class(arena_weight_filter) } else { saito_match::StageWeightClass::TriBattle };
    // (Single battles, one after another: the user, "training mode should just be repeated single battles". A
    // match of one round is the single battle's type, with no BATTLE 1 START! banner: `saito_match::match_effects`.)
    m.rounds.truncate(1);
    let places = Places::available(content, &start.game, &ready.loaded.game.others);
    let place = match &kept {
        Some(k) => [ARENA, BACKGROUND].map(|part| if k.place[part] < places.len(part) { k.place[part] } else { 0 }),
        None => places.chosen(content, &start.round),
    };
    want_pictures(shell, &start.game);
    apply_place(&places, content, &mut m, place, start.seed);
    // (A set is made of a structurally valid match with both folders whole; custom ruleset limits are
    // already checked against each build's own ruleset via `Checked::under`, so do not re-enforce
    // default base-game folder/budget limits here — S-286.)
    if let Some(problem) = saito_match::check::playable_problems(content, &m).first() {
        crate::errors::log("starting practice", &problem.said());
        return Err(UserError::BuildUnusable { reason: None });
    }
    end(shell);
    let ui = shell.ui();
    let view = ui.global::<PracticeView>();
    let cards = start.cards.then(|| {
        // (The dummy has no name: its build is who it is.)
        let mut cards = [card(shell, &ready, view.get_you(), &shell.settings.name, &start.you), card(shell, &ready, view.get_dummy(), "", &start.dummy)];
        cards[1].name = std::mem::take(&mut cards[1].build);
        cards
    });
    let inputs = shell.practice.visit.menu.inputs;
    let place_labels = places.labels_with(content, |tier, n| view.invoke_arena_weight_label(tier as i32, n as i32).into());
    let graphics = ready.graphics(shell.i18n.code);
    let names = Names::of(content, &graphics);
    let emotions = emotions_of(content, &names);
    let catalog_deck = CatalogDeck::of(&ready.loaded.game.dir, &start.game, content, &names);
    let (all_chips, chip_category, chip_start, chip_advance) = if let Some(k) = &kept {
        (k.all_chips, k.chip_category, k.chip_start, k.chip_advance)
    } else if start.from.is_none() {
        let m = &shell.practice.visit.menu;
        (m.all_chips, m.chip_category, m.chip_start, m.chip_advance)
    } else {
        (false, 0, 0, CatalogAdvance::Sequential)
    };
    let all_chips = all_chips && !catalog_deck.all.is_empty();
    let chip_category = chip_category.min(catalog_deck.sections.len());
    let chip_len = catalog_deck.chips_for(chip_category).len();
    let chip_start = if chip_len == 0 { 0 } else { chip_start % chip_len };
    // (Practice's own: the emotions this visit holds the sides in, by name, of those the game has.)
    if start.from.is_none() {
        let named = |name: &Option<String>| name.as_deref().and_then(|n| emotions.iter().map(|(e, _)| *e).find(|e| content.rules().emotion.name(*e) == n));
        start.options.emotions = [named(&shell.practice.visit.menu.emotions[0]), named(&shell.practice.visit.menu.emotions[1])];
    }
    let modern_supported = !saito_frontend::modern::presets_for_game(&start.game).is_empty();
    let modern_preset = if start.from.is_none() {
        (modern_supported && shell.settings.modern_enabled)
            .then(|| shell.settings.modern_preset_for(&start.game))
            .flatten()
    } else {
        start.modern_preset.filter(|p| p.game == start.game)
    };
    let modern_preset_label = shell
        .settings
        .modern_preset_for(&start.game)
        .map(|p| crate::modern::preset_label(shell, p))
        .unwrap_or_default();
    let panel_styles = thumbs::panel_styles(content, &ready.graphics(shell.i18n.code), view.get_follow_background().to_string());
    let saved_style = if start.from.is_some() { kept.as_ref().map(|k| &k.panel_style) } else { shell.practice.visit.panel_style.as_ref() };
    let panel_style = saved_style.filter(|(game, at)| *game == start.game && *at < panel_styles.len()).map_or(0, |(_, at)| *at);
    let mut session = Session {
        from: start.from,
        exit: start.exit.is_some(),
        game: start.game.clone(),
        m,
        custom_builds,
        random_battle,
        abd_mode,
        abd_chip_cap,
        cs_prob_fix,
        elcpuls2_lc,
        sun_enabled,
        ds_shout_enabled,
        ds_shout_max_only,
        ds_voices_available,
        ds_sea_step_cry,
        real_op_auto_charge,
        tournament_intro,
        modern_preset,
        modern_preset_label,
        seed: start.seed,
        places,
        place_labels,
        panel_styles,
        panel_style,
        place,
        arena_weight_filter,
        music: crate::music::shown(shell),
        music_revision: shell.games.music_revision,
        favorite_draw_keys: crate::music::available_draw_favorites(
            &shell.games,
            &shell.settings.favorite_music,
            &shell.settings.favorite_pool,
        )
        .into_iter()
        .map(|(g, s)| crate::music::track_key(&g, &s))
        .collect(),
        favorite_combo: if crate::music::available_favorites(&shell.games, &shell.settings.favorite_music).is_empty() {
            view.get_favorite_combo_empty().to_string()
        } else {
            view.get_favorite_combo_apply().to_string()
        },
        full: start.full,
        added: start.rows.len(),
        rows: shown_rows(
            start.opponent.in_fight,
            start.from.is_some(),
            !start.builds.is_empty(),
            !catalog_deck.all.is_empty(),
            all_chips,
            catalog_deck.sections.len() > 1,
            caps.stage_weight_class,
            saito_match::random_battle::supported(&start.game),
            saito_match::abd_mode::supported(&start.game),
            saito_match::cs_prob_fix::supported(&start.game),
            caps.elcpuls2_lc_toggle,
            caps.ds_sun_toggle,
            caps.ds_shout_toggle,
            ds_shout_enabled,
            ds_voices_available,
            caps.real_op_auto_charge_toggle,
            modern_supported,
            modern_preset.is_some(),
        ),
        opponent: start.opponent,
        level: start.level,
        options: start.options,
        catalog_deck,
        all_chips,
        chip_category,
        chip_start,
        chip_advance,
        inputs,
        emotions,
        #[cfg(feature = "ai")]
        ai: None,
        #[cfg(feature = "ai")]
        getting_ready: GettingReady::default(),
        dummys: start.dummys.min(start.builds.len().saturating_sub(1)),
        builds: start.builds,
        menu_at_start: start.menu,
        menu_open: false,
        round: None,
        held: [0; 2],
    };
    include_panel_styles(&mut session.rows, &session.panel_styles);
    let rows: Vec<PracticeRow> = start
        .rows
        .iter()
        .map(|text| PracticeRow { option: PracticeOption::Added, text: text.into(), ..Default::default() })
        .chain(session.rows.iter().map(|o| row(*o, &session, &shell.practice.thumbs, shell.settings.input_delay)))
        .collect();
    view.set_rows(ModelRc::new(VecModel::from(rows)));
    view.set_fights(cfg!(feature = "ai"));
    view.set_leave(start.from.is_none() || start.exit.is_some());
    view.set_exit_word(start.exit.clone().unwrap_or_default().into());
    view.set_session_yours(start.you.name.as_str().into());
    view.set_session_dummys(start.dummy.name.as_str().into());
    view.set_inputs(inputs);
    view.set_held_yours(0);
    view.set_held_dummys(0);
    // (The player's input delay netplay's, the one setting both change: the user, "practice mode should have the same
    // input delay as netplay and adjusting it should adjust the netplay delay".)
    #[cfg_attr(not(feature = "ai"), allow(unused_mut))] // (the dummy's AI plugged in)
    let mut driver = LivePlayer::against(set_of(content, &session.m, start.seed), start.opponent, start.seed as u64)
        .with_training(start.options)
        .with_chip_catalog(session.active_chip_catalog())
        .with_input_delay(shell.settings.input_delay);
    #[cfg(feature = "ai")]
    ai::replug(&mut driver, &mut session, &mut shell.practice.weights);
    view.set_getting_ready(GettingReady::default());
    let presentation = crate::music::practice_presentation(shell, &ready, start.seed);
    shell.start_battle(BattleStart {
        owner: ScreenId::Practice,
        kind: BattleKind::Practice,
        game: start.game.clone(),
        ready: None,
        set: set_of(content, &session.m, start.seed),
        play: Play::Drive(Box::new(driver)),
        viewer: 0,
        recorder: None,
        cards,
        full: start.full,
        // Both standalone and room-waiting practice play the picked/background battle music (S-060).
        music: crate::battle::BattleMusic::Picked,
        gate: None,
        presentation,
        abd_log: saito_match::abd_mode::supported(&start.game).then(|| crate::abd_stats::AbdLogContext {
            game: start.game.clone(),
            mode: "practice",
            abd_mode,
            abd_chip_cap,
            players: [shell.settings.name.clone(), start.dummy.name.clone()],
        }),
        modern_preset,
        player_names: [shell.settings.name.clone(), String::new()],
    });
    shell.practice.session = Some(session);
    Ok(())
}

/// The set a practice session plays: the match's, its rounds' START the host's as every match's
/// (`HostKeys::pause`): START in the fight opens the practice menu, which holds the battle (`battle/hold.rs`),
/// and the game's own pause never runs. (Practice is neither online nor recorded.)
fn set_of(content: &std::sync::Arc<saito_battle::Content>, m: &Match, seed: u32) -> Set {
    let first = m.round(content, seed);
    let folders = [0, 1].map(|side| m.sides[side].folder(content).saved().expect("a checked match's folder is whole"));
    Set::new(content.clone(), first, folders)
}

/// End the practice session on, if one is: its battle (or the cards before it) goes, and the screen shown is
/// what shows. What starts a session from outside calls this when its wait is over (an opponent joined, the
/// invite canceled): what its menu was left at is forgotten.
pub fn end(shell: &mut Shell) {
    close_cs_prob_dialog(shell);
    shell.practice.waiting = None;
    let Some(ended) = shell.practice.session.take() else {
        return;
    };
    if ended.from.is_some() {
        shell.set_battle_music(&crate::music::Music::default());
    }
    if shell.loading_of(ScreenId::Practice) {
        shell.cancel_loading();
    }
    if ours(shell) {
        shell.end_battle();
    }
    forget(shell);
}

fn open_cs_prob_dialog(shell: &mut Shell) {
    let Some((game, fix)) = shell.practice.session.as_ref().map(|s| (s.game.clone(), s.cs_prob_fix)) else { return };
    if !saito_match::cs_prob_fix::supported(&game) {
        return;
    }
    shell.practice.cs_prob_dialog = true;
    shell.nav.open("cs-prob.", crate::nav::Key::new("cs-prob.list.item", 0));
    let ui = shell.ui();
    let view = ui.global::<PracticeView>();
    view.set_cs_prob_items(crate::screens::play::cs_prob_items(shell, &game, fix));
    view.set_cs_prob_dialog(true);
}

pub(crate) fn close_cs_prob_dialog(shell: &mut Shell) -> bool {
    if !shell.practice.cs_prob_dialog {
        return false;
    }
    shell.practice.cs_prob_dialog = false;
    shell.nav.close("cs-prob.");
    shell.ui().global::<PracticeView>().set_cs_prob_dialog(false);
    true
}

fn set_cs_prob_fix(shell: &mut Shell, fix: saito_match::CsProbFix) {
    let Some(mut session) = shell.practice.session.take() else { return };
    if !saito_match::cs_prob_fix::supported(&session.game) {
        shell.practice.session = Some(session);
        return;
    }
    let fix = fix.clamp_for(&session.game);
    session.cs_prob_fix = fix;
    if session.from.is_none() {
        shell.practice.visit.menu.cs_prob_fix = fix;
    }
    restart_set(shell, &mut session);
    tell_rows(shell, &session, &[PracticeOption::CsProbFix]);
    let game = session.game.clone();
    shell.practice.session = Some(session);
    shell.sound.play(Cue::Pick);
    shell.ui().global::<PracticeView>().set_cs_prob_items(crate::screens::play::cs_prob_items(shell, &game, fix));
}

fn toggle_cs_prob_item(shell: &mut Shell, index: i32) {
    let Some((game, current)) = shell.practice.session.as_ref().map(|s| (s.game.clone(), s.cs_prob_fix)) else { return };
    let Some(entry) = saito_match::cs_prob_fix::effects(&game).get(index.max(0) as usize) else { return };
    set_cs_prob_fix(shell, current.toggled(entry.bit));
}

/// End the practice session another screen started for a while, its wait going on (a phone's STOP PRACTICE):
/// its next session in the same wait starts where its menu was left (the Dummy's build, the dummy's Action and
/// Level, the place, the music, and the battle's options).
pub fn stop(shell: &mut Shell) {
    let kept = shell.practice.session.as_ref().and_then(|s| {
        let (from, _) = s.from?;
        let dummys = s.builds.get(s.dummys).map(|p| p.build.name.clone());
        Some(Kept { from, opponent: s.opponent, level: s.level, options: s.options, place: s.place, panel_style: (s.game.clone(), s.panel_style), dummys, music: shell.battle_music(), ds_sea_step_cry: s.ds_sea_step_cry, all_chips: s.all_chips, chip_category: s.chip_category, chip_start: s.chip_start, chip_advance: s.chip_advance })
    });
    end(shell);
    shell.practice.waiting = kept;
}

/// Whether a practice session is on (being made ready, or running).
#[cfg_attr(not(feature = "tour"), allow(dead_code))] // (The screenshot pass asks.)
pub fn running(shell: &Shell) -> bool {
    shell.practice.session.is_some()
}

/// Sync an active waiting-room practice session's EXE4.5 Auto Charge setting when the host
/// toggles room permission or their own Auto Charge pill while waiting.
pub fn set_real_op_auto_charge(shell: &mut Shell, on: bool) {
    let Some(mut session) = shell.practice.session.take() else { return };
    if session.from.is_some()
        && saito_match::capabilities::for_game(&session.game).real_op_auto_charge_toggle
        && session.real_op_auto_charge != on
    {
        session.real_op_auto_charge = on;
        apply_real_op_auto_charge(shell, &mut session);
        tell_rows(shell, &session, &[PracticeOption::RealOpAutoCharge]);
    }
    shell.practice.session = Some(session);
}

/// Sync an active waiting-room practice session's EXE6 ElcPuls2 setting when the host
/// toggles it while waiting.
pub fn set_elcpuls2_lc(shell: &mut Shell, lc: bool) {
    let Some(mut session) = shell.practice.session.take() else { return };
    if session.from.is_some()
        && saito_match::capabilities::for_game(&session.game).elcpuls2_lc_toggle
        && session.elcpuls2_lc != lc
    {
        session.elcpuls2_lc = lc;
        restart_set(shell, &mut session);
        tell_rows(shell, &session, &[PracticeOption::Elcpuls2Lc]);
    }
    shell.practice.session = Some(session);
}

/// The place the practice session on is fought on (its lists' places, 0 Random).
#[cfg_attr(not(feature = "tour"), allow(dead_code))] // (The screenshot pass asks.)
pub(crate) fn session_place(shell: &Shell) -> Option<[usize; 2]> {
    shell.practice.session.as_ref().map(|s| s.place)
}

/// Whether the battle on is a practice session's.
fn ours(shell: &Shell) -> bool {
    shell.battle.as_ref().is_some_and(|b| b.owner == ScreenId::Practice && b.kind == BattleKind::Practice)
}

/// The UI no longer says anything of a session.
fn forget(shell: &Shell) {
    let ui = shell.ui();
    ui.global::<saito_ui::Shell>().set_battle_note(Default::default());
    let view = ui.global::<PracticeView>();
    view.set_held_yours(0);
    view.set_held_dummys(0);
    view.set_getting_ready(GettingReady::default());
}

/// The practice battle's set again from its start, if one is being played (not under its menu).
/// In Random Battle mode, re-rolls a fresh random folder and stage from a new seed.
fn restart(shell: &mut Shell) -> bool {
    if shell.practice.session.as_ref().is_some_and(|s| s.random_battle.is_some()) {
        if let Some(mut session) = shell.practice.session.take() {
            session.seed = if shell.still { session.seed.wrapping_add(1) } else { clock_seed() };
            restart_set(shell, &mut session);
            shell.practice.session = Some(session);
            return true;
        }
    }
    let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice && b.playing()) else { return false };
    b.restart()
}

/// The session's set again from its start on the arena and with the dummy's build it has now (the Arena row
/// changed, or the Dummy's build: a round's field and its navis are set as it starts), as RESTART starts it
/// over, the menu staying open: the battle behind it steps through the round's opening and is held as its
/// custom screen begins, as ever under the menu (`battle/hold.rs`). (What a new build or arena draws that the battle
/// wasn't made ready for is loaded as it is first drawn.) The dummy's AI, if one is plugged in, has the new set's
/// chips' fingerprints asked for at once (a build it hasn't met: made while the round opens).
fn restart_set(shell: &mut Shell, session: &mut Session) {
    let Some(ready) = shell.games.ready(&session.game) else { return };
    if let Some(rank) = session.random_battle {
        if let Ok(sides) = saito_match::random_battle::build_match_sides(ready.content(), rank, session.seed) {
            session.m.sides = sides;
            session.m.random_battle = Some(rank);
        }
    } else {
        session.m.sides = [
            session.custom_builds[0].side_for(ready.content(), session.abd_mode),
            session.custom_builds[1].side_for(ready.content(), session.abd_mode),
        ];
        session.m.random_battle = None;
    }
    session.m.abd_mode = session.abd_mode;
    session.m.abd_chip_cap = session.abd_chip_cap;
    session.m.cs_prob_fix = session.cs_prob_fix;
    session.m.elcpuls2_lc = session.elcpuls2_lc;
    session.m.sun_enabled = session.sun_enabled;
    session.m.ds_shout_enabled = session.ds_shout_enabled;
    session.m.ds_shout_max_only = session.ds_shout_enabled && session.ds_shout_max_only;
    session.m.real_op_auto_charge = [saito_match::capabilities::for_game(&session.game).real_op_auto_charge_toggle && session.real_op_auto_charge, false];
    session.m.tournament_intro = session.tournament_intro;
    session.m.stage_weight_class = if saito_match::capabilities::for_game(&session.game).stage_weight_class {
        practice_weight_class(session.arena_weight_filter)
    } else {
        saito_match::StageWeightClass::TriBattle
    };
    apply_place(&session.places, ready.content(), &mut session.m, session.place, session.seed);
    let set = set_of(ready.content(), &session.m, session.seed);
    #[cfg(feature = "ai")]
    ai::want_chips(session, &set);
    if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
        b.flush_abd_rounds(true);
        if let Some(log) = b.abd_log.as_mut() {
            log.abd_mode = session.abd_mode;
            log.abd_chip_cap = session.abd_chip_cap;
        }
        if let Some(live) = b.stage.player.live_mut() {
            live.play_set(set);
        }
        b.stage.player.set_chip_catalog(session.active_chip_catalog());
        if b.stage.player.live().is_some() {
            b.restart();
        }
    }
}

/// The session's set on the background it has now (the Background row changed; the user: "changing the
/// background shouldn't change the entire arena either in trianing mode"): the battle goes on where it is, the
/// arena, the HP, the dummy and the round as they were, drawn on the new background from now
/// (`Player::set_backgrounds`: no tick reads a round's background). Its set's arenas are the same: the seed
/// picks a round's arena whether the round names its background or not.
fn redraw_on_background(shell: &mut Shell, session: &mut Session) {
    let Some(ready) = shell.games.ready(&session.game) else { return };
    apply_place(&session.places, ready.content(), &mut session.m, session.place, session.seed);
    let set = set_of(ready.content(), &session.m, session.seed);
    if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
        if b.stage.player.set_backgrounds(set) && shell.practice.visit.music == crate::music::Music::Arranged {
            crate::music::retheme(shell, clock_seed());
        }
    }
}

/// Apply EXE4.5 Real Operation Auto Charge live without restarting the current practice battle,
/// updating both the live battle's effects mask and the stored set for future restarts.
fn apply_real_op_auto_charge(shell: &mut Shell, session: &mut Session) {
    let Some(ready) = shell.games.ready(&session.game) else { return };
    session.m.real_op_auto_charge = [
        saito_match::capabilities::for_game(&session.game).real_op_auto_charge_toggle && session.real_op_auto_charge,
        false,
    ];
    apply_place(&session.places, ready.content(), &mut session.m, session.place, session.seed);
    let set = set_of(ready.content(), &session.m, session.seed);
    if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
        b.stage.player.set_real_op_auto_charge(set);
    }
}

/// How a menu's option changes: stepped by so many, or to a value chosen from its list.
#[derive(Clone, Copy)]
enum Change {
    By(i32),
    To(usize),
}

/// Open the arenas or the backgrounds (`part`) of `game` as the grid of the select `id`, `index` (the menu's
/// row): Random, then `labels`, the list's as the rows say them, each over its picture (the user:
/// "arena selector should be like a dropdown that shows previews of all arenas. background dropdown should be
/// similar"); place `at` chosen.
fn open_places(shell: &mut Shell, id: &str, index: i32, game: &str, part: usize, labels: &[String], at: usize) {
    let random = shell.ui().global::<PracticeView>().get_random().to_string();
    let names: Vec<String> = std::iter::once(random).chain(labels.iter().cloned()).collect();
    let pictures = shell.practice.thumbs.open(game, part, names.len());
    shell.pick_grid(id, index, names, at, ModelRc::from(pictures));
}

fn include_panel_styles(rows: &mut Vec<PracticeOption>, styles: &[thumbs::PanelStyle]) {
    if styles.len() > 2 && let Some(at) = rows.iter().position(|o| *o == PracticeOption::Background) {
        rows.insert(at + 1, PracticeOption::PanelStyle);
    }
}

/// Make the pictures of `game`'s places for its grids, if they aren't (on a thread of their own; the screenshot
/// pass's at once).
fn want_pictures(shell: &mut Shell, game: &str) {
    let Some(ready) = shell.games.ready(game) else { return };
    let now = shell.still;
    shell.practice.thumbs.want(game, ready.content(), &ready.loaded.graphics, &ready.loaded.game.others, now);
}

/// Ordered locally available background keys for `game` (matching [`open_background_grid`] indices minus 1).
/// Filters out background pool titles whose ROMs are not installed locally (e.g. Vol. 1 `exe1`/`exe2`/`exe3`
/// when only Vol. 2 is present).
pub(crate) fn background_list(ready: &Ready, game: &str) -> Vec<String> {
    Places::available(ready.content(), game, &ready.loaded.game.others).backgrounds
}

/// Game id and local background name resolved from a pool/written background name.
pub(crate) fn pool_background_parts<'c>(content: &'c Content, game: &str, written: &str) -> Option<(&'c str, &'c str)> {
    pool_background(content, game, written)
}

/// Begin generating background preview thumbnails for `game` if not already started.
pub(crate) fn want_background_thumbs(shell: &mut Shell, game: &str) {
    want_pictures(shell, game);
}

/// Poll background thumbnail generation and populate any open grid picker.
pub(crate) fn poll_background_thumbs(shell: &mut Shell) {
    shell.practice.thumbs.poll();
}

/// Open the background thumbnail grid picker for any screen control (`id`, `index`).
pub(crate) fn open_background_grid(shell: &mut Shell, id: &str, index: i32, game: &str, at: usize) {
    let first = shell.ui().global::<PracticeView>().get_random().to_string();
    open_background_grid_with_first(shell, id, index, game, at, first);
}

/// Open the background thumbnail grid picker with a custom label at index 0 (e.g. "None (Unbound)").
pub(crate) fn open_background_grid_with_first(shell: &mut Shell, id: &str, index: i32, game: &str, at: usize, first_label: String) {
    let Some(ready) = shell.games.ready(game) else { return };
    want_pictures(shell, game);
    let labels = Places::available(ready.content(), game, &ready.loaded.game.others).labels(ready.content())[BACKGROUND].clone();
    let names: Vec<String> = std::iter::once(first_label).chain(labels).collect();
    let pictures = shell.practice.thumbs.open(game, BACKGROUND, names.len());
    shell.pick_grid(id, index, names, at, ModelRc::from(pictures));
}

/// A build's card before the battle, `role` (YOU, DUMMY) over `name`: the build's name and its navi's name in the
/// language shown.
fn card(shell: &Shell, ready: &Rc<Ready>, role: slint::SharedString, name: &str, build: &Build) -> VersusCard {
    let content = ready.content();
    let graphics = ready.graphics(shell.i18n.code);
    let names = Names::of(content, &graphics);
    VersusCard {
        role,
        name: name.into(),
        build: build.name.as_str().into(),
        navi: names.navi(build.side.navi(content)).into(),
        progress: 0.0,
    }
}

/// Start a practice session of the selected game between new builds of its first two versions, the dummy
/// standing still, the battle's options `options`: for development (`SAITO_PRACTICE=<game>`, with the options
/// as Practice last left them) and the screenshot pass (with none), which have no builds of the player's to go
/// by.
pub fn start_development_battle(shell: &mut Shell, seed: u32, options: Options) {
    let Some((game, ready)) = shell.ready() else { return };
    let builds = match new_builds(ready.content(), &game) {
        Ok(builds) => builds,
        Err(why) => return crate::errors::log("making a practice match", &why),
    };
    let dummy = builds.get(1).unwrap_or(&builds[0]).clone();
    let start = Start { seed, options, level: kept_level(shell), ..Start::new(&game, builds[0].clone(), dummy) };
    // (Why it can't start is in the log.)
    let _ = self::start(shell, start);
}

/// A new build from each of `game`'s groups (its versions), named for its version.
pub fn new_builds(content: &std::sync::Arc<saito_battle::Content>, game: &str) -> Result<Vec<Build>, String> {
    let builds = Builds::of(content, game)?;
    if builds.groups.is_empty() {
        return Ok(vec![Build { name: as_title(game), side: builds.new_build(content, "")?, stored: None }]);
    }
    builds
        .groups
        .iter()
        // (A name to tell them by: the version's id, as a title.)
        .map(|v| Ok(Build { name: as_title(&v.id), side: builds.new_build(content, &v.id)?, stored: None }))
        .collect()
}

/// A key as a title: its words apart, the first letter a capital (`falzar`, "Falzar").
fn as_title(key: &str) -> String {
    let mut name = key.replace(['-', '_'], " ");
    if let Some(first) = name.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    name
}

/// All chips of the active game grouped by library section in canonical `library.toml` order,
/// plus any extra `ChipFlags::DARK` chips (such as EXE4's 8 Dark Chips) under `LibrarySection::Dark`.
#[derive(Clone, Default)]
struct CatalogDeck {
    sections: Vec<(LibrarySection, Vec<ChipHandle>)>,
    all: Vec<ChipHandle>,
    names: std::collections::HashMap<ChipHandle, String>,
}

impl CatalogDeck {
    fn of(dir: &std::path::Path, game: &str, content: &Content, names: &Names) -> CatalogDeck {
        let lib = saito_content::library::load(&dir.join(game)).ok().flatten();
        CatalogDeck::from_library(lib.as_ref(), game, content, names)
    }

    fn from_library(lib: Option<&saito_content::library::Library>, game: &str, content: &Content, names: &Names) -> CatalogDeck {
        let mut sections: Vec<(LibrarySection, Vec<ChipHandle>)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let in_game = |id: ChipHandle| saito_match::ids::in_game(content, game, &content.defs.chip(id).key);

        if let Some(lib) = lib {
            for (section, keys) in &lib.chips {
                let mut handles = Vec::new();
                for key in keys {
                    if let Some(id) = content.defs.chip_by_key(key)
                        && in_game(id)
                        && seen.insert(id)
                    {
                        handles.push(id);
                    }
                }
                if !handles.is_empty() {
                    sections.push((*section, handles));
                }
            }
            // Include game dark chips that are omitted from `library.toml` (e.g. EXE4's 8 Dark Chips).
            let extra_dark: Vec<ChipHandle> = (0..content.defs.chips.len() as u16)
                .map(ChipHandle)
                .filter(|&id| {
                    in_game(id)
                        && !seen.contains(&id)
                        && content.chip(id).flags.has(ChipFlags::DARK)
                        && content.chip(id).class != ChipClass::Special
                })
                .collect();
            if !extra_dark.is_empty() {
                for &id in &extra_dark {
                    seen.insert(id);
                }
                if let Some((_, list)) = sections.iter_mut().find(|(s, _)| *s == LibrarySection::Dark) {
                    list.extend(extra_dark);
                } else {
                    sections.push((LibrarySection::Dark, extra_dark));
                }
            }
        } else {
            // Fallback for packs without `library.toml`: group non-special chips by class/dark in handle order.
            for section in [
                LibrarySection::Standard,
                LibrarySection::Mega,
                LibrarySection::Giga,
                LibrarySection::Dark,
                LibrarySection::ProgramAdvance,
            ] {
                let handles: Vec<ChipHandle> = (0..content.defs.chips.len() as u16)
                    .map(ChipHandle)
                    .filter(|&id| {
                        if !in_game(id) || seen.contains(&id) {
                            return false;
                        }
                        let r = content.chip(id);
                        match section {
                            LibrarySection::Dark => r.flags.has(ChipFlags::DARK) && r.class != ChipClass::Special,
                            LibrarySection::Standard => r.class == ChipClass::Standard && !r.flags.has(ChipFlags::DARK),
                            LibrarySection::Mega => r.class == ChipClass::Mega && !r.flags.has(ChipFlags::DARK),
                            LibrarySection::Giga => r.class == ChipClass::Giga && !r.flags.has(ChipFlags::DARK),
                            LibrarySection::ProgramAdvance => r.class == ChipClass::ProgramAdvance,
                            LibrarySection::Secret => false,
                        }
                    })
                    .collect();
                if !handles.is_empty() {
                    for &id in &handles {
                        seen.insert(id);
                    }
                    sections.push((section, handles));
                }
            }
        }

        let mut all = Vec::new();
        let mut chip_names = std::collections::HashMap::new();
        for (_, list) in &sections {
            for &id in list {
                all.push(id);
                chip_names.entry(id).or_insert_with(|| names.chip(id));
            }
        }
        CatalogDeck { sections, all, names: chip_names }
    }

    fn category_count(&self) -> usize {
        1 + self.sections.len()
    }

    fn category_section(&self, category: usize) -> Option<LibrarySection> {
        category.checked_sub(1).and_then(|i| self.sections.get(i)).map(|(s, _)| *s)
    }

    fn chips_for(&self, category: usize) -> &[ChipHandle] {
        category
            .checked_sub(1)
            .and_then(|i| self.sections.get(i))
            .map(|(_, list)| list.as_slice())
            .unwrap_or(&self.all)
    }

    fn label_for(&self, chips: &[ChipHandle], idx: usize) -> String {
        let Some(&id) = chips.get(idx) else { return String::new() };
        let name = self.names.get(&id).map(String::as_str).unwrap_or("");
        format!("#{:03} {name}", idx + 1)
    }

    fn picker_labels(&self, category: usize) -> Vec<String> {
        let chips = self.chips_for(category);
        (0..chips.len()).map(|i| self.label_for(chips, i)).collect()
    }
}

impl Session {
    fn active_chip_catalog(&self) -> Option<ChipCatalog> {
        if !self.all_chips {
            return None;
        }
        let chips = self.catalog_deck.chips_for(self.chip_category);
        if chips.is_empty() {
            return None;
        }
        Some(ChipCatalog {
            chips: chips.to_vec(),
            cursor: self.chip_start % chips.len(),
            advance: self.chip_advance,
        })
    }
}

/// Apply `session`'s active all-chips catalog to the running battle, restarting when the custom screen is
/// currently open behind the menu so the new chips and full hand slots appear immediately.
fn apply_chip_catalog(shell: &mut Shell, session: &mut Session) {
    let in_custom = shell
        .battle
        .as_ref()
        .filter(|b| b.owner == ScreenId::Practice)
        .is_some_and(|b| b.stage.player.battle().round.mode == saito_battle::battle::mode::CUSTOM);
    if in_custom {
        restart_set(shell, session);
    } else if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
        b.stage.player.set_chip_catalog(session.active_chip_catalog());
    }
}

// ---- The places -----------------------------------------------------------------------------------------------

/// The two lists of [`Places`], by their places in a pair: the arenas and the backgrounds.
const ARENA: usize = 0;
const BACKGROUND: usize = 1;

/// The places a practice set may be fought on, as the menu steps through them: the game's arenas
/// (the link battle stages a match may name, `saito_match::link_battle_stages`: the panel layouts and what
/// stands on them that its netbattles are fought on) and the background pool, every game's battle backgrounds
/// (`saito_match::ids::pool_backgrounds`; docs/app.md §1, "The battle's background"), the games in their order
/// and each list in its keys' natural order (a run of digits by its number: `netbattle-2` before
/// `netbattle-10`; a background by its name in its game). Each list is stepped through after Random: the
/// place picked from the seed each round, as a match that names none has it (what practice did before it had
/// them), a background from the whole pool (`BackgroundPick::Pool`). A choice is a list's place, 0 Random.
///
/// The games keep the two apart: a link battle picks its stage and its background each on its own (the rules'
/// `link_pick`), so either goes with any of the other. An arena is said by its place in the list ("12 / 48":
/// the user, "the arena names are meaningless"); a background by its game's name and what that game's locales
/// call it (`crate::backgrounds::name`: "BN4 ACDC Area").
///
/// The arenas are listed once each: a game's link battle stages hold an arena more than once, as records that
/// differ in nothing but the order their actor lists place in ([`same_arena`]: EXE6's each arena twice or four
/// times, one record placing side 0's navi first and another side 1's), and the list shows the first of each
/// such group in its order (the user: "don't show duplicate arenas in the practice mode selector, just show the
/// first of any duplicates"). An arena chosen plays its first record, so a round on it always updates the same
/// side first; Random is the rules' pick over every record, as a match's, the side a coin flip each round.
#[derive(Clone, Default)]
pub struct Places {
    /// Each arena's records, in the list's order: the first is the one it plays.
    arenas: Vec<Vec<StageHandle>>,
    /// Optional weight-class tier for each arena (EXE3: `Some(0)` Light, `Some(1)` Middle, `Some(2)` Heavy; `None` for other games).
    arena_weights: Vec<Option<u8>>,
    /// By the names a match writes for them: the game's own by its name in its game, another game's with its
    /// game (`exe4:acdc-area`).
    backgrounds: Vec<String>,
}

/// Convert Practice's weight-class filter (`0 = All`, `1 = Light`, `2 = Middle`, `3 = Heavy`) to the match pool.
fn practice_weight_class(filter: u8) -> saito_match::StageWeightClass {
    match filter {
        1 => saito_match::StageWeightClass::Light,
        2 => saito_match::StageWeightClass::Middle,
        3 => saito_match::StageWeightClass::Heavy,
        _ => saito_match::StageWeightClass::All,
    }
}

impl Places {
    pub fn of(content: &Content, game: &str) -> Places {
        let mut stages = saito_match::link_battle_stages(content, game);
        let pools = &content.rules().link_pick.pools;
        let pool_of = |s: StageHandle| -> Option<u8> {
            pools.iter().position(|p| p.contains(&s)).map(|i| i as u8)
        };
        stages.sort_by_cached_key(|&s| {
            (
                pool_of(s).unwrap_or(u8::MAX),
                natural(saito_match::ids::local(&content.defs.stage(s).key)),
            )
        });
        let mut arenas: Vec<Vec<StageHandle>> = Vec::new();
        let mut arena_weights: Vec<Option<u8>> = Vec::new();
        for s in stages {
            let tier = pool_of(s);
            match arenas
                .iter_mut()
                .enumerate()
                .find(|(i, records)| arena_weights[*i] == tier && same_arena(content.stage(records[0]), content.stage(s)))
            {
                Some((_, records)) => records.push(s),
                None => {
                    arenas.push(vec![s]);
                    arena_weights.push(tier);
                }
            }
        }
        let mut backgrounds: Vec<String> = saito_match::ids::pool_backgrounds(content).into_iter().map(str::to_string).collect();
        backgrounds.sort_by_cached_key(|b| {
            pool_background(content, game, b).map(|(of, name)| {
                let display = crate::backgrounds::display_game(of, name);
                (
                    crate::games::media_order(display),
                    crate::backgrounds::rom_order(display, name),
                    natural(name),
                    crate::games::media_order(of),
                )
            })
        });
        Places { arenas, arena_weights, backgrounds }
    }

    /// Arena indices (`0`-based into `self.arenas`) matching `filter` (`0 = All`, `1 = Light`, `2 = Middle`, `3 = Heavy`).
    fn filtered_arenas(&self, filter: u8) -> Vec<usize> {
        if filter == 0 || self.arena_weights.iter().all(Option::is_none) {
            return (0..self.arenas.len()).collect();
        }
        let want = Some(filter - 1);
        self.arena_weights
            .iter()
            .enumerate()
            .filter_map(|(i, &w)| (w == want).then_some(i))
            .collect()
    }

    /// Like [`Places::of`], keeping only backgrounds whose source game is either `game` itself or
    /// registered in `others` (locally available from the player's installed ROMs), and collapsing
    /// duplicate EXE1/OSS scenes when both titles are available locally. Online netplay parity is
    /// unaffected because `content.background_pool` itself remains unchanged.
    pub fn available(content: &Content, game: &str, others: &saito_render::graphics::OtherBackgrounds) -> Places {
        let mut places = Places::of(content, game);
        places.backgrounds.retain(|b| {
            pool_background(content, game, b).is_some_and(|(of, name)| {
                (of == game || others.game(of).is_some())
                    && !crate::backgrounds::is_redundant_in_pool(content, game, others, of, name)
            })
        });
        places
    }

    /// How many choices list `part` has, Random with them.
    fn len(&self, part: usize) -> usize {
        1 + if part == ARENA { self.arenas.len() } else { self.backgrounds.len() }
    }

    /// A round on the place `chosen`.
    fn round(&self, chosen: [usize; 2]) -> RoundSettings {
        RoundSettings {
            stage: chosen[ARENA].checked_sub(1).and_then(|at| self.arenas.get(at)).map(|records| records[0]),
            background: chosen[BACKGROUND].checked_sub(1).and_then(|at| self.backgrounds.get(at)).cloned(),
        }
    }

    /// Every round of `m` on the place `chosen`, a Random background drawn from the background pool.
    fn put(&self, m: &mut Match, chosen: [usize; 2]) {
        let round = self.round(chosen);
        m.rounds.iter_mut().for_each(|r| *r = round.clone());
        m.backgrounds = saito_match::BackgroundPick::Pool;
    }

    /// The place `round` states, by the lists' places (what it names that they haven't: Random).
    fn chosen(&self, content: &Content, round: &RoundSettings) -> [usize; 2] {
        let arena = round.stage.map(|s| saito_match::ids::local(&content.defs.stage(s).key));
        [self.find(content, ARENA, arena), self.find(content, BACKGROUND, round.background.as_deref())]
    }

    /// Where the choice named by `key` is in list `part` (none, or one the list hasn't: Random). A stage is
    /// found as its arena, the first of its records or another.
    fn find(&self, content: &Content, part: usize, key: Option<&str>) -> usize {
        let stage = |s: StageHandle| saito_match::ids::local(&content.defs.stage(s).key);
        let named = |at: usize| match part {
            ARENA => self.arenas[at - 1].iter().any(|&s| key == Some(stage(s))),
            _ => self.key(content, part, at) == key,
        };
        key.and_then(|_| (1..self.len(part)).find(|&at| named(at))).unwrap_or(0)
    }

    /// The key choice `at` of list `part` is named by: the stage its arena plays, the name a match writes for a
    /// background (none: Random).
    fn key<'c>(&'c self, content: &'c Content, part: usize, at: usize) -> Option<&'c str> {
        let at = at.checked_sub(1)?;
        if part == ARENA { self.arenas.get(at).map(|records| saito_match::ids::local(&content.defs.stage(records[0]).key)) } else { self.backgrounds.get(at).map(String::as_str) }
    }

    /// What each choice of the two lists but Random is shown as, in the language shown: an arena its place in
    /// the list ("12 / 48", or "Light 1" / "Middle 1" / "Heavy 1" for weight-classed games), a background its
    /// game's name and its own ("BN4 ACDC Area").
    fn labels(&self, content: &Content) -> [Vec<String>; 2] {
        self.labels_with(content, |tier, n| match tier {
            0 => format!("Light {n}"),
            1 => format!("Middle {n}"),
            _ => format!("Heavy {n}"),
        })
    }

    fn labels_with(&self, content: &Content, weight_label: impl Fn(u8, usize) -> String) -> [Vec<String>; 2] {
        let place = |at: usize, of: usize| format!("{} / {of}", at + 1);
        let mut tier_counts = [0usize; 3];
        let arenas: Vec<String> = (0..self.arenas.len())
            .map(|at| match self.arena_weights.get(at).copied().flatten() {
                Some(tier) if (tier as usize) < tier_counts.len() => {
                    tier_counts[tier as usize] += 1;
                    weight_label(tier, tier_counts[tier as usize])
                }
                _ => place(at, self.arenas.len()),
            })
            .collect();
        let background = |b: &String| match pool_background(content, content.game(), b) {
            Some((game, name)) => crate::backgrounds::name(game, name),
            None => b.clone(),
        };
        [arenas, self.backgrounds.iter().map(background).collect()]
    }
}

/// Apply `chosen` (`[arena, background]`) to `m`. When Random background (`0`) is selected and some games in
/// `content.background_pool` are unavailable locally (e.g. Vol. 1 ROMs missing), pick deterministically from
/// `places.backgrounds` so Random never lands on an unavailable title and falls back to the default stage.
fn apply_place(places: &Places, content: &Content, m: &mut Match, chosen: [usize; 2], seed: u32) {
    places.put(m, chosen);
    if chosen[BACKGROUND] == 0 && !places.backgrounds.is_empty() && places.backgrounds.len() < content.background_pool.len() {
        let idx = (seed.wrapping_mul(0x9E37_79B1) as usize) % places.backgrounds.len();
        let picked = places.backgrounds[idx].clone();
        for round in &mut m.rounds {
            round.background = Some(picked.clone());
        }
    }
}

/// The game's emotions a side can be held in (`EmotionRules::holdable`) as the Emotion row offers them, with
/// their words in the language shown (the game's `[emotions]` table; one it hasn't, by its name): Full Synchro and
/// Angry, then the game's own (the user's order: BN4's and BN5's Worried and Evil, BN6's Tired and Very tired),
/// [`menu_place`].
fn emotions_of(content: &Content, names: &Names) -> Vec<(Emotion, String)> {
    let rules = &content.rules().emotion;
    let mut held = rules.holdable();
    held.sort_by_key(|(_, w)| menu_place(w));
    held.into_iter()
        .map(|(e, _)| {
            let name = rules.name(e);
            (e, names.text(saito_content::locale::EMOTIONS, name).unwrap_or_else(|| name.to_string()))
        })
        .collect()
}

/// Where an emotion goes among the Emotion row's values, by the facts that hold it (the framework's, no game's
/// names): a mood of 0xFF (Full Synchro), anger, then a low mood or held tired (Worried, Tired), then a mood of 0
/// or exhausted (Evil, Very tired).
fn menu_place(w: &EmotionWhen) -> u8 {
    if w.mood == Some(0xFF) {
        0
    } else if w.angry == Some(true) {
        1
    } else if w.mood_below.is_some() || w.tired == Some(true) {
        2
    } else if w.mood == Some(0) || w.exhausted == Some(true) {
        3
    } else {
        4
    }
}

/// Whether two stages are the same arena: everything they state the same, the actors they place with them,
/// whatever the order their actor lists place them in (which only says who is updated first), and whatever their
/// effects (the user, of EXE6's netbattle-95 and 96 and EXE5's 93 and 94, which differ in effects alone, by a bit
/// nothing reads: "they should count as duplicates too").
fn same_arena(a: &StageData, b: &StageData) -> bool {
    let StageData { layout, panel_pattern, music, mode, battle_number, effects: _, actors } = a;
    let count = |list: &[ActorEntry], e: &ActorEntry| list.iter().filter(|x| *x == e).count();
    (layout, panel_pattern, music, mode, battle_number) == (&b.layout, &b.panel_pattern, &b.music, &b.mode, &b.battle_number)
        && actors.len() == b.actors.len()
        && actors.iter().all(|e| count(actors, e) == count(&b.actors, e))
}

/// What `key` sorts by in its natural order: each run of digits as wide as any number's, so by its number
/// (`netbattle-2` before `netbattle-10`).
fn natural(key: &str) -> String {
    let (mut out, mut digits) = (String::with_capacity(key.len() + 16), String::new());
    for c in key.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(char::is_ascii_digit) {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out += &format!("{digits:0>20}");
            digits.clear();
        }
        out.extend(c);
    }
    out
}

/// The game and the name in its game of the background a match of `game` names `written` (one of the pool's).
fn pool_background<'c>(content: &'c Content, game: &str, written: &str) -> Option<(&'c str, &'c str)> {
    saito_match::ids::background(content, game, written).and_then(|id| content.background_of(id))
}

// ---- The screen ----------------------------------------------------------------------------------------------

/// PRACTICE: a visit to Practice starts, the player's build `build` of `game` (its name, as its file names it), and
/// Practice goes straight into a session on it ([`Practice`]); leaving, it goes back to the editor on that build and
/// its tab `tab` where the editor's PRACTICE opened it, else (Play's build menu's: none) to Play ([`go_back`]).
pub fn open(shell: &mut Shell, game: &str, build: &str, tab: Option<usize>) {
    shell.practice.visit = Visit::new(game, build, tab);
    shell.go(ScreenId::Practice);
}

/// Leave Practice for where its visit came from: the build editor, on the player's build as it is kept now (by its
/// place among the game's files: one gone meanwhile, or a visit from elsewhere, goes to Play) and the tab PRACTICE
/// was pressed on (the user: "returning from practice should return to the same tab"), Back from there going to
/// Play.
fn go_back(shell: &mut Shell) {
    let visit = &shell.practice.visit;
    let at = visit.from_editor.zip(visit.yours.as_ref()).and_then(|(tab, (game, name))| Some((builds::store::list(game).iter().position(|l| l.name == *name)?, tab)));
    match at {
        Some((at, tab)) => crate::screens::builds::open_on_tab(shell, ScreenId::Play, at, tab),
        None => shell.go(ScreenId::Play),
    }
}

/// The game's builds as Practice reads them: as Play lists them (`play::shelved`), or with the screenshot pass's
/// `tour_files` the builds folder's files; each checked under the ruleset it is made for, so a build that can't be
/// played under it can't be practiced either.
fn listed(shell: &Shell, kit: &builds::Kit) -> Vec<builds::shelf::Shelved> {
    match shell.practice.tour_files {
        true => builds::shelf::load(shell, kit),
        false => crate::screens::play::shelved(shell, kit),
    }
}

/// The builds of `listed` the menu's Dummy's build offers: those that can be played.
fn picks(listed: &[builds::shelf::Shelved]) -> Vec<Pick> {
    listed
        .iter()
        .enumerate()
        .filter_map(|(at, b)| {
            let side = b.side().filter(|_| b.usable())?.clone();
            // (The screenshot pass's own have no file; mounted external saves are read-only.)
            let file = (!b.is_external() && !b.listed.path.as_os_str().is_empty()).then_some(at);
            Some(Pick { build: Build { name: b.name().to_string(), side, stored: b.build.clone() }, file })
        })
        .collect()
}

/// Practice: no page of its own, its session's battle filling the window. Shown, it starts a session of its own on
/// the visit ([`Practice::start_own`]); EXIT or Back goes back to the editor ([`go_back`]).
#[derive(Default)]
pub struct Practice {
    /// The music picker keeps its row identities through asynchronous ROM loads.
    music_choices: Vec<crate::music::Music>,
    favorite_choices: Vec<(String, String)>,
    /// `SAITO_PRACTICE` was answered.
    started: bool,
    /// Builds' editor is being opened from the menu (its EDIT), whose Back comes back: leaving for it
    /// goes on with the visit.
    away: bool,
}

impl Practice {
    /// A session of Practice's own, as the visit has it: the player's build the visit's (PLAY's chosen one; with
    /// none, the one Play remembers, else the first that can be played), the dummy's the visit's (at first the
    /// player's own), the place, the music and the menu's choices the visit's (at first Random, Random, the
    /// game's own, every option normal), the menu open as the battle starts. The Dummy's build row offers the
    /// game's builds that can be played. Err: why it can't start (no build, or the player's can't be played).
    fn start_own(&mut self, shell: &mut Shell) -> Result<(), UserError> {
        let Some(kit) = builds::kit(shell) else { return Err(UserError::Other) };
        let game = kit.game.clone();
        let listed = listed(shell, &kit);
        let named = |name: &str| listed.iter().position(|b| b.name() == name);
        let yours = shell.practice.visit.build(&game, 0).map(str::to_string).or_else(|| crate::screens::play::remembered(shell, &game));
        let yours = yours.and_then(|name| named(&name)).or_else(|| listed.iter().position(|b| b.usable())).ok_or(UserError::NoBuild)?;
        let entry = &listed[yours];
        if !entry.usable() {
            let reason = words::summary(shell, &kit, &entry.problems);
            return Err(UserError::BuildUnusable { reason: reason.filter(|r| !r.is_empty()) });
        }
        let picks = picks(&listed);
        let at = |name: &str| picks.iter().position(|p| p.build.name == name);
        let you = at(entry.name()).ok_or(UserError::Other)?;
        let dummys = shell.practice.visit.build(&game, 1).and_then(at).unwrap_or(you);
        let places = shell
            .games
            .ready(&game)
            .map(|r| Places::available(r.content(), &game, &r.loaded.game.others))
            .unwrap_or_else(|| Places::of(kit.content(), &game));
        let round = places.round(shell.practice.visit.place(&game, &places));
        let (you_build, dummy_build) = (picks[you].build.clone(), picks[dummys].build.clone());
        let caps = saito_match::capabilities::for_game(&game);
        let allow_ds = entry.made_for().is_some_and(|m| m.pick.ruleset.allow_ds);
        let foldrbak_once = caps.foldrbak_once_toggle && entry.made_for().is_some_and(|m| m.pick.ruleset.foldrbak_once);
        let pa_limit = if caps.pa_limit_toggle {
            entry.made_for().map_or(saito_battle::setup::PaLimit::Default, |m| m.pick.ruleset.pa_limit)
        } else {
            saito_battle::setup::PaLimit::Default
        };
        let ds_shout_enabled = caps.ds_shout_toggle && shell.practice.visit.menu.ds_rules.unwrap_or(allow_ds);
        let elcpuls2_lc = caps.elcpuls2_lc_toggle && shell.practice.visit.menu.elcpuls2_lc;
        let sun_enabled = !shell.practice.visit.menu.indoor;
        let ds_shout_max_only = ds_shout_enabled && shell.practice.visit.menu.ds_shout_max_only;
        let ds_sea_step_cry = shell.practice.visit.menu.ds_sea_step_cry;
        let real_op_auto_charge = caps.real_op_auto_charge_toggle && shell.practice.visit.menu.real_op_auto_charge;
        let tournament_intro = shell.practice.visit.menu.tournament_intro;
        let start = Start {
            opponent: kept_opponent(shell, &game),
            level: kept_level(shell),
            options: kept_options(shell),
            round,
            seed: if shell.still { 7 } else { clock_seed() },
            builds: picks,
            dummys,
            menu: true,
            elcpuls2_lc,
            sun_enabled,
            ds_shout_enabled,
            ds_shout_max_only,
            ds_sea_step_cry,
            real_op_auto_charge,
            foldrbak_once,
            pa_limit,
            tournament_intro,
            ..Start::new(&game, you_build, dummy_build)
        };
        self::start(shell, start)
    }

    /// EDIT, under the Dummy's build: that build in Builds' editor (by its place among the game's files), whose Back
    /// comes back here, the visit going on: the session starts again on its choices, the dummy's build as the
    /// edit left it, the menu open. A build with no file (the screenshot pass's own) is refused.
    fn edit_dummys(&mut self, shell: &mut Shell) {
        let file = shell.practice.session.as_ref().filter(|s| s.from.is_none()).and_then(|s| s.builds.get(s.dummys)).and_then(|p| p.file);
        let Some(at) = file else { return shell.sound.play(Cue::Refused) };
        shell.sound.play(Cue::Pick);
        self.away = true;
        crate::screens::builds::open(shell, ScreenId::Practice, at);
    }

    /// Enter, a click or a tap on the menu's option at row `index` (on side `side` of a row of two columns): the
    /// Dummy's build, Arena, Background and Music open their lists (Arena's and Background's grids of their
    /// pictures), EDIT opens the editor, another steps on by one.
    fn open_option(&mut self, shell: &mut Shell, index: i32, side: usize) {
        let Some(session) = shell.practice.session.as_ref() else { return };
        let option = (index as usize).checked_sub(session.added).and_then(|at| session.rows.get(at)).copied().filter(|_| side == 0);
        match option {
            Some(PracticeOption::DummysBuild) => {
                let names = session.builds.iter().map(|p| p.build.name.clone()).collect();
                let at = session.dummys;
                shell.pick("menu.rows.option", index, names, at);
            }
            Some(PracticeOption::EditDummy) => self.edit_dummys(shell),
            Some(PracticeOption::Arena) => {
                let filtered = session.places.filtered_arenas(session.arena_weight_filter);
                let random = shell.ui().global::<PracticeView>().get_random().to_string();
                let names: Vec<String> = std::iter::once(random)
                    .chain(filtered.iter().filter_map(|&idx| session.place_labels[ARENA].get(idx).cloned()))
                    .collect();
                let at = session.place[ARENA]
                    .checked_sub(1)
                    .and_then(|idx| filtered.iter().position(|&f| f == idx))
                    .map_or(0, |pos| pos + 1);
                let game = session.game.clone();
                let pictures = shell.practice.thumbs.open_arenas(&game, &filtered);
                shell.pick_grid("menu.rows.option", index, names, at, ModelRc::from(pictures));
            }
            Some(PracticeOption::Background) => {
                let (game, labels, at) = (session.game.clone(), session.place_labels[BACKGROUND].clone(), session.place[BACKGROUND]);
                open_places(shell, "menu.rows.option", index, &game, BACKGROUND, &labels, at);
            }
            Some(PracticeOption::PanelStyle) => {
                let names = session.panel_styles.iter().map(|s| s.name.clone()).collect();
                let pictures: Vec<_> = session.panel_styles.iter().map(|s| s.picture.clone()).collect();
                shell.pick_grid("menu.rows.option", index, names, session.panel_style, ModelRc::new(VecModel::from(pictures)));
            }
            Some(PracticeOption::Music) => self.music_choices = crate::music::open(shell, "menu.rows.option", index),
            Some(PracticeOption::FavoriteCombo) => {
                let random = shell.ui().global::<PracticeView>().get_favorite_combo_random().to_string();
                self.favorite_choices = crate::music::open_favorites(shell, "menu.rows.option", index, random);
            }
            Some(PracticeOption::CsProbFix) => open_cs_prob_dialog(shell),
            Some(PracticeOption::TournamentIntroColor) => crate::screens::settings::open_tournament_color_dialog(shell),
            Some(PracticeOption::ModernPreset) => {
                let presets = saito_frontend::modern::presets_for_game(&session.game);
                if !presets.is_empty() {
                    let cur = session.modern_preset.map(|p| p.id).or_else(|| shell.settings.modern_preset_for(&session.game).map(|p| p.id));
                    let chosen = cur.and_then(|id| presets.iter().position(|p| p.id == id)).unwrap_or(0);
                    let options: Vec<String> = presets.iter().map(|p| crate::modern::preset_label(shell, p)).collect();
                    shell.pick("menu.rows.option", index, options, chosen);
                }
            }
            Some(PracticeOption::ChipStart) => {
                let labels = session.catalog_deck.picker_labels(session.chip_category);
                if !labels.is_empty() {
                    let at = session.chip_start % labels.len();
                    shell.pick("menu.rows.option", index, labels, at);
                }
            }
            _ => self.change_option(shell, index, side, Change::By(1)),
        }
    }

    /// Change the menu's option at row `index` (`change`: stepped, around from its last value to its first, or
    /// chosen from its list), a row of two columns' on side `side` (0 the player's, 1 the dummy's): it changes at
    /// once.
    fn change_option(&mut self, shell: &mut Shell, index: i32, side: usize, change: Change) {
        let Some(mut session) = shell.practice.session.take() else { return };
        // (The dummy's column is a row of two columns' alone.)
        let option = (index as usize).checked_sub(session.added).and_then(|at| session.rows.get(at)).copied().filter(|o| side == 0 || paired(*o));
        if option == Some(PracticeOption::PanelStyle) {
            let count = session.panel_styles.len();
            session.panel_style = match change {
                Change::By(by) => (session.panel_style as i32 + by).rem_euclid(count as i32) as usize,
                Change::To(at) => at.min(count - 1),
            };
            if session.from.is_none() {
                shell.practice.visit.panel_style = Some((session.game.clone(), session.panel_style));
            }
            if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
                b.stage.player.renderer().set_panel_style(session.panel_styles[session.panel_style].id);
            }
            tell_rows(shell, &session, &[PracticeOption::PanelStyle]);
            shell.practice.session = Some(session);
            return;
        }
        // Favorite combo (`S-146`): apply a favorited track + its bound background combo directly.
        if option == Some(PracticeOption::FavoriteCombo) {
            let picked = match change {
                Change::To(0) | Change::By(_) => {
                    let _ = std::mem::take(&mut self.favorite_choices);
                    let draw_pool = crate::music::available_draw_favorites(
                        &shell.games,
                        &shell.settings.favorite_music,
                        &shell.settings.favorite_pool,
                    );
                    if draw_pool.is_empty() {
                        None
                    } else {
                        let keys: Vec<String> = draw_pool.iter().map(|(g, s)| crate::music::track_key(g, s)).collect();
                        let seed = clock_seed() ^ crate::music::next_practice_fav_seed();
                        let idx = crate::music::draw_favorite_index(crate::settings::FavoriteBgmMode::Random, &keys, seed, 0, None);
                        Some((true, draw_pool[idx].clone()))
                    }
                }
                Change::To(at) => {
                    let favs = std::mem::take(&mut self.favorite_choices);
                    favs.get(at - 1).cloned().map(|item| (false, item))
                }
            };
            if let Some((is_random, (g, s))) = picked {
                    let key = crate::music::track_key(&g, &s);
                    let bound = shell.settings.bound_background(&key).map(str::to_string);
                    if let Some(ready) = shell.games.ready(&session.game) {
                        let target_bg = match bound.as_deref() {
                            Some(canonical) => crate::screens::play::stage::list_index_for_round_bg(
                                ready.content(),
                                &session.game,
                                &session.places.backgrounds,
                                &crate::screens::play::stage::RoundBg::Named(canonical.to_string()),
                            ),
                            None if is_random => 0,
                            None => session.place[BACKGROUND],
                        };
                        if target_bg != session.place[BACKGROUND] {
                            session.place[BACKGROUND] = target_bg;
                            if session.from.is_none() {
                                shell.practice.visit.set_place(&session.game, session.place);
                            }
                            redraw_on_background(shell, &mut session);
                        }
                    }
                    shell.set_battle_music(&crate::music::Music::Theme { game: g.clone(), song: s.clone() });
                    crate::music::retheme(shell, clock_seed());
                    session.music = crate::music::shown(shell);
                    let track = crate::music::track_full_name(&g, &s);
                    session.favorite_combo = match bound.as_deref().and_then(|c| c.split_once(':')) {
                        Some((bg_g, bg_n)) => format!("{track} · {}", crate::backgrounds::name(bg_g, bg_n)),
                        None => track,
                    };
                    tell_rows(shell, &session, &[PracticeOption::Background, PracticeOption::Music, PracticeOption::FavoriteCombo]);
            }
            shell.practice.session = Some(session);
            return;
        }
        // Music: the player's one pick, and the battle's music switched to it at once (the user: "also you should
        // be able to change the bgm in the practice menu").
        if option == Some(PracticeOption::Music) {
            match change {
                Change::By(by) => crate::music::step(shell, by),
                Change::To(at) => {
                    if let Some(music) = self.music_choices.get(at) {
                        shell.set_battle_music(music);
                    }
                }
            }
            crate::music::retheme(shell, clock_seed());
            session.music = crate::music::shown(shell);
            tell_rows(shell, &session, &[PracticeOption::Music]);
            shell.practice.session = Some(session);
            return;
        }
        if option == Some(PracticeOption::ModernPreset) {
            let presets = saito_frontend::modern::presets_for_game(&session.game);
            if !presets.is_empty() {
                let cur = session.modern_preset.map(|p| p.id).or_else(|| shell.settings.modern_preset_for(&session.game).map(|p| p.id));
                let at = cur.and_then(|id| presets.iter().position(|p| p.id == id)).unwrap_or(0);
                let picked = match change {
                    Change::By(by) => (at as i32 + by).rem_euclid(presets.len() as i32) as usize,
                    Change::To(idx) => idx.min(presets.len() - 1),
                };
                let chosen = presets[picked];
                shell.settings.set_modern_preset_for(&session.game, chosen.id);
                shell.save_settings();
                session.modern_preset = Some(chosen);
                session.modern_preset_label = crate::modern::preset_label(shell, chosen);
                shell.set_battle_modern_preset(Some(chosen));
                tell_rows(shell, &session, &[PracticeOption::ModernPreset]);
            }
            shell.practice.session = Some(session);
            return;
        }
        if option == Some(PracticeOption::ChipStart) {
            let len = session.catalog_deck.chips_for(session.chip_category).len();
            if len > 0 {
                let cur = session.chip_start % len;
                let picked = match change {
                    Change::By(by) => (cur as i32 + by).rem_euclid(len as i32) as usize,
                    Change::To(idx) => idx.min(len - 1),
                };
                session.chip_start = picked;
                if session.from.is_none() {
                    shell.practice.visit.menu.chip_start = picked;
                }
                apply_chip_catalog(shell, &mut session);
                tell_rows(shell, &session, &[PracticeOption::ChipStart]);
            }
            shell.practice.session = Some(session);
            return;
        }
        // The Input delay: netplay's, saved, and the battle's player taking it at once (Play's lobby shows it too),
        // stepped within its range, not round it.
        if option == Some(PracticeOption::InputDelay) {
            let next = match change {
                Change::By(by) => (shell.settings.input_delay as i32 + by).clamp(0, MAX_INPUT_DELAY as i32) as u32,
                Change::To(at) => (at as u32).min(MAX_INPUT_DELAY),
            };
            if next != shell.settings.input_delay || shell.settings.auto_input_delay {
                shell.settings.auto_input_delay = false;
                shell.settings.input_delay = next;
                shell.save_settings();
                if let Some(b) = &mut shell.battle {
                    b.stage.player.set_input_delay(next);
                }
                let ui = shell.ui();
                let view = ui.global::<saito_ui::PlayView>();
                view.set_auto_input_delay(false);
                view.set_input_delay(next as i32);
            }
            tell_rows(shell, &session, &[PracticeOption::InputDelay]);
            shell.practice.session = Some(session);
            return;
        }
        // The Dummy's build: one of the session's builds, kept for the visit, and the set started again with the
        // dummy on it, as for an arena.
        if option == Some(PracticeOption::DummysBuild) && !session.builds.is_empty() {
            let count = session.builds.len();
            let next = match change {
                Change::By(by) => (session.dummys as i32 + by).rem_euclid(count as i32) as usize,
                Change::To(at) => at.min(count - 1),
            };
            if next != session.dummys {
                session.dummys = next;
                let build = session.builds[next].build.clone();
                // (A session another screen started keeps its choices for its wait, not the visit's.)
                if session.from.is_none() {
                    shell.practice.visit.dummys_build = Some((session.game.clone(), build.name.clone()));
                }
                session.custom_builds[1] = build.clone();
                if session.random_battle.is_none() {
                    restart_set(shell, &mut session);
                }
                shell.ui().global::<PracticeView>().set_session_dummys(build.name.as_str().into());
            }
            tell_rows(shell, &session, &[PracticeOption::DummysBuild]);
            shell.practice.session = Some(session);
            return;
        }
        let count = |o: PracticeOption, session: &Session| {
            values(o, &session.places, session.emotions.len(), saito_match::abd_mode::available(&session.game).len(), actions_for(&session.game).len(), session.catalog_deck.category_count())
        };
        if let Some(option) = option.filter(|o| count(*o, &session) > 0) {
            let next = if option == PracticeOption::Arena {
                let filtered = session.places.filtered_arenas(session.arena_weight_filter);
                let fcount = 1 + filtered.len();
                let cur = session.place[ARENA]
                    .checked_sub(1)
                    .and_then(|idx| filtered.iter().position(|&f| f == idx))
                    .map_or(0, |pos| pos + 1);
                let picked = match change {
                    Change::By(by) => (cur as i32 + by).rem_euclid(fcount as i32) as usize,
                    Change::To(at) => at.min(fcount - 1),
                };
                if picked == 0 { 0 } else { filtered[picked - 1] + 1 }
            } else {
                match change {
                    Change::By(by) => {
                        let current = if option == PracticeOption::ModernMode {
                            session.modern_preset.is_some() as usize
                        } else {
                            value(option, session.opponent, session.level, session.options, session.all_chips, session.chip_category, session.chip_advance, session.random_battle, session.abd_mode, session.abd_chip_cap, session.elcpuls2_lc, session.sun_enabled, session.ds_shout_enabled, session.ds_shout_max_only, session.ds_sea_step_cry, session.real_op_auto_charge, session.tournament_intro, session.inputs, session.place, session.arena_weight_filter, &session.emotions, actions_for(&session.game))[side]
                        };
                        (current as i32 + by).rem_euclid(count(option, &session) as i32) as usize
                    }
                    Change::To(at) => at.min(count(option, &session) - 1),
                }
            };
            // (A session another screen started keeps its choices for its wait alone, not for the visit.)
            let keep = session.from.is_none();
            match option {
                PracticeOption::WeightClass => {
                    session.arena_weight_filter = next as u8;
                    if keep {
                        shell.practice.visit.menu.arena_weight_filter = session.arena_weight_filter;
                    }
                    let filtered = session.places.filtered_arenas(session.arena_weight_filter);
                    if let Some(idx) = session.place[ARENA].checked_sub(1)
                        && !filtered.contains(&idx)
                    {
                        session.place[ARENA] = 0;
                        if keep {
                            shell.practice.visit.set_place(&session.game, session.place);
                        }
                    }
                    restart_set(shell, &mut session);
                    tell_rows(shell, &session, &[PracticeOption::WeightClass, PracticeOption::Arena]);
                }
                // Arena: the set again from its start on the new arena, as RESTART starts it, the menu staying open.
                // Background: the battle drawn on it from now, nothing else changing.
                PracticeOption::Arena | PracticeOption::Background => {
                    let part = if option == PracticeOption::Arena { ARENA } else { BACKGROUND };
                    session.place[part] = next;
                    if keep {
                        shell.practice.visit.set_place(&session.game, session.place);
                    }
                    if part == ARENA {
                        restart_set(shell, &mut session);
                    } else {
                        redraw_on_background(shell, &mut session);
                    }
                }
                PracticeOption::Action => {
                    let in_fight = actions_for(&session.game)[next];
                    session.opponent = dummy(in_fight);
                    if keep {
                        shell.practice.visit.menu.action = Some(in_fight);
                    }
                }
                PracticeOption::Level => {
                    session.level = next;
                    if keep {
                        shell.practice.visit.menu.level = Some(next);
                    }
                }
                PracticeOption::Hp => {
                    let mode = HpMode::from_index(next);
                    session.options.hp_mode[side] = mode;
                    if keep {
                        shell.practice.visit.menu.hp_mode[side] = mode;
                    }
                }
                PracticeOption::Emotion => {
                    let held = next.checked_sub(1).and_then(|at| session.emotions.get(at)).map(|(e, _)| *e);
                    session.options.emotions[side] = held;
                    if keep {
                        let content = shell.games.ready(&session.game).map(|r| r.content().clone());
                        shell.practice.visit.menu.emotions[side] = held.zip(content).map(|(e, c)| c.rules().emotion.name(e).to_string());
                    }
                }
                PracticeOption::CustomGauge => {
                    session.options.full_gauge = next == 1;
                    if keep {
                        shell.practice.visit.menu.full_gauge = next == 1;
                    }
                }
                PracticeOption::ChipDraw => {
                    let next_draw = if next == 1 { ChipDraw::FolderOrder } else { ChipDraw::Shuffled };
                    if next_draw != session.options.chip_draw {
                        session.options.chip_draw = next_draw;
                        if keep {
                            shell.practice.visit.menu.folder_order = next == 1;
                        }
                        restart_set(shell, &mut session);
                    }
                }
                PracticeOption::AllChips => {
                    let on = next == 1 && !session.catalog_deck.all.is_empty();
                    if on != session.all_chips {
                        session.all_chips = on;
                        if keep {
                            shell.practice.visit.menu.all_chips = on;
                        }
                        apply_chip_catalog(shell, &mut session);
                    }
                }
                PracticeOption::ChipCategory => {
                    let cat = next.min(session.catalog_deck.sections.len());
                    if cat != session.chip_category {
                        session.chip_category = cat;
                        session.chip_start = 0;
                        if keep {
                            shell.practice.visit.menu.chip_category = cat;
                            shell.practice.visit.menu.chip_start = 0;
                        }
                        apply_chip_catalog(shell, &mut session);
                        tell_rows(shell, &session, &[PracticeOption::ChipStart]);
                    }
                }
                PracticeOption::ChipAdvance => {
                    let adv = if next == 1 { CatalogAdvance::Keep } else { CatalogAdvance::Sequential };
                    if adv != session.chip_advance {
                        session.chip_advance = adv;
                        if keep {
                            shell.practice.visit.menu.chip_advance = adv;
                        }
                        apply_chip_catalog(shell, &mut session);
                    }
                }
                PracticeOption::RandomBattle => {
                    let rank = saito_match::RandomRank::from_u8(next as u8);
                    session.random_battle = rank;
                    if keep {
                        shell.practice.visit.menu.random_battle = rank;
                    }
                    if rank.is_some() {
                        session.seed = if shell.still { session.seed.wrapping_add(1) } else { clock_seed() };
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::AbdMode => {
                    let mode = match change {
                        Change::By(by) => session.abd_mode.step_for(&session.game, by),
                        Change::To(at) => saito_match::AbdMode::from_u8(at as u8)
                            .filter(|m| m.allowed_for(&session.game))
                            .unwrap_or_else(|| saito_match::AbdMode::default_for(&session.game)),
                    };
                    session.abd_mode = mode;
                    if keep {
                        shell.practice.visit.menu.abd_mode = Some(mode);
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::AbdCap => {
                    let cap = (next > 0).then_some(next as u8).filter(|&c| saito_match::abd_mode::chip_cap_allowed(&session.game, Some(c)));
                    session.abd_chip_cap = cap;
                    if keep {
                        shell.practice.visit.menu.abd_chip_cap = cap;
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::Elcpuls2Lc => {
                    let lc = next == 1;
                    session.elcpuls2_lc = lc;
                    if keep {
                        shell.practice.visit.menu.elcpuls2_lc = lc;
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::Sunlight => {
                    let sun = next == 0;
                    session.sun_enabled = sun;
                    if keep {
                        shell.practice.visit.menu.indoor = !sun;
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::DsRules => {
                    let enabled = next == 1;
                    session.ds_shout_enabled = enabled;
                    if keep {
                        shell.practice.visit.menu.ds_rules = Some(enabled);
                    }
                    lay_out_rows(shell, &mut session);
                    restart_set(shell, &mut session);
                }
                PracticeOption::DsShoutMode => {
                    let max_only = next == 1;
                    session.ds_shout_max_only = max_only;
                    if keep {
                        shell.practice.visit.menu.ds_shout_max_only = max_only;
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::SeaStepCry => {
                    let on = next == 1;
                    session.ds_sea_step_cry = on;
                    if keep {
                        shell.practice.visit.menu.ds_sea_step_cry = on;
                    }
                }
                PracticeOption::RealOpAutoCharge => {
                    let on = next == 1;
                    session.real_op_auto_charge = on;
                    if keep {
                        shell.practice.visit.menu.real_op_auto_charge = on;
                    }
                    apply_real_op_auto_charge(shell, &mut session);
                }
                PracticeOption::TournamentIntro => {
                    let mode = saito_battle::setup::TournamentIntroMode::from_u8(next as u8).unwrap_or_default();
                    session.tournament_intro = mode;
                    if keep {
                        shell.practice.visit.menu.tournament_intro = mode;
                    }
                    restart_set(shell, &mut session);
                }
                PracticeOption::ModernMode => {
                    let enabled = next == 1;
                    if keep {
                        shell.settings.modern_enabled = enabled;
                        shell.save_settings();
                    }
                    session.modern_preset = enabled
                        .then(|| shell.settings.modern_preset_for(&session.game))
                        .flatten();
                    session.modern_preset_label = shell
                        .settings
                        .modern_preset_for(&session.game)
                        .map(|p| crate::modern::preset_label(shell, p))
                        .unwrap_or_default();
                    shell.set_battle_modern_preset(session.modern_preset);
                }
                PracticeOption::InputDisplay => {
                    shell.practice.visit.menu.inputs = next == 1;
                    // (What each side holds is told from the next frame.)
                    session.inputs = next == 1;
                    session.held = [0; 2];
                    let ui = shell.ui();
                    let view = ui.global::<PracticeView>();
                    view.set_inputs(next == 1);
                    view.set_held_yours(0);
                    view.set_held_dummys(0);
                }
                // (Above.)
                PracticeOption::Music | PracticeOption::DummysBuild | PracticeOption::ModernPreset | PracticeOption::ChipStart | PracticeOption::InputDelay | PracticeOption::PanelStyle => {}
                PracticeOption::Added | PracticeOption::Dummy | PracticeOption::Stage | PracticeOption::Options | PracticeOption::Columns | PracticeOption::EditDummy | PracticeOption::CsProbFix | PracticeOption::FavoriteCombo | PracticeOption::TournamentIntroColor => {}
            }
            // (At once, on the battle as it stands behind the menu, the dummy's AI with it.)
            if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
                b.stage.player.set_opponent(session.opponent);
                b.stage.player.set_training(session.options);
                b.stage.player.set_ds_sea_step_cry(session.ds_sea_step_cry);
                #[cfg(feature = "ai")]
                if let Some(live) = b.stage.player.live_mut() {
                    ai::replug(live, &mut session, &mut shell.practice.weights);
                }
            }
            // (The row's own value: its stepper slides to it. Then the rows its Action has under it.)
            tell_rows(shell, &session, &[option]);
            lay_out_rows(shell, &mut session);
        }
        shell.practice.session = Some(session);
    }
}

impl Screen for Practice {
    fn show(&mut self, shell: &mut Shell) {
        // (While the game loads its bar is up, and the screen is shown again once it is ready.)
        if shell.ready().is_none() {
            return;
        }
        // (Shown again with its session on: the language changed under it, say.)
        if running(shell) {
            return;
        }
        // Come from elsewhere than the editor's PRACTICE (the screenshot pass), a visit starts on the defaults; back from
        // the editor, the visit goes on.
        shell.practice.visit.arrive();
        if let Err(error) = self.start_own(shell) {
            go_back(shell);
            shell.fail(error);
        }
    }

    fn hide(&mut self, shell: &mut Shell) {
        // (Its own session ends with it: back to the editor, or off to the menu's EDIT's.)
        if shell.practice.session.as_ref().is_some_and(|s| s.from.is_none()) {
            end(shell);
        }
        // (Leaving for another screen than the editor the menu's EDIT opens ends the visit.)
        if !std::mem::take(&mut self.away) {
            shell.practice.visit.leave();
        }
    }

    /// Back (before the battle has the keys: in the battle Esc opens the menu) goes back to the editor
    /// ([`go_back`]).
    fn back(&mut self, shell: &mut Shell) -> bool {
        go_back(shell);
        true
    }

    fn activate(&mut self, shell: &mut Shell, id: &str, index: i32) {
        match id {
            "menu.resume" | "menu.restart" | "menu.exit" => match menu_button(id) {
                Some(MenuButton::Resume) => shell.close_menu(),
                Some(MenuButton::Restart) => {
                    shell.close_menu();
                    restart(shell);
                }
                // (A session another screen started has its EXIT, if it gave one: that screen hears it.)
                Some(MenuButton::Exit) => match &shell.practice.session {
                    Some(Session { from: None, .. }) => go_back(shell),
                    Some(Session { from: Some((to, tag)), exit: true, .. }) => {
                        let (to, tag) = (*to, *tag);
                        shell.tell(to, tag, EXIT);
                    }
                    _ => {}
                },
                _ => {}
            },
            "menu.rows.rotate" => {
                shell.toggle_battle_orientation();
                shell.close_menu();
            }
            "menu.rows.option" | "menu.rows.dummys" => self.open_option(shell, index, side_of(id)),
            "cs-prob.none" => set_cs_prob_fix(shell, saito_match::CsProbFix::NONE),
            "cs-prob.recommended" => {
                if let Some(game) = shell.practice.session.as_ref().map(|s| s.game.clone()) {
                    set_cs_prob_fix(shell, saito_match::CsProbFix::recommended(&game));
                }
            }
            "cs-prob.all" => {
                if let Some(game) = shell.practice.session.as_ref().map(|s| s.game.clone()) {
                    set_cs_prob_fix(shell, saito_match::CsProbFix::all(&game));
                }
            }
            "cs-prob.list.item" => toggle_cs_prob_item(shell, index),
            "cs-prob.close" => {
                close_cs_prob_dialog(shell);
            }
            // A row another screen added: it is told which.
            "menu.rows.added" => {
                if let Some(Session { from: Some((to, tag)), .. }) = &shell.practice.session {
                    let (to, tag) = (*to, *tag);
                    shell.tell(to, tag, index.max(0) as usize);
                }
            }
            _ => {}
        }
    }

    fn step(&mut self, shell: &mut Shell, id: &str, index: i32, by: i32) {
        if matches!(id, "menu.rows.option" | "menu.rows.dummys") {
            self.change_option(shell, index, side_of(id), Change::By(by));
        }
    }

    fn choose(&mut self, shell: &mut Shell, id: &str, index: i32, choice: i32) {
        if id == "menu.rows.option" {
            self.change_option(shell, index, 0, Change::To(choice.max(0) as usize));
        }
    }

    /// R or F5 in a practice battle: the set again from its start.
    fn key(&mut self, shell: &mut Shell, key: &KeyPress) -> bool {
        matches!(key.code, KeyCode::KeyR | KeyCode::F5) && restart(shell)
    }

    /// The pad's north button: as R.
    fn action(&mut self, shell: &mut Shell, action: Action) -> bool {
        action == Action::Alternate && restart(shell)
    }

    fn button(&mut self, shell: &mut Shell, button: saito_gamepad::Button) -> bool {
        button == saito_gamepad::Button::North && restart(shell)
    }

    /// A dialog asked while a session another screen started was on is that screen's: it hears the answer.
    fn answered(&mut self, shell: &mut Shell, tag: &str, choice: usize) {
        if let Some(Session { from: Some((to, _)), .. }) = &shell.practice.session {
            let to = *to;
            shell.tell(to, tag, choice);
        }
    }

    fn battle(&mut self, shell: &mut Shell, event: BattleEvent) {
        match event {
            // Under the practice menu the battle is held, wherever the menu opens, and looks as the game's own
            // pause does: its music goes on and its scenery moves, no PAUSED banner (`battle/hold.rs`; the user:
            // "pause during custom screen vs not custom screen is so janky now"). A session of Practice's own opens
            // with the menu over it (the user: "when practice mode starts you should also bring up the menu
            // immediately"), before its first tick, as Esc there would: the battle steps through its opening under
            // it and is held as its custom screen begins, nothing of it changing until RESUME ("pause at start
            // doesn't seem to stop custom hp drain").
            BattleEvent::Started => {
                if let Some(s) = shell.practice.session.as_mut() {
                    let sea_cry = s.ds_sea_step_cry;
                    let open_menu = std::mem::take(&mut s.menu_at_start);
                    if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) {
                        b.stage.player.set_ds_sea_step_cry(sea_cry);
                    }
                    if open_menu {
                        shell.open_menu();
                    }
                }
            }
            BattleEvent::Watching(_) | BattleEvent::WatchingWasm(..) => {}
            // Practice has no end: a battle that ends is followed by another, a single battle of its own on a seed
            // of its own (its folders shuffled anew, a Random arena or background picked anew; the screenshot
            // pass's the next seed on, so it is the same each time).
            BattleEvent::Finished(_) => match shell.practice.session.take() {
                Some(mut session) => {
                    session.seed = if shell.still { session.seed.wrapping_add(1) } else { clock_seed() };
                    restart_set(shell, &mut session);
                    shell.practice.session = Some(session);
                }
                None => {
                    if let Some(b) = shell.battle.as_mut() {
                        b.restart();
                    }
                }
            },
            BattleEvent::Stopped(reason) => {
                end(shell);
                // (Practice has nothing to show without its battle: back where it came from.)
                if shell.screen() == ScreenId::Practice {
                    go_back(shell);
                }
                if let Some(error) = UserError::of_stop(reason) {
                    shell.fail(error);
                }
            }
        }
    }

    fn frame(&mut self, shell: &mut Shell, _now: Instant, _shown: bool) {
        // `SAITO_PRACTICE=<game>`: straight into a practice battle of it, once it is ready. (Asked until it is
        // answered, and not at all without the variable: this runs every frame.)
        if !self.started {
            match std::env::var("SAITO_PRACTICE") {
                Ok(game) if shell.game() != Some(game.as_str()) => shell.select_game(&game),
                Ok(_) if shell.ready().is_some() => {
                    self.started = true;
                    shell.go(ScreenId::Practice);
                    let options = kept_options(shell);
                    start_development_battle(shell, clock_seed(), options);
                }
                Ok(_) => {}
                Err(_) => self.started = true,
            }
        }
        // The session on: gone with its battle, however that went (another battle started in its place); and
        // one shown in another screen's `Picture` lasts while that screen is shown.
        let live = ours(shell) || shell.loading_of(ScreenId::Practice);
        let left = shell.practice.session.as_ref().is_some_and(|s| !s.full && s.from.is_some_and(|(from, _)| from != shell.screen()));
        if shell.practice.session.is_some() && (!live || left) {
            // (A battle of another's is left alone: `end` ends a practice session's.)
            end(shell);
        }
        // The background list can be ready before other games' sound banks. Refresh
        // the round music once those arrive, including loads during the versus cards.
        if ours(shell)
            && let Some(session) = &mut shell.practice.session
            && session.music_revision != shell.games.music_revision
        {
            session.music_revision = shell.games.music_revision;
            let seed = session.seed;
            let should_retheme = match shell.practice.visit.music {
                crate::music::Music::Background | crate::music::Music::Arranged => true,
                crate::music::Music::Favorites => {
                    let draw_keys: Vec<String> = crate::music::available_draw_favorites(
                        &shell.games,
                        &shell.settings.favorite_music,
                        &shell.settings.favorite_pool,
                    )
                    .into_iter()
                    .map(|(g, s)| crate::music::track_key(&g, &s))
                    .collect();
                    if draw_keys != session.favorite_draw_keys {
                        session.favorite_draw_keys = draw_keys;
                        true
                    } else {
                        false
                    }
                }
                _ => false,
            };
            if should_retheme {
                // Reuse the initial draw when an unrelated sound bank finishes loading.
                crate::music::retheme(shell, seed);
            }
        }
        // With its Action "a second pad", the second pad used is the dummy's (none of the player's or the menus'):
        // what it holds is the dummy's buttons this frame, none while the battle hasn't the keys.
        let apart = shell.practice.session.as_ref().is_some_and(|s| s.opponent.in_fight == InFight::SecondPad);
        shell.pad.apart = apart;
        let held = shell.pad.second(&shell.bindings);
        if let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice && (apart || b.stage.player.live().is_some_and(|l| l.opponent().in_fight == InFight::SecondPad))) {
            let playing = b.playing();
            let mask = b.stage.player.battle().button_mask();
            if let Some(live) = b.stage.player.live_mut() {
                live.set_second_pad(held.map(|h| if playing { h & mask } else { 0 }));
            }
        }
        // Its menu opens on RESUME, every time (the user: "when opening the pause menu in training, focus should
        // always default to the resume button").
        let open = shell.battle.as_ref().is_some_and(|b| b.owner == ScreenId::Practice && b.menu_open());
        let live_cursor = open
            .then(|| shell.battle.as_ref().and_then(|b| b.stage.player.chip_catalog()).map(|c| c.cursor))
            .flatten();
        let mut cursor_synced = false;
        if let Some(session) = &mut shell.practice.session
            && session.menu_open != open
        {
            session.menu_open = open;
            if open {
                if let Some(cur) = live_cursor {
                    session.chip_start = cur;
                    if session.from.is_none() {
                        shell.practice.visit.menu.chip_start = cur;
                    }
                    cursor_synced = true;
                }
                shell.nav.focus("menu.resume", 0);
            }
        }
        // (The input delay as the setting has it now: Play's lobby changes it too, beside a waiting invite.)
        if open && let Some(session) = shell.practice.session.as_ref() {
            if cursor_synced {
                tell_rows(shell, session, &[PracticeOption::InputDelay, PracticeOption::ChipStart]);
            } else {
                tell_rows(shell, session, &[PracticeOption::InputDelay]);
            }
        }
        // A screen other than Practice and Builds ends the visit (except while a waiting practice session is running on it).
        if !shell.practice.session.as_ref().is_some_and(|s| s.from.is_some()) {
            shell.practice.visit.shown(shell.screen());
        }
        // The places' pictures made since the last frame: in the grid open, and the rows of the ones chosen.
        if shell.practice.thumbs.poll()
            && let Some(session) = shell.practice.session.as_ref()
        {
            tell_rows(shell, session, &[PracticeOption::Arena, PracticeOption::Background]);
        }
    }

    /// After the battle's ticks: the dummy's AI (one that stopped taken out; its getting ready shown), the round,
    /// for the line beside MENU on a phone, and with the input display on, the buttons each side holds.
    fn frame_end(&mut self, shell: &mut Shell, _now: Instant) {
        #[cfg(feature = "ai")]
        ai::watch(shell);
        let global_inputs = shell.battle_input_display_active();
        let Some(b) = shell.battle.as_mut().filter(|b| b.owner == ScreenId::Practice) else { return };
        let Some(session) = shell.practice.session.as_mut() else { return };
        if session.round.is_none() && let Some(style) = session.panel_styles.get(session.panel_style) {
            b.stage.player.renderer().set_panel_style(style.id);
        }
        let battle = b.stage.player.battle();
        // (The round's number is counted as the round opens: before its first tick it is the one before.)
        let round = battle.round.round.max(1);
        // (Under the menu the battle takes no button, and the dummy's go nowhere: nothing is shown held.)
        let show_inputs = session.inputs || global_inputs;
        let held = if show_inputs && !b.menu_open() { [0, 1].map(|side| battle.inputs[side].held & battle.button_mask()) } else { [0; 2] };
        let (new_round, pressed) = (session.round != Some(round), session.held != held);
        if !new_round && !pressed {
            return;
        }
        (session.round, session.held) = (Some(round), held);
        let ui = shell.ui();
        let view = ui.global::<PracticeView>();
        if new_round {
            ui.global::<saito_ui::Shell>().set_battle_note(view.invoke_round_note(round as i32));
        }
        if pressed {
            view.set_held_yours(held[0] as i32);
            view.set_held_dummys(held[1] as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row of the menu that steps has its values, each side's in a row of two columns, and each value of the
    /// dummy's choices is kept by a name of its own.
    #[test]
    fn the_menus_rows_have_their_values() {
        let content = saito_match::testing::exe6_content();
        let (opponent, options, places, mut seen) = (Opponent::default(), Options::default(), Places::of(&content, "exe6"), 0);
        let emotions = emotions_of(&content, &Names { content: &content, strings: None });
        let value = |option, opponent, level, options, random_battle, abd_mode, abd_chip_cap, sun_enabled, ds_shout_enabled, ds_shout_max_only, ds_sea_step_cry, inputs, place| {
            value(option, opponent, level, options, false, 0, CatalogAdvance::Sequential, random_battle, abd_mode, abd_chip_cap, false, sun_enabled, ds_shout_enabled, ds_shout_max_only, ds_sea_step_cry, false, saito_battle::setup::TournamentIntroMode::Off, inputs, place, 0, &emotions, &ACTIONS)
        };
        let values = |option, places: &Places| values(option, places, emotions.len(), 3, ACTIONS.len(), 6);
        for option in ROWS {
            if values(option, &places) > 0 {
                let sides = 1 + paired(option) as usize;
                seen += sides;
                let had = value(option, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]);
                assert!(had[..sides].iter().all(|v| *v < values(option, &places)), "{option:?}");
            }
            // (A session another screen starts has the battle's options at their normal values and the places
            // Random: the first.)
            if matches!(option, PracticeOption::WeightClass | PracticeOption::Arena | PracticeOption::Background | PracticeOption::Hp | PracticeOption::Emotion | PracticeOption::CustomGauge | PracticeOption::ChipDraw | PracticeOption::AllChips | PracticeOption::ChipCategory | PracticeOption::ChipAdvance | PracticeOption::RandomBattle | PracticeOption::AbdMode | PracticeOption::AbdCap | PracticeOption::Elcpuls2Lc | PracticeOption::Sunlight | PracticeOption::DsRules | PracticeOption::DsShoutMode | PracticeOption::SeaStepCry | PracticeOption::RealOpAutoCharge | PracticeOption::TournamentIntro) {
                assert_eq!(value(option, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [0, 0], "{option:?}");
            }
        }
        assert_eq!(seen, 31, "Dummy's build, Action, Level, Weight class, Arena, Background, Music, HP and Emotion each side's, Custom gauge, Chip draw, All chips, Chip category, Start chip, Chip queue, Random Battle, Dark Soul AI, ABD Chip Cap, ElcPuls2, Sunlight, Battle rules, Shout Volume, Sea step cry, Auto charge, Tournament Intro, Modern mode, Modern preset, Input display, Input delay");
        assert_eq!(values(PracticeOption::AllChips, &places), 2);
        assert_eq!(values(PracticeOption::ChipCategory, &places), 6);
        assert_eq!(values(PracticeOption::ChipStart, &places), 1);
        assert_eq!(values(PracticeOption::ChipAdvance, &places), 2);
        assert_eq!(values(PracticeOption::ModernMode, &places), 2);
        assert_eq!(values(PracticeOption::ModernPreset, &places), 1);
        // (Normal, then the game's emotions; a held one is its place after Normal, on its side.)
        assert_eq!(values(PracticeOption::Emotion, &places), 1 + emotions.len());
        let angry = Options { emotions: [None, Some(emotions[1].0)], ..options };
        assert_eq!(value(PracticeOption::Emotion, opponent, NORMAL, angry, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [0, 2]);
        assert_eq!(values(PracticeOption::InputDelay, &places), MAX_INPUT_DELAY as usize + 1, "0 to netplay's most");
        #[cfg(feature = "ai")]
        {
            assert_eq!(ACTIONS, [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::Ai, InFight::SecondPad]);
            assert_eq!(value(PracticeOption::Action, dummy(InFight::Ai), NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [3, 0]);
        }
        #[cfg(not(feature = "ai"))]
        assert_eq!(ACTIONS, [InFight::StandsStill, InFight::MovesAround, InFight::AttacksAtRandom, InFight::SecondPad], "no Fights without the AI");
        assert_eq!(value(PracticeOption::Action, dummy(InFight::AttacksAtRandom), NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [2, 0]);
        assert_eq!(value(PracticeOption::Action, dummy(InFight::SecondPad), NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [ACTIONS.len() - 1, 0]);
        assert_eq!(value(PracticeOption::Level, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [1, 0], "Normal at first");
        assert_eq!(value(PracticeOption::Hp, opponent, NORMAL, Options { hp_mode: [HpMode::Normal, HpMode::Refills], ..options }, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [0, 1]);
        assert_eq!(value(PracticeOption::RandomBattle, opponent, NORMAL, options, Some(saito_match::RandomRank::Rank3), saito_match::AbdMode::Original, None, true, false, false, false, false, [0; 2]), [3, 0]);
        assert_eq!(value(PracticeOption::AbdMode, opponent, NORMAL, options, None, saito_match::AbdMode::DoubleTeamDs, None, true, false, false, false, false, [0; 2]), [2, 0]);
        assert_eq!(value(PracticeOption::AbdCap, opponent, NORMAL, options, None, saito_match::AbdMode::Original, Some(5), true, false, false, false, false, [0; 2]), [5, 0]);
        assert_eq!(value(PracticeOption::Sunlight, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, false, false, false, false, false, [0; 2]), [1, 0]);
        assert_eq!(value(PracticeOption::DsRules, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, true, false, false, false, [0; 2]), [1, 0]);
        assert_eq!(value(PracticeOption::DsShoutMode, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, true, true, false, false, [0; 2]), [1, 0]);
        assert_eq!(value(PracticeOption::SeaStepCry, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, true, false, [0; 2]), [1, 0]);
        assert_eq!(values(PracticeOption::Elcpuls2Lc, &places), 2);
        assert_eq!(super::value(PracticeOption::Elcpuls2Lc, opponent, NORMAL, options, false, 0, CatalogAdvance::Sequential, None, saito_match::AbdMode::Original, None, true, true, false, false, false, false, saito_battle::setup::TournamentIntroMode::Off, false, [0; 2], 0, &emotions, &ACTIONS), [1, 0]);
        assert_eq!(values(PracticeOption::RealOpAutoCharge, &places), 2);
        assert_eq!(super::value(PracticeOption::RealOpAutoCharge, opponent, NORMAL, options, false, 0, CatalogAdvance::Sequential, None, saito_match::AbdMode::Original, None, false, true, false, false, false, true, saito_battle::setup::TournamentIntroMode::Off, false, [0; 2], 0, &emotions, &ACTIONS), [1, 0]);
        assert_eq!(values(PracticeOption::TournamentIntro, &places), 3);
        assert_eq!(super::value(PracticeOption::TournamentIntro, opponent, NORMAL, options, false, 0, CatalogAdvance::Sequential, None, saito_match::AbdMode::Original, None, false, true, false, false, false, false, saito_battle::setup::TournamentIntroMode::Auto, false, [0; 2], 0, &emotions, &ACTIONS), [1, 0]);
        assert_eq!(super::value(PracticeOption::TournamentIntro, opponent, NORMAL, options, false, 0, CatalogAdvance::Sequential, None, saito_match::AbdMode::Original, None, false, true, false, false, false, false, saito_battle::setup::TournamentIntroMode::On, false, [0; 2], 0, &emotions, &ACTIONS), [2, 0]);
        assert_eq!(value(PracticeOption::InputDisplay, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, true, [0; 2]), [1, 0]);
        assert_eq!(value(PracticeOption::Background, opponent, NORMAL, options, None, saito_match::AbdMode::Original, None, true, false, false, false, false, [3, 2]), [2, 0]);
        // (The arenas and the backgrounds after Random.)
        assert_eq!(values(PracticeOption::Arena, &places), 1 + places.arenas.len());
        assert_eq!(values(PracticeOption::Background, &places), 1 + saito_match::ids::pool_backgrounds(&content).len(), "every game's");
    }

    /// HP and Emotion are the rows of two columns, the first of OPTIONS under their headings (Columns: YOU and
    /// DUMMY), and no other row is one: practice.slint's are the same two, their dummy's column `menu.rows.dummys`,
    /// which this hears as the dummy's side.
    #[test]
    fn each_sides_settings_are_a_row_of_two_columns() {
        let pairs: Vec<PracticeOption> = ROWS.into_iter().filter(|o| paired(*o)).collect();
        assert_eq!(pairs, [PracticeOption::Hp, PracticeOption::Emotion]);
        let at = ROWS.iter().position(|o| *o == PracticeOption::Columns).unwrap();
        assert_eq!(ROWS[at - 1..at + 3], [PracticeOption::Options, PracticeOption::Columns, PracticeOption::Hp, PracticeOption::Emotion]);
        assert_eq!((side_of("menu.rows.option"), side_of("menu.rows.dummys")), (0, 1));
        let slint = include_str!("../../../saito-ui/ui/screens/practice.slint");
        assert!(slint.contains("property <bool> paired: root.entry.option == PracticeOption.hp || root.entry.option == PracticeOption.emotion;"));
        assert_eq!(slint.matches("nav: root.paired ? \"menu.rows.dummys\" : \"\";").count(), 2, "the dummy's column, and its stepper's arrows");
    }

    /// Emotion offers each game's emotions a side can be held in, after Normal, in the user's order: Full
    /// Synchro and Angry, then BN4's and BN5's Worried and Evil, BN6's Tired and Very tired; by the game's words.
    #[test]
    fn the_emotion_row_offers_the_games_emotions() {
        for (game, content, want) in [
            ("exe4", saito_match::testing::exe4_content(), ["full_synchro", "angry", "worried", "evil"]),
            ("exe5", saito_match::testing::exe5_content(), ["full_synchro", "angry", "worried", "evil"]),
            ("exe6", saito_match::testing::exe6_content(), ["full_synchro", "angry", "tired", "worn_out"]),
        ] {
            let emotions = emotions_of(&content, &Names { content: &content, strings: None });
            let names: Vec<&str> = emotions.iter().map(|(e, _)| content.rules().emotion.name(*e)).collect();
            assert_eq!(names, want, "{game}");
            let words: Vec<&str> = emotions.iter().map(|(_, w)| w.as_str()).collect();
            let own = if game == "exe6" { ["フルシンクロ", "怒り", "疲れ", "ひどい疲れ"] } else { ["フルシンクロ", "怒り", "不安", "邪悪"] };
            assert_eq!(words, own, "{game}");
        }
    }

    /// The dummy's Level is under its Action while that is Fights alone; and its custom screen goes with its Action
    /// (the AI's for one that fights). The Dummy's build and its EDIT are the DUMMY group's first, where the
    /// session offers builds (Practice's own), and the Music is not beside a waiting invite.
    #[test]
    fn the_dummys_action_brings_its_own_row() {
        // (How many rows it shows, and the one under the Action.)
        let under = |in_fight| {
            let rows = shown_rows(in_fight, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true);
            let at = rows.iter().position(|o| *o == PracticeOption::Action).unwrap();
            (rows.len(), rows.get(at + 1).copied())
        };
        let (none, one) = (ROWS.len() - 1, ROWS.len());
        assert_eq!(under(InFight::StandsStill), (none, Some(PracticeOption::Options)));
        assert_eq!(shown_rows(InFight::StandsStill, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true)[..4], [PracticeOption::Dummy, PracticeOption::DummysBuild, PracticeOption::EditDummy, PracticeOption::Action]);
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::ChipStart), "All chips Off hides Start chip");
        assert!(shown_rows(InFight::StandsStill, false, true, true, true, true, false, false, false, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::ChipStart), "All chips On shows Start chip");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::WeightClass), "non-EXE3 hides Weight class");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, true, false, false, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::WeightClass), "EXE3 shows Weight class");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::RandomBattle), "non-EXE6 hides Random Battle");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, true, false, true, true, false, false, false, false, false, false, false).contains(&PracticeOption::RandomBattle), "EXE6 shows Random Battle");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, false, false, false, false).contains(&PracticeOption::Elcpuls2Lc), "non-EXE6 hides ElcPuls2");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, true, false, true, true, false, false, false, false, false, false, false).contains(&PracticeOption::Elcpuls2Lc), "EXE6 shows ElcPuls2");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, true, false, true, true, false, false, false, false, false, false, false).contains(&PracticeOption::AbdMode), "EXE6 hides Dark Soul AI");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, false, false, false, false).contains(&PracticeOption::AbdMode), "EXE4/EXE5 show Dark Soul AI");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::CsProbFix), "EXE4 hides CS Prob Fix");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, false, false, false, false).contains(&PracticeOption::CsProbFix), "EXE5/EXE6 show CS Prob Fix");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, true, false, true, true, false, false, false, false, false, false, false).contains(&PracticeOption::Sunlight), "non-EXE5 hides Sunlight");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, false, false, false, false).contains(&PracticeOption::Sunlight), "EXE5 shows Sunlight");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, true, false, true, true, false, false, false, false, false, false, false).contains(&PracticeOption::DsRules), "non-EXE5 hides Battle rules");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, false, false, false, false).contains(&PracticeOption::DsRules), "EXE5 shows Battle rules");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, false, false, false, false).contains(&PracticeOption::DsShoutMode), "pure GBA EXE5 hides Shout Volume");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, true, false, false, false, false).contains(&PracticeOption::DsShoutMode), "EXE5DS shows Shout Volume");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, true, false, false, false, false).contains(&PracticeOption::SeaStepCry), "without DS voice bank hides Sea step cry");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, true, true, false, true, true, false, true, false, false, false).contains(&PracticeOption::SeaStepCry), "EXE5 with DS voice bank shows Sea step cry");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, false, false).contains(&PracticeOption::RealOpAutoCharge), "non-EXE4.5 hides Auto charge");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, true, false, false).contains(&PracticeOption::RealOpAutoCharge), "EXE4.5 shows Auto charge");
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, false, true).contains(&PracticeOption::ModernMode), "EXE1 hides Modern mode");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, true, false).contains(&PracticeOption::ModernMode));
        assert!(!shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, true, false).contains(&PracticeOption::ModernPreset), "Classic hides Modern preset");
        assert!(shown_rows(InFight::StandsStill, false, true, true, false, true, false, false, false, false, false, false, false, false, false, false, true, true).contains(&PracticeOption::ModernPreset), "Modern shows preset row");
        // Beside a waiting invite the usual menu, including Music, but for EDIT (which would leave the waiting room).
        let beside = shown_rows(InFight::StandsStill, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true);
        let usual: Vec<PracticeOption> = shown_rows(InFight::StandsStill, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true).into_iter().filter(|o| !matches!(o, PracticeOption::EditDummy)).collect();
        assert_eq!(beside, usual, "beside a waiting invite");
        assert!(beside.contains(&PracticeOption::Music));
        assert!(beside.contains(&PracticeOption::DummysBuild));
        assert_eq!(shown_rows(InFight::StandsStill, false, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true).len(), none - 2, "no builds offered: no Dummy's build, no EDIT");
        assert_eq!(under(InFight::MovesAround), (none, Some(PracticeOption::Options)));
        assert_eq!(under(InFight::AttacksAtRandom), (none, Some(PracticeOption::Options)));
        assert_eq!(under(InFight::Ai), (one, Some(PracticeOption::Level)));
        assert_eq!(under(InFight::SecondPad), (none, Some(PracticeOption::Options)));
        assert_eq!(dummy(InFight::Ai).on_custom_screen, OnCustomScreen::Ai);
        assert_eq!(dummy(InFight::AbdInspect).on_custom_screen, OnCustomScreen::PicksNothing);
        assert_eq!(dummy(InFight::DarkInvs).on_custom_screen, OnCustomScreen::PicksNothing);
        for game in ["exe2", "exe3", "exe4", "exe45", "exe5", "exe6"] {
            assert!(actions_for(game).contains(&InFight::AttacksAtRandom), "{game} offers autonomous AttacksAtRandom dummy");
        }
        assert_eq!(actions_for("exe45")[..2], [InFight::StandsStill, InFight::Dodges], "EXE4.5 puts frozen StandsStill first and neutral Dodges second");
        for game in ["exe1", "exe2", "exe3", "exe4", "exe5", "exe6"] {
            assert!(!actions_for(game).contains(&InFight::Dodges), "{game} hides EXE4.5 Dodges dummy");
        }
        assert!(actions_for("exe4").contains(&InFight::AbdInspect), "EXE4 offers ABD Inspect dummy");
        assert!(!actions_for("exe4").contains(&InFight::DarkInvs), "EXE4 hides DarkInvs dummy");
        assert!(actions_for("exe5").contains(&InFight::AbdInspect), "EXE5 offers ABD Inspect dummy");
        assert!(actions_for("exe5").contains(&InFight::DarkInvs), "EXE5 offers DarkInvs dummy");
        assert!(!actions_for("exe6").contains(&InFight::AbdInspect), "EXE6 hides ABD Inspect dummy");
        assert!(!actions_for("exe6").contains(&InFight::DarkInvs), "EXE6 hides DarkInvs dummy");
        assert!(!actions_for("exe3").contains(&InFight::AbdInspect), "EXE3 hides ABD Inspect dummy");
        assert!(!actions_for("exe3").contains(&InFight::DarkInvs), "EXE3 hides DarkInvs dummy");
        for in_fight in [InFight::StandsStill, InFight::Dodges, InFight::MovesAround, InFight::AttacksAtRandom, InFight::SecondPad] {
            assert_eq!(dummy(in_fight).on_custom_screen, OnCustomScreen::PicksFirst, "{in_fight:?}");
        }
        let ui_ids: Vec<i32> = InFight::ALL.into_iter().map(action_ui_value).collect();
        let unique: std::collections::HashSet<i32> = ui_ids.iter().copied().collect();
        assert_eq!(unique.len(), InFight::ALL.len(), "every InFight variant maps to a distinct PracticeView.value ID");
        assert_eq!(dummy(InFight::StandsStill), Opponent::default());
    }

    /// Each game's places are its link battle stages and the background pool, every game's backgrounds, after
    /// Random: a place chosen is every round's (and the set's places are those) and is found again from what the
    /// round names (a background named by its name in the game too), and Random names nothing, a Random
    /// background drawn from the pool. An arena is called by its place, a background by its game's name and its
    /// own in the language (each has one).
    #[test]
    fn the_places_are_the_games_after_random() {
        use saito_match::testing::{exe4_content, exe5_content, exe6_content};
        crate::shell::Shell::read_game_names(&["exe3", "exe4", "exe45", "exe5", "exe6", "oss"], "ja");
        for (game, content) in [("exe6", exe6_content()), ("exe5", exe5_content()), ("exe4", exe4_content())] {
            let places = Places::of(&content, game);
            let (mut arenas, mut stages) = (places.arenas.concat(), saito_match::link_battle_stages(&content, game));
            arenas.sort();
            stages.sort();
            assert_eq!(arenas, stages, "{game}");
            assert!(places.len(ARENA) > 1 && places.len(BACKGROUND) > 1, "{game}");
            assert_eq!(places.round([0, 0]), RoundSettings::default(), "{game}: Random names nothing");
            let last = [places.len(ARENA) - 1, places.len(BACKGROUND) - 1];
            let mut m = saito_match::pick::live(&content, game, 7, None).unwrap();
            places.put(&mut m, last);
            let (arena, background) = (places.arenas.last().unwrap()[0], places.backgrounds.last().unwrap().clone());
            assert!(m.rounds.iter().all(|r| *r == RoundSettings { stage: Some(arena), background: Some(background.clone()) }), "{game}");
            let fought = m.places(&content, 7).unwrap();
            assert!(fought.iter().all(|p| p.stage == arena && saito_match::ids::background_name(&content, p.background) == Some(background.as_str())), "{game}: every round there");
            assert_eq!(places.chosen(&content, &places.round(last)), last, "{game}");
            assert_eq!(places.key(&content, BACKGROUND, last[BACKGROUND]), Some(background.as_str()), "{game}");
            assert_eq!(places.chosen(&content, &places.round([0, last[BACKGROUND]])), [0, last[BACKGROUND]], "{game}: Random names nothing");
            let [arenas, backgrounds] = places.labels(&content);
            let n = places.arenas.len();
            assert_eq!((arenas[0].clone(), arenas[n - 1].clone()), (format!("1 / {n}"), format!("{n} / {n}")), "{game}: each by its place");
            let key = |at: usize| saito_match::ids::local(&content.defs.stage(places.arenas[at][0]).key);
            let numbers: Vec<u32> = (0..n).map(|at| key(at).trim_start_matches("netbattle-").parse().unwrap()).collect();
            assert!(numbers[0] == 1 && numbers.is_sorted(), "{game}: in their numbers' order");
            for (name, key) in backgrounds.iter().zip(&places.backgrounds) {
                assert!(!name.is_empty() && name != key && !name.contains(" / ") && !name.contains('-'), "{game}: {key} has a name");
            }
            // The pool: EXE1's first, EXEGP's last, every game's in any game's practice, named by its game.
            let expected_len = content.background_pool.len();
            assert_eq!(places.backgrounds.len(), expected_len, "{game}");
            assert_eq!(
                (backgrounds[0].as_str(), backgrounds.last().unwrap().as_str()),
                ("EXE1 学校の電脳", "EXEGP バトルグリッド"),
                "{game}"
            );
            assert!(
                backgrounds.contains(&"EXE1 学校の電脳".to_string())
                    && backgrounds.contains(&"EXE2 ゴスペル最深部".to_string())
                    && backgrounds.contains(&"EXE6 ウラインターネット".to_string())
                    && backgrounds.contains(&"EXEOSS とけいの電脳".to_string())
                    && backgrounds.contains(&"EXE5 ネビュラグレイ".to_string())
                    && backgrounds.contains(&"EXE4.5 インターネット1".to_string())
                    && backgrounds.contains(&"EXE4 デューオ".to_string())
                    && !backgrounds.contains(&"EXE4.5 秋原エリア".to_string())
                    && !backgrounds.contains(&"EXEOSS 学校の電脳".to_string()),
                "{game}"
            );
            let own = |b: &str| !b.contains(':');
            assert_eq!(places.backgrounds.iter().filter(|b| own(b)).count(), saito_match::ids::backgrounds(&content, game).len(), "{game}: its own by their names");
            // (A background named by its name in the game is found.)
            let named = saito_match::ids::backgrounds(&content, game)[0].to_string();
            let at = places.find(&content, BACKGROUND, Some(&named));
            assert_eq!(places.backgrounds[at - 1], named, "{game}");
            // Random draws from the pool.
            let mut m = saito_match::pick::live(&content, game, 7, None).unwrap();
            places.put(&mut m, [0, 0]);
            assert_eq!(m.backgrounds, saito_match::BackgroundPick::Pool, "{game}");
        }
    }

    /// Each arena is listed once, as the first of its records in the list's order: EXE6's 96 link battle stages
    /// are 47 arenas (EXE5's 94 47, EXE4's 96 48), each a group of records the same but for the order their actor
    /// lists place in (and EXE6's netbattle-95 and 96, EXE5's 93 and 94, their effects), every record not its
    /// group's first in a group before it. A round that names a later record is on its arena, which plays its
    /// first.
    #[test]
    fn each_arena_is_listed_once() {
        use saito_match::testing::{exe4_content, exe5_content, exe6_content};
        for (game, content, stages, arenas) in [("exe6", exe6_content(), 96, 47), ("exe5", exe5_content(), 94, 47), ("exe4", exe4_content(), 96, 48)] {
            let places = Places::of(&content, game);
            let all = saito_match::link_battle_stages(&content, game);
            assert_eq!((all.len(), places.arenas.len()), (stages, arenas), "{game}");
            let key = |s: StageHandle| natural(saito_match::ids::local(&content.defs.stage(s).key));
            for (at, records) in places.arenas.iter().enumerate() {
                // (Its records the same arena, the first the earliest; no earlier arena the same.)
                assert!(records.iter().all(|&s| same_arena(content.stage(records[0]), content.stage(s)) && key(records[0]) <= key(s)), "{game}");
                assert!(places.arenas[..at].iter().all(|other| !same_arena(content.stage(other[0]), content.stage(records[0]))), "{game}");
                for &s in records {
                    let round = RoundSettings { stage: Some(s), background: None };
                    assert_eq!(places.chosen(&content, &round), [at + 1, 0], "{game}");
                    assert_eq!(places.round([at + 1, 0]).stage, Some(records[0]), "{game}");
                }
            }
        }
        // (EXE6's records the same to the byte: one arena.)
        let content = exe6_content();
        let places = Places::of(&content, "exe6");
        let stage = |name: &str| saito_match::link_stage(&content, "exe6", name).unwrap();
        for (first, later) in [("netbattle-1", "netbattle-89"), ("netbattle-2", "netbattle-90")] {
            let at = places.find(&content, ARENA, Some(later));
            assert!(at > 0 && places.arenas[at - 1].contains(&stage(first)), "{later}");
        }
        assert_eq!(places.arenas[0][..2], [stage("netbattle-1"), stage("netbattle-2")], "side 0's navi first, then side 1's");
    }

    /// EXE3's practice arenas group and filter cleanly into Light (4), Middle (34), and Heavy (17) categories.
    #[test]
    fn exe3_places_group_and_filter_by_weight_class() {
        let content = saito_match::testing::exe3_content();
        let places = Places::of(&content, "exe3");
        let light = places.filtered_arenas(1);
        let middle = places.filtered_arenas(2);
        let heavy = places.filtered_arenas(3);
        let all = places.filtered_arenas(0);
        assert_eq!(light.len(), 4, "4 unique Lightweight arenas");
        assert_eq!(middle.len(), 34, "32 pairs + 2 spawn-column variants in Middleweight");
        assert_eq!(heavy.len(), 17, "17 unique Heavyweight arenas");
        assert_eq!(all.len(), light.len() + middle.len() + heavy.len());
        // Ordered Light -> Middle -> Heavy.
        assert_eq!(light, vec![0, 1, 2, 3]);
        assert_eq!(middle[0], 4);
        assert_eq!(heavy[0], 38);
        let [arena_labels, _] = places.labels(&content);
        assert_eq!(arena_labels[0], "Light 1");
        assert_eq!(arena_labels[3], "Light 4");
        assert_eq!(arena_labels[4], "Middle 1");
        assert_eq!(arena_labels[38], "Heavy 1");
        assert_eq!(arena_labels[54], "Heavy 17");
    }

    /// A background chosen leaves the arenas as they were: with Arena Random the seed picks each round's arena
    /// whether the round names its background or not (the menu's Background keeps the arena).
    #[test]
    fn a_background_chosen_keeps_the_arenas() {
        use saito_match::testing::{exe4_content, exe5_content, exe6_content};
        for (game, content) in [("exe6", exe6_content()), ("exe5", exe5_content()), ("exe4", exe4_content())] {
            let places = Places::of(&content, game);
            for seed in [1, 7, 0x1234_5678] {
                let fought = |background: usize| {
                    let mut m = saito_match::pick::live(&content, game, seed, None).unwrap();
                    places.put(&mut m, [0, background]);
                    m.places(&content, seed).unwrap()
                };
                let random = fought(0);
                for background in [1, places.len(BACKGROUND) - 1] {
                    let chosen = fought(background);
                    assert_eq!(chosen.iter().map(|p| p.stage).collect::<Vec<_>>(), random.iter().map(|p| p.stage).collect::<Vec<_>>(), "{game} seed {seed}");
                    assert!(chosen.iter().all(|p| saito_match::ids::background_name(&content, p.background) == Some(places.backgrounds[background - 1].as_str())));
                }
            }
        }
    }

    /// A visit starts on the defaults (the dummy on your build, Random, Random, the game's own music, the menu's
    /// options normal) and keeps what the player sets through its sessions and Builds' editor through EDIT
    /// DUMMY'S BUILD; another screen (Play, back) ends it, and the next visit starts on the defaults again. A place
    /// and a build are the game's: another game's are the defaults.
    #[test]
    fn a_visit_starts_on_the_defaults() {
        use crate::music::Music;
        let content = saito_match::testing::exe6_content();
        let places = Places::of(&content, "exe6");
        let theme = Music::Theme { game: "exe4".into(), song: "tournament-battle".into() };
        // (the editor's PRACTICE: your build its chosen one, the rest the defaults; Practice shown keeps it.)
        let mut visit = Visit::new("exe6", "Swords", None);
        assert!(!visit.arrive(), "the editor's PRACTICE started it");
        assert_eq!((visit.build("exe6", 0), visit.build("exe6", 1), visit.build("exe5", 0)), (Some("Swords"), None, None));
        assert_eq!((visit.place("exe6", &places), &visit.music), ([0, 0], &Music::Arranged), "Random, Random, the backgrounds'");
        assert_eq!((&visit.menu, &visit.dummys_build), (&MenuChoices::default(), &None), "the menu's defaults, the dummy on your build");
        visit.leave();
        assert!(visit.arrive(), "from elsewhere, a visit starts");
        assert_eq!(visit.build("exe6", 0), None, "Play's remembered build");
        let menu = MenuChoices { action: Some(InFight::Ai), level: Some(2), hp_mode: [HpMode::Refills, HpMode::Normal], emotions: [None, Some("angry".into())], full_gauge: true, folder_order: true, all_chips: true, chip_category: 1, chip_start: 12, chip_advance: CatalogAdvance::Keep, random_battle: Some(saito_match::RandomRank::Rank2), abd_mode: Some(saito_match::AbdMode::LegacyCollection), abd_chip_cap: Some(5), cs_prob_fix: saito_match::CsProbFix::NONE, elcpuls2_lc: true, indoor: true, ds_rules: Some(true), ds_shout_max_only: true, ds_sea_step_cry: true, real_op_auto_charge: true, tournament_intro: saito_battle::setup::TournamentIntroMode::Auto, arena_weight_filter: 2, inputs: true };
        visit.set_place("exe6", [3, 5]);
        visit.music = theme.clone();
        visit.menu = menu.clone();
        visit.dummys_build = Some(("exe6".into(), "Swords".into()));
        // (A session; Builds through the menu's EDIT and back; a session again.)
        for screen in [ScreenId::Practice, ScreenId::Builds, ScreenId::Practice] {
            visit.shown(screen);
            assert!(!visit.arrive(), "{screen:?}: the same visit");
            assert_eq!((visit.place("exe6", &places), &visit.music), ([3, 5], &theme), "{screen:?}");
            assert_eq!((&visit.menu, visit.dummys_build.is_some()), (&menu, true), "{screen:?}");
        }
        assert_eq!(visit.place("exe5", &places), [0, 0], "another game's: Random");
        assert_eq!(visit.place("exe6", &Places::default()), [0, 0], "a place the list hasn't: Random");
        for elsewhere in [ScreenId::Menu, ScreenId::Play] {
            visit.shown(elsewhere);
            assert!(visit.arrive(), "{elsewhere:?}: a new visit");
            assert_eq!((visit.place("exe6", &places), &visit.music), ([0, 0], &Music::Arranged), "{elsewhere:?}: the defaults again");
            assert_eq!((&visit.menu, &visit.dummys_build), (&MenuChoices::default(), &None), "{elsewhere:?}: the menu's too");
            visit.set_place("exe6", [1, 1]);
            visit.music = theme.clone();
        }
        // (Left from Practice itself, for another screen than the editor: the same.)
        visit.leave();
        assert_eq!(visit, Visit::default());
        assert!(visit.arrive());
    }

    /// The practice menu's buttons are RESUME, RESTART and EXIT, and nothing else (no CHANGE BUILDS, no QUIT TO
    /// MENU): practice.slint's `PracticeMenu` has a control of each, this screen hears each, and EXIT (back to
    /// Play) is shown in a session of Practice's own alone. There is no entry: practice.slint has no screen.
    #[test]
    fn the_menus_buttons() {
        let slint = include_str!("../../../saito-ui/ui/screens/practice.slint");
        let menu = &slint[slint.find("export component PracticeMenu").unwrap()..];
        let menu = &menu[..menu.find("\n}\n").unwrap()];
        let navs: Vec<&str> = menu.match_indices("nav: \"menu.").map(|(at, _)| &menu[at + 6..][..menu[at + 6..].find('"').unwrap()]).collect();
        let buttons: Vec<&str> = navs.iter().copied().filter(|n| !n.starts_with("menu.rows")).collect();
        assert_eq!(buttons, MENU_BUTTONS.map(|(name, _)| name), "RESUME, RESTART, EXIT");
        assert_eq!(MENU_BUTTONS.map(|(name, _)| menu_button(name)), [Some(MenuButton::Resume), Some(MenuButton::Restart), Some(MenuButton::Exit)]);
        for gone in ["menu.change", "menu.quit"] {
            assert_eq!(menu_button(gone), None);
            assert!(!slint.contains(gone), "{gone}");
        }
        let exit = &menu[..menu.find("nav: \"menu.exit\"").unwrap()];
        let exit = &exit[exit.rfind("Button {").unwrap()..];
        assert!(exit.contains("visible: PracticeView.leave;") && exit.contains("enabled: PracticeView.leave;"), "EXIT in Practice's own sessions alone");
        assert!(menu.contains("I18n.upper(@tr(\"Exit\"))"));
        for gone in ["PracticeScreen", "START PRACTICE", "nav: \"start\"", "nav: \"dummys\""] {
            assert!(!slint.contains(gone), "{gone}");
        }
    }

    /// `Places::available` hides background-pool titles whose ROMs are not installed locally (e.g. Vol. 1
    /// `exe1`/`exe2`/`exe3` when only Vol. 2 is loaded), reveals them once registered in `OtherBackgrounds`,
    /// and `apply_place` keeps Random within the locally available list.
    #[test]
    fn available_places_filters_out_missing_volume_backgrounds() {
        let content = saito_match::testing::exe6_content();
        let full = Places::of(&content, "exe6");
        assert!(full.backgrounds.iter().any(|b| b.starts_with("exe1:")));
        assert!(full.backgrounds.iter().any(|b| b.starts_with("exe4:")));

        // Only Vol. 2 games (`exe4`, `exe5`, plus own `exe6`) registered in `OtherBackgrounds`.
        let mut vol2_only = saito_render::graphics::OtherBackgrounds::default();
        for g in ["exe4", "exe5", "exe6"] {
            vol2_only.insert(g, saito_render::graphics::OtherGame::new(Box::new(|| Ok(Default::default()))));
        }
        let filtered = Places::available(&content, "exe6", &vol2_only);
        assert!(filtered.backgrounds.iter().all(|b| !b.starts_with("exe1:") && !b.starts_with("exe2:") && !b.starts_with("exe3:")));
        assert!(filtered.backgrounds.iter().any(|b| b.starts_with("exe4:")));
        assert!(filtered.backgrounds.iter().any(|b| b.starts_with("exe5:")));
        assert!(filtered.backgrounds.iter().any(|b| !b.contains(':')), "exe6's own backgrounds stay included");

        // Random background picks stay within the locally available subset.
        let mut m = Match::empty(&content, "exe6").unwrap();
        for seed in 0..16u32 {
            apply_place(&filtered, &content, &mut m, [0, 0], seed);
            let picked = m.rounds[0].background.as_deref().expect("filtered random picks an available background");
            assert!(filtered.backgrounds.iter().any(|b| b == picked), "seed {seed}: {picked}");
        }

        // Once Vol. 1 (`exe1`) is registered, its backgrounds appear immediately.
        vol2_only.insert("exe1", saito_render::graphics::OtherGame::new(Box::new(|| Ok(Default::default()))));
        let with_exe1 = Places::available(&content, "exe6", &vol2_only);
        assert!(with_exe1.backgrounds.iter().any(|b| b.starts_with("exe1:")));
        assert!(with_exe1.backgrounds.iter().all(|b| !b.starts_with("exe2:")));
    }

    #[test]
    fn available_places_deduplicates_exe1_and_oss_shared_backgrounds() {
        let dummy = || saito_render::graphics::OtherGame::new(Box::new(|| Ok(Default::default())));

        // 1. Playing EXE6 with BOTH EXE1 and OSS available: keep EXE1's 17 and only OSS-exclusive clock-comp.
        let exe6 = saito_match::testing::exe6_content();
        let mut both = saito_render::graphics::OtherBackgrounds::default();
        for g in ["exe1", "oss", "exe6"] {
            both.insert(g, dummy());
        }
        let exe6_both = Places::available(&exe6, "exe6", &both);
        let exe1_in_exe6: Vec<&str> = exe6_both.backgrounds.iter().filter(|b| b.starts_with("exe1:")).map(String::as_str).collect();
        let oss_in_exe6: Vec<&str> = exe6_both.backgrounds.iter().filter(|b| b.starts_with("oss:")).map(String::as_str).collect();
        assert_eq!(exe1_in_exe6.len(), 17);
        assert_eq!(oss_in_exe6, vec!["oss:clock-comp"]);

        // 2. Playing EXE6 with ONLY OSS (no EXE1 ROM): keep all 18 OSS backgrounds.
        let mut oss_only = saito_render::graphics::OtherBackgrounds::default();
        for g in ["oss", "exe6"] {
            oss_only.insert(g, dummy());
        }
        let exe6_oss_only = Places::available(&exe6, "exe6", &oss_only);
        assert_eq!(exe6_oss_only.backgrounds.iter().filter(|b| b.starts_with("oss:")).count(), 18);
        assert_eq!(exe6_oss_only.backgrounds.iter().filter(|b| b.starts_with("exe1:")).count(), 0);

        // 3. Playing OSS with BOTH EXE1 and OSS available: keep OSS's own 18 (preserving OSS panel styles)
        //    and hide all 17 duplicate EXE1 entries.
        let oss = saito_match::testing::oss_content();
        let oss_both = Places::available(&oss, "oss", &both);
        assert_eq!(oss_both.backgrounds.iter().filter(|b| b.starts_with("exe1:")).count(), 0);
        assert_eq!(oss_both.backgrounds.iter().filter(|b| !b.contains(':')).count(), 18);
        assert!(oss_both.backgrounds.iter().any(|b| b == "clock-comp"));
        assert!(oss_both.backgrounds.iter().any(|b| b == "www-comp"));
    }

    #[test]
    fn available_places_deduplicates_exe4_and_exe45_shared_backgrounds() {
        let dummy = || saito_render::graphics::OtherGame::new(Box::new(|| Ok(Default::default())));

        // 1. Playing EXE6 with BOTH EXE4 and EXE4.5 available: keep EXE4's 27 and only EXE4.5's 7 exclusives.
        let exe6 = saito_match::testing::exe6_content();
        let mut both = saito_render::graphics::OtherBackgrounds::default();
        for g in ["exe4", "exe45", "exe6"] {
            both.insert(g, dummy());
        }
        let exe6_both = Places::available(&exe6, "exe6", &both);
        let exe4_in_exe6: Vec<&str> = exe6_both.backgrounds.iter().filter(|b| b.starts_with("exe4:")).map(String::as_str).collect();
        let exe45_in_exe6: Vec<&str> = exe6_both.backgrounds.iter().filter(|b| b.starts_with("exe45:")).map(String::as_str).collect();
        assert_eq!(exe4_in_exe6.len(), 27);
        assert_eq!(
            exe45_in_exe6,
            vec![
                "exe45:internet-1",
                "exe45:internet-2",
                "exe45:internet-3",
                "exe45:undernet-45",
                "exe45:tournament-green",
                "exe45:tournament-blue",
                "exe45:tournament-gold",
            ]
        );

        // 2. Playing EXE6 with ONLY EXE4.5 (no EXE4 ROM): keep all 34 EXE4.5 backgrounds.
        let mut exe45_only = saito_render::graphics::OtherBackgrounds::default();
        for g in ["exe45", "exe6"] {
            exe45_only.insert(g, dummy());
        }
        let exe6_exe45_only = Places::available(&exe6, "exe6", &exe45_only);
        assert_eq!(exe6_exe45_only.backgrounds.iter().filter(|b| b.starts_with("exe45:")).count(), 34);
        assert_eq!(exe6_exe45_only.backgrounds.iter().filter(|b| b.starts_with("exe4:")).count(), 0);

        // 3. Playing EXE4.5 with BOTH EXE4 and EXE4.5 available: keep EXE4.5's own 34 (preserving
        //    EXE4.5 battle music) and hide all 27 duplicate EXE4 entries.
        let exe45 = saito_match::testing::exe45_content();
        let exe45_both = Places::available(&exe45, "exe45", &both);
        assert_eq!(exe45_both.backgrounds.iter().filter(|b| b.starts_with("exe4:")).count(), 0);
        assert_eq!(exe45_both.backgrounds.iter().filter(|b| !b.contains(':')).count(), 34);
        assert!(exe45_both.backgrounds.iter().any(|b| b == "internet-1"));
        assert!(exe45_both.backgrounds.iter().any(|b| b == "acdc-area"));
    }

    /// `CatalogDeck::of` builds library-ID-ordered chip catalogs across EXE1–EXE6, including
    /// Program Advances for every game and Dark Chips for EXE4 and EXE4.5 (extra dark chips outside
    /// `library.toml`) and EXE5 (`dark` section).
    #[test]
    fn catalog_deck_covers_all_games_in_library_order() {
        let content_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let games = [
            ("exe1", saito_match::testing::exe1_content(), false),
            ("exe2", saito_match::testing::exe2_content(), false),
            ("exe3", saito_match::testing::exe3_content(), false),
            ("exe4", saito_match::testing::exe4_content(), true),
            ("exe45", saito_match::testing::exe45_content(), true),
            ("exe5", saito_match::testing::exe5_content(), true),
            ("exe6", saito_match::testing::exe6_content(), false),
        ];
        for (game, content, expects_dark) in games {
            let names = Names { content: &content, strings: None };
            let deck = CatalogDeck::of(&content_dir, game, &content, &names);
            assert!(!deck.all.is_empty(), "{game}: non-empty catalog");
            assert!(
                deck.sections.iter().any(|(s, list)| *s == LibrarySection::ProgramAdvance && !list.is_empty()),
                "{game}: includes Program Advances"
            );
            assert_eq!(
                deck.sections.iter().any(|(s, list)| *s == LibrarySection::Dark && !list.is_empty()),
                expects_dark,
                "{game}: dark chip section presence"
            );
            if game == "exe4" {
                let dark = deck.sections.iter().find(|(s, _)| *s == LibrarySection::Dark).map(|(_, v)| v.len()).unwrap_or(0);
                assert_eq!(dark, 8, "EXE4 includes all 8 Dark Chips");
            }
            if game == "exe45" {
                let (_, giga) = deck.sections.iter().find(|(s, _)| *s == LibrarySection::Giga).unwrap();
                assert_eq!(content.defs.chip(giga[9]).key, "deltaray");
            }
            let first_label = deck.label_for(&deck.all, 0);
            assert!(first_label.starts_with("#001 "), "{game}: {first_label}");
        }
    }
}
