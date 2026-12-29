//! Match setups: everything a round needs, chosen before the battle (the
//! game, the arena, and each side's facts: what its game's rules take, its
//! navi and folder among them), as a human-readable TOML
//! file of names (docs/frontend.md §6), checked against the content (`check`), and
//! the round it plays ([`Match::round`]). Live play's random pick of one
//! is here too (`pick`), so a random setup can be written out and edited.
//!
//! saito plays a match file (Play), saito-tool renders one (`--match`),
//! and netplay's offers are a side of one: the same checks refuse a bad
//! file and a bad offer. saito's build creator makes sides.
//!
//! A match is of one game (`Match::game`): a
//! game is its rules (it has one rules definition), and both sides play by them
//! with the game's navis, chips, forms and patch cards, every one named in
//! the game's namespace alone (`ids`). There is no mixing of games.

#![forbid(unsafe_code)]

pub mod abd_mode;
pub mod binary;
pub mod build;
pub mod capabilities;
pub mod check;
pub mod cs_prob_fix;
pub mod pick;
pub mod random_battle;
pub mod ruleset;
pub mod facts;
pub mod file;
pub mod folders;
pub mod legality;
#[cfg(test)]
mod double_attacks;
#[cfg(test)]
mod switch_in;
#[cfg(test)]
mod games;
pub mod ids;
#[cfg(test)]
mod link_navis;
#[cfg(test)]
mod shots;
pub mod names;
mod set;
pub mod sp_times;
mod wrong;
pub mod story;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use saito_battle::console::ConsoleSetup;
use saito_battle::content::{Content, PlayerFact};
use saito_battle::custom::{BattleFolder, PlayerSetup};
use saito_battle::setup::{BattleSettings, HostKeys, NaviStats, RoundSetup, SetScore, Stage};
use saito_battle::Rng;
use saito_content_api::{NaviHandle, StageHandle};

pub use abd_mode::AbdMode;
pub use capabilities::GameCapabilities;
pub use check::{check_match, check_side};
pub use cs_prob_fix::CsProbFix;
pub use facts::Facts;
pub use pick::Picks;
pub use random_battle::RandomRank;
pub use file::{parse, write};
pub use folders::Folder;
pub use set::{After, RoundStart, Set};
pub use wrong::{Count, Wrong};

/// A round of a match as the match states it: where it is fought, its
/// stage (one of the game's link battle stages) and the background shown
/// (by its name in the game, or one of the background pool's by its game
/// and its name in that game, `exe4:acdc-area`: `ids::background`),
/// each part none where the match leaves it to be picked from its seed
/// (`Match::places`: as the match's [`BackgroundPick`] says, `pick::places`).
/// The original's battle settings of a round follow from its stage
/// (`RoundSetup::next_settings`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoundSettings {
    pub stage: Option<StageHandle>,
    pub background: Option<String>,
}

impl RoundSettings {
    /// A round on `place`, both parts stated (`background` by the name a
    /// match writes: `ids::background_name`).
    pub fn at(content: &Content, place: Stage) -> RoundSettings {
        RoundSettings { stage: Some(place.stage), background: ids::background_name(content, place.background).map(str::to_string) }
    }
}

/// The most round wins a set is first to: ten, the longest set fighting
/// games' players commonly play ("10先"), of 19 rounds at most, whose numbers
/// the round's banner shows in its two digits.
pub const MAX_FIRST_TO: u8 = 10;

/// The original's triple battle: first to 2 round wins, of three rounds at
/// most (best of three): a random match's (`pick::live`), and a new match's
/// (`Match::empty`). A single battle is first to 1.
pub const TRIPLE_BATTLE: u8 = 2;

/// The rounds of a set first to `wins` round wins: `2 × wins − 1`, the most
/// it can take (a single battle's one, a triple battle's three). The set is
/// decided as the original decides its triple battle (`sub_800AF50`, which
/// the engine takes with the set's rounds for its three): once one side can
/// no longer be caught, else after its last round by the wins, drawn if
/// they are level. With no round drawn, that is when a side has `wins`; a
/// drawn round is one of the rounds, as in the original, so a set with one
/// may end on fewer wins (first to 2 after a won round and two drawn: 1–0).
pub fn rounds_for(wins: u8) -> usize {
    2 * wins as usize - 1
}

/// What a set of `rounds` rounds is first to ([`rounds_for`]'s inverse):
/// none for a count no set has (none, an even number, more than
/// [`MAX_FIRST_TO`]'s).
pub fn first_to(rounds: usize) -> Option<u8> {
    (rounds % 2 == 1 && rounds <= rounds_for(MAX_FIRST_TO)).then(|| (rounds / 2 + 1) as u8)
}

/// What a round that leaves its background is drawn on, picked from the
/// match's seed (`pick::places`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BackgroundPick {
    /// As the game picks a link battle's: one of its rules' `link_pick`
    /// `backgrounds` (EXE6's `byte_8120A20`), a background there twice
    /// twice as likely; where they list none, the stage's own. The
    /// original's, and a match's unless it says otherwise.
    #[default]
    Game,
    /// One of the background pool's, every game's, each as likely
    /// (`Content::pool_backgrounds`; docs/app.md §1, "The battle's
    /// background"): Practice's.
    Pool,
    /// One of the background pool's of the match's game alone, each as
    /// likely (`Content::game_pool_backgrounds`): Play's, a match between
    /// players (the user: "in actual pvp mode, don't choose from the entire
    /// background pool, only choose from the background pool for that
    /// game").
    GamePool,
}

impl BackgroundPick {
    /// The pick's name in a match file (`backgrounds = "pool"`).
    pub fn name(self) -> &'static str {
        match self {
            BackgroundPick::Game => "game",
            BackgroundPick::Pool => "pool",
            BackgroundPick::GamePool => "game_pool",
        }
    }

    /// The pick a match file names.
    pub fn named(name: &str) -> Option<BackgroundPick> {
        [BackgroundPick::Game, BackgroundPick::Pool, BackgroundPick::GamePool].into_iter().find(|p| p.name() == name)
    }
}

/// That `content` is `game`'s (a content holds one game), with rules to
/// play by: or why a match of `game` can't be made on it.
pub fn playable(content: &Content, game: &str) -> Result<(), String> {
    if content.game() != game {
        return Err(format!("the content is {}'s, not {game}'s", content.game()));
    }
    if content.defs.rules().is_none() {
        return Err(format!("{game} has no rules"));
    }
    // (A side's navi and folder are facts of the rules': the round's stats
    // are its navi's, and its battle folder is dealt from its folder.)
    for role in [PlayerFact::Navi, PlayerFact::Folder] {
        if content.defs.fact_field(role).is_none() {
            return Err(format!("{game}'s rules take no {} fact", role.name()));
        }
    }
    Ok(())
}

/// What a player brings to a match, all of it the match's game's: what
/// their game's rules take, its facts (their navi and their folder, which
/// the engine knows by role: [`Side::navi`], [`Side::folder`], as a save
/// holds it, once whole: the round's init shuffles it; EXE6's version and
/// Crosses, patch cards, NaviCust, what the save brings to the navi's
/// stats, EXE5's auto battle data...). A side states no stats: a round
/// starts from the navi's fresh stats, which the game's rules build from
/// all this as the round is set up ([`Match::round`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Side {
    /// What the side brings that its game's rules take, each a field of
    /// the rules' setup by its name there (`facts`: the navi, the folder;
    /// EXE6's `version`, its `crosses`; EXE5's `karma`, its `souls`): the
    /// rules' setup block, as the round's setup carries it. A side that
    /// says nothing has the rules' defaults (but its navi, which it
    /// states).
    pub facts: Facts,
}

impl Side {
    /// The stats a round of this side's starts from, before its rules build
    /// on them: its navi's fresh stats ([`NaviStats::fresh`]: what a new
    /// save gives the navi, by its game's `fresh_stats` rules and its own
    /// definition).
    pub fn fresh_stats(content: &Content, navi: NaviHandle) -> NaviStats {
        NaviStats::fresh(navi, content).unwrap_or(NaviStats { navi, ..NaviStats::default() })
    }
}

/// Whether a side of `navi` has a level: a navi that takes one (its
/// definition says what a level gives it: `levels`, `story`) and doesn't
/// change form (a link navi exists only through its navi code, an EXE5 team
/// navi is at its story's progress). MegaMan has none (no navi code
/// received).
pub fn level_required(content: &Content, navi: NaviHandle) -> bool {
    let n = content.navi(navi);
    !n.changes_form() && n.last_level().is_some()
}

/// The level a side of `navi` has where it states none: the highest (a
/// save at its best, as the rules' defaults are): a navi that has a level
/// ([`level_required`]) at its last (a link navi's navi code's, a team
/// navi's story's), any other at none.
pub fn play_level(content: &Content, navi: NaviHandle) -> Option<u8> {
    if !level_required(content, navi) {
        return None;
    }
    content.navi(navi).last_level()
}


/// A whole match: what is set for the match (its game: `exe6`, `exe5`;
/// everything else a match names is that game's, and its rules are the
/// game's: a game has one rules definition), each round its set may take
/// (`rounds`: a set first to `n` round wins takes `2n − 1` at most,
/// [`rounds_for`]; the original's single battle one, its triple battle
/// three), both sides (the left, side 0, then the right), the seed its
/// setup and battle are picked from, if it names one, and what a round that
/// leaves its background is drawn on (`backgrounds`), and the custom
/// screen's time limit (`custom_screen_time`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Match {
    pub game: String,
    pub seed: Option<u32>,
    pub rounds: Vec<RoundSettings>,
    pub sides: [Side; 2],
    pub backgrounds: BackgroundPick,
    /// The custom screen's time limit in seconds, one of
    /// [`CUSTOM_SCREEN_TIMES`], or none: no limit, as in the original (a
    /// match that states none). saito's own: each side's screen closes as
    /// if OK were pressed when its time is up
    /// (`RoundSetup::custom_screen_limit`, docs/engine/custom-screen.md
    /// §6.1). A lobby's match has the lobby's (60 seconds unless its host
    /// sets another).
    pub custom_screen_time: Option<u16>,
    /// Official EXE6 Random Battle rank (`Some(Rank1 | Rank2 | Rank3)`), or `None` for normal play.
    /// When set, `BattleSettings::effects` includes `effects::RANDOM` (`0x200000`), stage picks use
    /// the original 68-stage pool, and both sides receive the rank's fixed MegaMan stats.
    pub random_battle: Option<RandomRank>,
    /// EXE4 / EXE5 Dark Soul Auto Battle Data (ABD) behavior mode (`Original`, `LegacyCollection`,
    /// or `DoubleTeamDs` for EXE5). Defaults to [`AbdMode::Original`].
    pub abd_mode: AbdMode,
    /// EXE4 / EXE5 per-round hard cap on repeated uses of the same Mega / Giga / Dark / PA chip
    /// by ABD (`None` = unlimited, `Some(1..=15)` = max uses per round, default when enabled is 5).
    pub abd_chip_cap: Option<u8>,
    /// Per-effect ChargeShot Addition probability fix bitmask for EXE5 / EXE6 (`NONE` by default).
    pub cs_prob_fix: CsProbFix,
    /// EXE4 Legacy Collection rule: disable the All Guard patch card effect (`false` = Original GBA).
    pub all_guard_disabled: bool,
    /// EXE5 Legacy Collection rule: consume a refused dimming dark chip cut-in after one trigger (`false` = Original GBA).
    pub dark_cut_in_fix: bool,
    /// EXE6 Legacy Collection rule: extend ElcPuls2 hold time from 5 to 60 ticks (`false` = Original GBA).
    pub elcpuls2_lc: bool,
    /// EXE1/EXE2 screen-dimming Cut-In rule (`false` = Original without Cut-In, `true` = Cut-In enabled).
    pub cut_in_enabled: bool,
    /// EXE2 Prism splash mercy-flashing rule (`false` = Original GBA no flash, `true` = Legacy Collection PvP flashing).
    pub prism_flash: bool,
    /// EXE2 Balloon 999 rule (`false` = Off, `true` = SonicBoom lingers on AquaBall/ElecBall/HeatBall only to stack 999).
    pub balloon_999: bool,
    /// EXE4.5 Real Operation per-side Auto Charge flags (`[side0 / P1, side1 / P2]`).
    pub real_op_auto_charge: [bool; 2],
    /// EXE3 screen-dimming counter rule (`TimingGuard` = Original EXE3, `CutIn` = Cut-In only, `Both` = Timing Guard + Cut-In).
    pub dimming_counter: DimmingCounterMode,
    /// EXE3 NetBattle stage weight-class pool selection (`TriBattle` = Light/Middle/Heavy by round, or single pool / All).
    pub stage_weight_class: StageWeightClass,
    /// EXE3 rule: FoldrBak may only succeed once per round (`effects::FOLDRBAK_ONCE`).
    pub foldrbak_once: bool,
    /// EXE3 rule: per-round Program Advance formation limit override (`effects::PA_ONCE_EACH` / `PA_ONCE_TOTAL`).
    pub pa_limit: saito_battle::setup::PaLimit,
    /// EXE5 outdoor sunlight state (`true` = Outdoor/Sunny default, `false` = Indoor/Shade -> `effects::NO_SUN`).
    pub sun_enabled: bool,
    /// EXE5DS rule: enables Danger emotion window & once-per-battle microphone Shout (`effects::DS_SHOUT`).
    /// Never enabled under pure GBA rulesets.
    pub ds_shout_enabled: bool,
    /// EXE5DS rule: forces any Shout trigger to resolve at Tier 3 / Full Synchro (`effects::DS_SHOUT_MAX_ONLY`).
    pub ds_shout_max_only: bool,
    /// EXE4 tournament hologram-grid battle intro mode (`Off` / `Auto` on tournament venues / `On` always).
    pub tournament_intro: saito_battle::setup::TournamentIntroMode,
}

/// Host-selectable screen-dimming counter rule for games that support Timing Guard (EXE3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DimmingCounterMode {
    /// Original EXE3: Timing Guard only (no Cut-In).
    #[default]
    TimingGuard = 0,
    /// Cut-In (TFC) only (no Timing Guard).
    CutIn = 1,
    /// Both Timing Guard and Cut-In enabled.
    Both = 2,
}

impl DimmingCounterMode {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::TimingGuard),
            1 => Some(Self::CutIn),
            2 => Some(Self::Both),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::TimingGuard => Self::CutIn,
            Self::CutIn => Self::Both,
            Self::Both => Self::TimingGuard,
        }
    }
}

/// Host-selectable NetBattle terrain weight-class pool (EXE3 ROM `0x080078C8` -> `0x08021594`).
///
/// Only affects which stage pool random stage picks draw from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StageWeightClass {
    /// Original GBA Tri-Battle & Legacy Collection: Round 1 Lightweight, Round 2 Middleweight, Round 3 Heavyweight.
    #[default]
    TriBattle = 0,
    /// Pool 0: Lightweight arenas only (8 weighted entries / 4 arenas).
    Light = 1,
    /// Pool 1: Middleweight arenas only (64 weighted entries / 32 pairs).
    Middle = 2,
    /// Pool 2: Heavyweight arenas only (34 weighted entries / 17 arenas).
    Heavy = 3,
    /// All 3 weight-class pools combined (weighted).
    All = 4,
}

impl StageWeightClass {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::TriBattle),
            1 => Some(Self::Light),
            2 => Some(Self::Middle),
            3 => Some(Self::Heavy),
            4 => Some(Self::All),
            _ => None,
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::TriBattle => Self::Light,
            Self::Light => Self::Middle,
            Self::Middle => Self::Heavy,
            Self::Heavy => Self::All,
            Self::All => Self::TriBattle,
        }
    }

    pub const fn prev(self) -> Self {
        match self {
            Self::TriBattle => Self::All,
            Self::Light => Self::TriBattle,
            Self::Middle => Self::Light,
            Self::Heavy => Self::Middle,
            Self::All => Self::Heavy,
        }
    }
}

/// The custom screen's time limits a match may set, in seconds, besides
/// none (`Match::custom_screen_time`): the lobby's choices.
pub const CUSTOM_SCREEN_TIMES: [u16; 5] = [30, 45, 60, 90, 120];

/// A new lobby's custom screen time limit, in seconds (the user: "design a
/// custom screen timer and default it to 60 seconds but also allow an
/// unlimited time option").
pub const DEFAULT_CUSTOM_SCREEN_TIME: u16 = 60;

/// The ticks of a custom screen time limit of `seconds` (60 a second), as
/// the round's setup takes it.
pub fn custom_screen_limit(seconds: Option<u16>) -> Option<u16> {
    seconds.map(|s| s * 60)
}

/// What is wrong with a custom screen time limit, if it isn't one a match
/// may set ([`CUSTOM_SCREEN_TIMES`], or none).
pub fn check_custom_screen_time(seconds: Option<u16>) -> Option<String> {
    let s = seconds?;
    (!CUSTOM_SCREEN_TIMES.contains(&s)).then(|| {
        let times: Vec<String> = CUSTOM_SCREEN_TIMES.iter().map(u16::to_string).collect();
        format!("custom screen time {s}: a match's is {} seconds, or none", times.join(", "))
    })
}

/// The effects a link battle's match type adds to its stage's
/// (`sub_812B768`, from `off_812B7AC`): a triple battle's, 0x600 (the set,
/// 0x400, and 0x200), the match type the recorded matches were. A match of
/// more than one round is one ([`match_effects`]).
pub const MATCH_EFFECTS: u32 = 0x600;

/// A single battle's effects (`off_812B7AC`'s first word, 0x200): no set,
/// so its round is its stage's battle number, 0, and no round banner
/// ("BATTLE 1") comes before its first custom screen (`mode_banner`). A
/// match of one round is one (the user: a best of 1 should be the
/// original's single battle). EXE6's value; EXE5's and EXE4's single
/// battles are taken to be the same, their triple battle less the set.
pub const SINGLE_EFFECTS: u32 = 0x200;

/// The effects a match of `rounds` rounds adds to each stage's: a single
/// battle's for one round, else a triple battle's.
pub fn match_effects(rounds: usize) -> u32 {
    if rounds == 1 { SINGLE_EFFECTS } else { MATCH_EFFECTS }
}

/// The keys a match's host answers in the battle's place: both. A match is
/// played in saito, whose own menu START opens where the game's pause
/// was, and which nobody runs from (the user, 2026-10-12: "in battle pause
/// should be replaced with saito's pause menu", "disable L to run in
/// battle"). Every match has them, so both players of one and its replay do:
/// no setting, and nothing to agree.
pub const HOST_KEYS: HostKeys = HostKeys { pause: true, run: true };

/// The background a match of `game` names `name`: its handle, if the
/// game has it, or the background pool (`exe4:acdc-area`:
/// `ids::background`).
pub fn background(content: &Content, game: &str, name: &str) -> Option<saito_battle::content::BackgroundId> {
    ids::background(content, game, name)
}

/// What is wrong with a background a match names that neither its game's
/// pack nor the background pool has.
pub(crate) fn no_background(at: &str, game: &str, name: &str) -> String {
    match name.contains(':') {
        true => format!("{at}: no background {name:?} in the background pool"),
        false => format!("{at}: no background {name:?} in {game}"),
    }
}

impl Match {
    /// A new match of `game`, nothing chosen yet: a triple battle (first to
    /// 2), its three rounds each picked from the seed, and on each
    /// side its navi (MegaMan, the navi that changes form, else the first
    /// with fresh stats) at its fresh stats; of the facts its rules take
    /// what a side that says nothing has (their defaults: an empty folder,
    /// EXE6's no patch cards and an empty NaviCust, EXE5's auto battle data
    /// the game's battle end writes of a player it has learned nothing
    /// of...; one a round can't start without, EXE6's version, is each
    /// side's to choose). No seed
    /// (the battle's is picked when it is played). Its folders are none the
    /// checks accept until they are made, nor is a side without a fact its
    /// rules require.
    pub fn empty(content: &Content, game: &str) -> Result<Match, String> {
        playable(content, game)?;
        link_battle_stages(content, game).first().ok_or_else(|| format!("{game} has no link battle stage"))?;
        let side = Side::fresh(content, game)?;
        Ok(Match {
            game: game.to_string(),
            seed: None,
            rounds: vec![RoundSettings::default(); rounds_for(TRIPLE_BATTLE)],
            sides: [side.clone(), side],
            backgrounds: BackgroundPick::Game,
            custom_screen_time: None,
            random_battle: None,
            abd_mode: AbdMode::Original,
            abd_chip_cap: None,
            cs_prob_fix: CsProbFix::NONE,
            all_guard_disabled: false,
            dark_cut_in_fix: false,
            elcpuls2_lc: false,
            cut_in_enabled: false,
            prism_flash: false,
            balloon_999: false,
            real_op_auto_charge: [false, false],
            dimming_counter: DimmingCounterMode::TimingGuard,
            stage_weight_class: StageWeightClass::TriBattle,
            foldrbak_once: false,
            pa_limit: saito_battle::setup::PaLimit::Default,
            sun_enabled: true,
            ds_shout_enabled: false,
            ds_shout_max_only: false,
            tournament_intro: saito_battle::setup::TournamentIntroMode::Off,
        })
    }

    /// The match's game.
    pub fn game(&self) -> &str {
        &self.game
    }

    /// The round wins its set is first to (a checked match's: [`first_to`]
    /// of its rounds).
    pub fn first_to(&self) -> u8 {
        first_to(self.rounds.len()).expect("a checked match's rounds are a set's")
    }

    /// Every round's place, in order, picked from `seed` where the match
    /// leaves a part of one unstated (`pick::places`, a background as
    /// `backgrounds` says). Refused: a match that leaves a stage to a game
    /// whose rules pick none, or names a background neither its game's pack
    /// nor the background pool has (the checks refuse both).
    pub fn places(&self, content: &Content, seed: u32) -> Result<Vec<Stage>, String> {
        let stage_limit = self.random_battle.map(|_| random_battle::RANDOM_BATTLE_STAGES);
        pick::places_with_weight(
            content,
            &self.game,
            &self.rounds,
            self.backgrounds,
            stage_limit,
            self.stage_weight_class,
            &mut Picks::new(seed),
        )
    }

    /// The match with every round's place stated: as `seed` picks those it
    /// leaves (`places`), as a replay keeps it.
    pub fn stated(&self, content: &Content, seed: u32) -> Result<Match, String> {
        let rounds = self.places(content, seed)?.into_iter().map(|p| RoundSettings::at(content, p)).collect();
        Ok(Match { rounds, ..self.clone() })
    }
}

impl Side {
    /// A side of a match of `game`, nothing chosen yet (`Match::empty`).
    pub fn fresh(content: &Content, game: &str) -> Result<Side, String> {
        let navi = first_navi(content, game).ok_or_else(|| format!("{game} has no navi with fresh stats"))?;
        // (Its facts the rules' defaults: where they require one that has
        // none, a version, the side is given its own, or the checks say
        // it states none.)
        let facts = Facts::defaults(content);
        let mut side = Side { facts };
        side.set_navi(content, navi)?;
        // (A navi that must have a level states one: 0.)
        if level_required(content, navi) {
            side.set_level(content, Some(0))?;
        }
        Ok(side)
    }
}

impl Match {
    /// The round this match starts with, its battle's RNG and each console's
    /// from `seed`: the first round's place, each side's player on their
    /// side (their folder shuffled by their console's RNG), the set's later
    /// rounds' places (every place picked from `seed` where the match
    /// leaves it: `places`). The match is a checked one.
    pub fn round(&self, content: &Content, seed: u32) -> RoundSetup {
        self.round_dealt(content, seed, true)
    }

    /// [`Match::round`] with no folder dealt: each player's battle folder
    /// empty, their console's RNG as the seed gives it. What the checks set
    /// up to ask the rules of a side (`check::set_up`): all the rules set up
    /// and read is there (the stats, the NaviCust, the patch cards, the
    /// side's own folder as its setup states it), so a folder still being
    /// made, gaps and all, is checked as it is. No round to play.
    pub fn undealt_round(&self, content: &Content, seed: u32) -> RoundSetup {
        self.round_dealt(content, seed, false)
    }

    fn round_dealt(&self, content: &Content, seed: u32, deal: bool) -> RoundSetup {
        let mut places = self.places(content, seed).expect("a checked match's places").into_iter();
        let first = places.next().expect("a checked match has a round");
        let mut effects = content.stage(first.stage).effects | match_effects(self.rounds.len());
        if self.random_battle.is_some() {
            effects |= saito_battle::setup::effects::RANDOM;
        }
        if self.abd_mode == AbdMode::DoubleTeamDs && self.game == "exe5" {
            effects |= saito_battle::setup::effects::ABD_DS;
        }
        if let Some(cap) = self.abd_chip_cap
            && abd_mode::chip_cap_allowed(&self.game, Some(cap))
        {
            effects = saito_battle::setup::effects::with_abd_chip_cap(effects, cap);
        }
        if self.all_guard_disabled && self.game == "exe4" {
            effects |= saito_battle::setup::effects::NO_ALL_GUARD;
        }
        if self.dark_cut_in_fix && self.game == "exe5" {
            effects |= saito_battle::setup::effects::CONSUME_REFUSED_CUT_IN;
        }
        let caps = capabilities::for_game(&self.game);
        if caps.elcpuls2_lc_toggle && self.elcpuls2_lc {
            effects |= saito_battle::setup::effects::ELCPULS2_LC;
        }
        if caps.cut_in_toggle && !self.cut_in_enabled {
            effects |= saito_battle::setup::effects::NO_CUT_IN;
        }
        if caps.prism_flash_toggle && self.prism_flash {
            effects |= saito_battle::setup::effects::PRISM_FLASH;
        }
        if caps.balloon_999_toggle && self.balloon_999 {
            effects |= saito_battle::setup::effects::BALLOON_999;
        }
        if caps.real_op_auto_charge_toggle {
            if self.real_op_auto_charge[0] {
                effects |= saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P1;
            }
            if self.real_op_auto_charge[1] {
                effects |= saito_battle::setup::effects::REAL_OP_AUTO_CHARGE_P2;
            }
        }
        if caps.dimming_counter_toggle {
            match self.dimming_counter {
                DimmingCounterMode::TimingGuard => {
                    effects |= saito_battle::setup::effects::TIMING_GUARD
                        | saito_battle::setup::effects::NO_CUT_IN;
                }
                DimmingCounterMode::CutIn => {}
                DimmingCounterMode::Both => {
                    effects |= saito_battle::setup::effects::TIMING_GUARD;
                }
            }
        }
        if self.foldrbak_once && caps.foldrbak_once_toggle {
            effects |= saito_battle::setup::effects::FOLDRBAK_ONCE;
        }
        if caps.pa_limit_toggle {
            match self.pa_limit {
                saito_battle::setup::PaLimit::Default => {}
                saito_battle::setup::PaLimit::OnceEach => {
                    effects |= saito_battle::setup::effects::PA_ONCE_EACH;
                }
                saito_battle::setup::PaLimit::OnceTotal => {
                    effects |= saito_battle::setup::effects::PA_ONCE_TOTAL;
                }
            }
        }
        if !self.sun_enabled && caps.ds_sun_toggle {
            effects |= saito_battle::setup::effects::NO_SUN;
        }
        if self.ds_shout_enabled && caps.ds_shout_toggle {
            effects |= saito_battle::setup::effects::DS_SHOUT;
            if self.ds_shout_max_only {
                effects |= saito_battle::setup::effects::DS_SHOUT_MAX_ONLY;
            }
        }
        match self.tournament_intro {
            saito_battle::setup::TournamentIntroMode::Off => {}
            saito_battle::setup::TournamentIntroMode::Auto => {
                effects |= saito_battle::setup::effects::TOURNAMENT_INTRO_AUTO;
            }
            saito_battle::setup::TournamentIntroMode::On => {
                effects |= saito_battle::setup::effects::TOURNAMENT_INTRO;
            }
        }
        let settings = BattleSettings { stage: first.stage, background: first.background, effects };
        let transformed_sides: Option<[Side; 2]> = if self.abd_mode != AbdMode::Original && AbdMode::supported(&self.game) {
            Some(self.sides.each_ref().map(|s| abd_mode::transform_side(content, &self.game, self.abd_mode, s)))
        } else {
            None
        };
        let active_sides = transformed_sides.as_ref().unwrap_or(&self.sides);
        let player = |side: usize| {
            let s = &active_sides[side];
            // Each console shuffles its folder with its own RNG (RNG1),
            // which goes on from there.
            let mut rng = Rng::new(seed ^ (side as u32).wrapping_mul(0x9E37_79B9));
            let (folder, tag_pair) = if deal {
                let saved = s.folder(content).saved().expect("a whole folder (the match's checks refuse one being made, and set up `undealt_round`)");
                BattleFolder::shuffled_with_tag_pair(&saved, 0, &mut rng, content)
            } else {
                (BattleFolder::empty(), None)
            };
            let player = PlayerSetup {
                folder,
                joypad_phase: 0,
                console: ConsoleSetup { rng: rng.state, tag_pair, ..ConsoleSetup::default() },
                // What the side brings that its rules take: their setup
                // block, as the side holds it.
                rules: s.facts.block().cloned(),
            };
            player
        };
        let mut navi_stats = self.sides.each_ref().map(|s| Side::fresh_stats(content, s.navi(content)));
        if let Some(rank) = self.random_battle {
            for stats in &mut navi_stats {
                random_battle::apply_rank_stats(content, rank, stats);
            }
        }
        RoundSetup {
            content: content.hash(),
            settings,
            // (Each navi's fresh stats, which its rules build on: the
            // version byte, what the save brings, a link navi's level, the
            // NaviCust, the patch cards — or fixed Random Battle rank stats.)
            navi_stats,
            rng: seed,
            local_side: 0,
            score: SetScore::default(),
            later_stages: places.collect(),
            low_hp_music_latched: false,
            host_keys: HOST_KEYS,
            custom_screen_limit: custom_screen_limit(self.custom_screen_time),
            cs_prob_fix: if CsProbFix::supported(&self.game) { self.cs_prob_fix.clamp_for(&self.game).bits() as u32 } else { 0 },
            players: [player(0), player(1)],
        }
    }
}

/// The stages a match of `game` may name, in handle order: its rules'
/// (`link_pick.match_stages`: EXE6's and EXE5's link battle stages, each a
/// settings record with the link effect that isn't the random battle's). A
/// match is fought on one of them.
pub fn link_battle_stages(content: &Content, game: &str) -> Vec<StageHandle> {
    content.rules().link_pick.match_stages.iter().copied().filter(|&s| ids::in_game(content, game, &content.defs.stage(s).key)).collect()
}

/// `game`'s link battle stage named `name`.
pub fn link_stage(content: &Content, game: &str, name: &str) -> Result<StageHandle, String> {
    let stages = link_battle_stages(content, game);
    ids::stage(content, game, name).filter(|s| stages.contains(s)).ok_or_else(|| {
        let names: Vec<&str> = stages.iter().map(|&s| ids::local(&content.defs.stage(s).key)).collect();
        format!("no link battle stage {name:?} in {game} ({game}'s are {})", names.join(", "))
    })
}

/// `game`'s navis a side can play (those with fresh stats), in handle
/// order.
pub fn navis(content: &Content, game: &str) -> Vec<NaviHandle> {
    (0..content.defs.navis.len() as u16)
        .map(NaviHandle)
        .filter(|&n| content.navi(n).fresh.is_some() && ids::in_game(content, game, &content.defs.navi(n).key))
        .collect()
}

/// The navi a new side of `game` operates: its navi that changes form
/// (MegaMan), else the first of its navis a side can play.
pub fn first_navi(content: &Content, game: &str) -> Option<NaviHandle> {
    let navis = navis(content, game);
    navis.iter().copied().find(|&n| content.navi(n).forms.is_some()).or_else(|| navis.first().copied())
}

/// The forms a form list of `game` may hold: those of its navi that
/// changes form's own lists, of every version (EXE6's Crosses), in the
/// lists' order ([`navi_forms`]).
pub fn listed_forms(content: &Content, game: &str) -> Result<Vec<saito_content_api::FormHandle>, String> {
    let navi = navis(content, game).into_iter().find(|&n| navi_forms(content, n).is_some_and(|c| !c.is_empty()));
    let navi = navi.ok_or_else(|| format!("{game} has no navi with form lists"))?;
    navi_forms(content, navi).ok_or_else(|| "the navi that changes form has no forms".into())
}

/// The forms `navi`'s form list offers, of every version (EXE6's Crosses of
/// both), in the versions' order (the game's groups', `build::Builds`:
/// Gregar's, then Falzar's; a list of no group's after them), each
/// version's in its list's; none: it doesn't change form.
pub fn navi_forms(content: &Content, navi: NaviHandle) -> Option<Vec<saito_content_api::FormHandle>> {
    let forms = content.navi(navi).forms.as_ref()?;
    let groups = build::group_ids(content);
    let mut lists: Vec<&(String, Vec<saito_content_api::FormHandle>)> = forms.lists.iter().collect();
    lists.sort_by_key(|(name, _)| groups.iter().position(|g| g == name).unwrap_or(usize::MAX));
    Some(lists.into_iter().flat_map(|(_, list)| list.iter().copied()).collect())
}

/// What a match is, for the terminal: its game, the seed, the round wins
/// its set is first to, its rounds' places (as the seed picks those it
/// leaves), each
/// side's navi and the facts it states (those that aren't its rules'
/// defaults, each as its field's name and its value: `version: falzar`),
/// with `folders` the folders; `you` is the side the player plays.
pub fn describe(content: &Content, m: &Match, seed: u32, folders: bool, you: usize) -> String {
    let place = |p: &Stage| {
        let stage = ids::local(&content.defs.stage(p.stage).key);
        match ids::background_name(content, p.background) {
            Some(b) => format!("stage {stage}, background {b}"),
            None => format!("stage {stage}"),
        }
    };
    let places = match m.places(content, seed) {
        Ok(places) => places.iter().map(place).collect::<Vec<_>>().join("; "),
        Err(e) => e,
    };
    let rounds = m.rounds.len();
    let set = match first_to(rounds) {
        Some(1) => "a single battle".to_string(),
        Some(wins) => format!("first to {wins}, {rounds} rounds at most"),
        None => format!("{rounds} rounds"),
    };
    let mut out = format!("match of {}: seed {seed}, {set}: {places}", m.game);
    for (side, s) in m.sides.iter().enumerate() {
        let who = match (side == you, side) {
            (true, _) => "you",
            (false, 0) => "the left navi",
            (false, _) => "the right navi",
        };
        let navi = names::navi(content, s.navi(content));
        out.push_str(&format!("\n  {navi} ({who})"));
        // (The navi and the folder are said apart.)
        let side_parts = [PlayerFact::Navi, PlayerFact::Folder, PlayerFact::RegularChip, PlayerFact::TagChips].map(PlayerFact::name);
        for f in facts::fields(content).into_iter().filter(|f| !side_parts.contains(&f.name)) {
            if let Some(value) = s.facts.get(content, f.name).filter(|_| !s.facts.is_default(content, f.name)) {
                out.push_str(&format!("; {}: {}", f.name, facts::shown(content, &value)));
            }
        }
        if folders {
            out.push_str(&format!("\n  folder ({who}): {}", folders::describe(content, &s.folder(content))));
        }
    }
    out
}
