//! What a round starts from: the battle settings, both navis' stats, the
//! shared RNG seed, and the set score carried between rounds.

use crate::content::{Content, ContentHash};
use saito_content_api::{FormHandle, NaviHandle, RecordHandle, StageHandle, WeaponHandle};

/// A round's battle settings: its stage, and what the round sets over the
/// stage's record (the background a set's later rounds draw, the effects
/// the battle runs with).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BattleSettings {
    pub stage: StageHandle,
    pub background: crate::content::BackgroundId,
    /// `effects` bits (see `effects`).
    pub effects: u32,
}

impl BattleSettings {
    /// A round on `stage` as its record gives it (its effects), drawn on
    /// the background the game's link battle stages are
    /// ([`Content::stage_background`]; none: the first).
    pub fn on(content: &Content, stage: StageHandle) -> BattleSettings {
        let s = content.stage(stage);
        BattleSettings { stage, background: content.stage_background().unwrap_or_default(), effects: s.effects }
    }

    /// The music a round of these settings starts as it opens
    /// (`Battle::mode_intro`): a link battle's (a set's, or a single
    /// battle's where the game has one), else the stage's own; none: the
    /// stage has none. A host that plays it before the battle (a preview)
    /// asks here.
    pub fn music(&self, content: &Content) -> Option<crate::sound::SoundId> {
        if self.effects & effects::LINK != 0 {
            Some(content.defs.roles().link_battle_music(self.effects & effects::SET != 0))
        } else {
            content.stage(self.stage).music
        }
    }
}

/// Battle effects bits.
pub mod effects {
    /// A ranked boss (`BATTLE_EFFECT_BOSS_RANK`).
    pub const BOSS_RANK: u32 = 0x1;
    /// Link battle between two players.
    pub const LINK: u32 = 0x8;
    /// EXE4.5 Real Operation rule: after firing an attack charge command on side 0 (P1),
    /// keep the R/L stance active so the navi automatically recharges the next attack until
    /// toggled off (excludes Guard, Barrier, ShadowMan Invisibility, WindMan winds,
    /// and JunkMan Poltergeist).
    pub const REAL_OP_AUTO_CHARGE_P1: u32 = 0x0000_0040;
    /// Same as [`REAL_OP_AUTO_CHARGE_P1`] for side 1 (P2).
    pub const REAL_OP_AUTO_CHARGE_P2: u32 = 0x0000_0020;
    /// Multi-round set.
    pub const SET: u32 = 0x400;
    /// EXE2 Legacy Collection PvP rule: Prism splash damage causes mercy
    /// invincibility flashing (`hit_mod = 3`) instead of GBA non-flashing (`hit_mod = 0`).
    pub const PRISM_FLASH: u32 = 0x0000_0100;
    /// EXE6 Legacy Collection rule: extends ElcPuls2's hold counter from 5 to 60
    /// (`TICKS`), so the user exits the action on tick 67 instead of tick 12.
    /// (Bit 9 `0x0200` is reserved for `saito_match::SINGLE_EFFECTS`.)
    pub const ELCPULS2_LC: u32 = 0x0000_0010;
    /// EXE2 Balloon 999 rule: non-piercing SonicBoom waves linger when hitting
    /// AquaBall/ElecBall/HeatBall so Balloons can stack to 999 (does NOT apply to Prism).
    pub const BALLOON_999: u32 = 0x0000_1000;
    /// Enables EXE3 Timing Guard: pressing Back (`keys::LEFT`) while dimmed opens
    /// a 3-tick window (with a 30-tick cooldown) that halves incoming damage with
    /// ceiling rounding (`(d + 1) >> 1`) and plays the Timing Guard effect/sound.
    pub const TIMING_GUARD: u32 = 0x0001_0000;
    /// Disables link-battle screen-dimming Cut-In (TFC): original EXE3 behavior.
    pub const NO_CUT_IN: u32 = 0x0002_0000;
    /// EXE3 rule: FoldrBak may only succeed once per round; subsequent uses fizzle
    /// (`invalid`) while FoldrBak still remains in the restored folder.
    pub const FOLDRBAK_ONCE: u32 = 0x0004_0000;
    /// EXE3 rule: each distinct Program Advance may only be formed once per round
    /// (NavRcycl reusing a PA does not count).
    pub const PA_ONCE_EACH: u32 = 0x0008_0000;
    /// EXE3 rule: at most one Program Advance total may be formed per round
    /// (NavRcycl reusing a PA does not count).
    pub const PA_ONCE_TOTAL: u32 = 0x0000_8000;
    /// Play EXE4's tournament hologram-grid battle intro (`B4WE 0x08007464` /
    /// Effect #2 variant 4) automatically whenever the round's background is one
    /// of EXE4's tournament venues (`stadium`, `air-stadium`, `colosseum`).
    pub const TOURNAMENT_INTRO_AUTO: u32 = 0x0000_2000;
    /// Always play EXE4's tournament hologram-grid battle intro (`B4WE 0x08007464` /
    /// Effect #2 variant 4) regardless of game or stage background.
    pub const TOURNAMENT_INTRO: u32 = 0x0000_4000;
    /// Indoor battle (no sunlight): overrides EXE5's default `sun = true` so
    /// GunDelSol / Django / Sol Cross run in shade/indoor mode.
    pub const NO_SUN: u32 = 0x0010_0000;
    /// Random battle.
    pub const RANDOM: u32 = 0x20_0000;
    /// The DS's party battle plays no switch voice (0x02098ED0), and no
    /// such draw of the console's RNG; its other readers (the rescue's HP
    /// number, the microphone's story flag) are presentation or the save's.
    /// No stage of the engine's sets it.
    pub const NO_SWITCH_VOICE: u32 = 0x40_0000;
    /// EXE5 Double Team DS (5DS) Dark Soul ABD mode: after using a Dark Chip,
    /// SearchMan (V1/SP/DS), ShakPar (1-3), or BigNoise, the AI must fire its
    /// 3-shot buster 8 times before attempting another chip.
    pub const ABD_DS: u32 = 0x80_0000;
    /// EXE4 Legacy Collection rule: disables the All Guard patch card effect
    /// (`076-all-guard-1-2` + `077-all-guard-2-2` no longer raise permanent guard).
    pub const NO_ALL_GUARD: u32 = 0x0100_0000;
    /// EXE5 Legacy Collection rule: when a dimming chip cut-in is refused by
    /// `rules_chip_cost` (e.g. Light MegaMan cutting in with a dimming Dark Chip),
    /// play its fizzle sparkle and consume the chip from hand instead of leaving
    /// it in hand for repeated `heal_on_use` triggers.
    pub const CONSUME_REFUSED_CUT_IN: u32 = 0x0200_0000;
    /// EXE5 Double Team DS (5DS) rule: enables the Danger (Critical) emotion
    /// window and once-per-battle microphone Shout. Never set in pure GBA rulesets.
    pub const DS_SHOUT: u32 = 0x0400_0000;
    /// EXE5 Double Team DS (5DS) rule: forces any Shout trigger (microphone or
    /// quick-shout) to resolve at maximum strength (Tier 3 / Full Synchro).
    pub const DS_SHOUT_MAX_ONLY: u32 = 0x0800_0000;
    /// EXE4 / EXE5 per-round hard cap on repeated uses of the same Mega / Giga /
    /// Dark / Program Advance chip by Auto Battle Data (ABD). Encoded in bits
    /// 28..=31 (`0` = unlimited, `1..=15` = max uses per round) so unlimited
    /// matches keep identical `RoundSetup` layout and digests.
    pub const ABD_CAP_SHIFT: u32 = 28;
    pub const ABD_CAP_MASK: u32 = 0xF000_0000;

    /// Extract the per-round ABD high-class chip repeat cap from `effects` (`0` = off).
    pub const fn abd_chip_cap(effects: u32) -> u8 {
        ((effects & ABD_CAP_MASK) >> ABD_CAP_SHIFT) as u8
    }

    /// Encode a per-round ABD high-class chip repeat cap (`0` = off, `1..=15` = max uses).
    pub const fn with_abd_chip_cap(effects: u32, cap: u8) -> u32 {
        (effects & !ABD_CAP_MASK) | (((cap & 0x0F) as u32) << ABD_CAP_SHIFT)
    }

    /// Extract the per-round Program Advance limit override from `effects`.
    pub const fn pa_limit(effects: u32) -> super::PaLimit {
        if effects & PA_ONCE_TOTAL != 0 {
            super::PaLimit::OnceTotal
        } else if effects & PA_ONCE_EACH != 0 {
            super::PaLimit::OnceEach
        } else {
            super::PaLimit::Default
        }
    }

    /// Extract the tournament battle-intro mode from `effects`.
    pub const fn tournament_intro(effects: u32) -> super::TournamentIntroMode {
        if effects & TOURNAMENT_INTRO != 0 {
            super::TournamentIntroMode::On
        } else if effects & TOURNAMENT_INTRO_AUTO != 0 {
            super::TournamentIntroMode::Auto
        } else {
            super::TournamentIntroMode::Off
        }
    }
}

/// Battle-start EXE4 tournament hologram-grid intro mode (`S-155`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TournamentIntroMode {
    /// Standard battle intro.
    #[default]
    Off = 0,
    /// Automatically play on EXE4 tournament venue backgrounds (`stadium`, `air-stadium`, `colosseum`).
    Auto = 1,
    /// Always play EXE4's tournament battle intro across any game and background.
    On = 2,
}

impl TournamentIntroMode {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(v: u8) -> Option<TournamentIntroMode> {
        match v {
            0 => Some(TournamentIntroMode::Off),
            1 => Some(TournamentIntroMode::Auto),
            2 => Some(TournamentIntroMode::On),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            TournamentIntroMode::Off => "off",
            TournamentIntroMode::Auto => "auto",
            TournamentIntroMode::On => "on",
        }
    }

    pub fn from_str_key(s: &str) -> Self {
        match s.trim() {
            "auto" => TournamentIntroMode::Auto,
            "on" => TournamentIntroMode::On,
            _ => TournamentIntroMode::Off,
        }
    }
}

/// Per-round Program Advance formation limit override (used by EXE3 rulesets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PaLimit {
    /// Follow the game's default (`layout.program_advances.once_a_round`).
    #[default]
    Default = 0,
    /// Each distinct Program Advance may form at most once per round (EXE3 JP rules).
    OnceEach = 1,
    /// At most one Program Advance total may form per round (EXE3 Capcom Official Tournament rules).
    OnceTotal = 2,
}

impl PaLimit {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn from_u8(v: u8) -> Option<PaLimit> {
        match v {
            0 => Some(PaLimit::Default),
            1 => Some(PaLimit::OnceEach),
            2 => Some(PaLimit::OnceTotal),
            _ => None,
        }
    }
}

/// Custom gauge speed (NaviStats+0x08).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GaugeSpeed {
    #[default]
    Normal = 0,
    Fast = 1,
    Slow = 2,
}

/// The NaviCust supports, which act once in link battles (NaviStats+0x0D
/// bits; the byte is 0xFF when there are none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Supports {
    /// Bit 0: Rush cancels one chip with `flags2 & 2`.
    pub rush: bool,
    /// Bit 1: Beat cancels one Mega or Giga chip.
    pub beat: bool,
    /// Bit 2: Tango heals once when HP drops to a quarter.
    pub tango: bool,
}

/// The navi's weapons (the original's bytes name `off_80117D4`'s routines;
/// 0xFF is none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NaviWeapons {
    /// +0x04: the B-button buster.
    pub buster: Option<WeaponHandle>,
    /// +0x05: the charged shot.
    pub charge_shot: Option<WeaponHandle>,
    /// +0x07: the B+Back special.
    pub back_special: Option<WeaponHandle>,
    /// +0x39: the A-button charge (charged chips).
    pub a_charge: Option<WeaponHandle>,
    /// +0x44: the A button in battle mode 9.
    pub mode9_a: Option<WeaponHandle>,
    /// +0x4D: the buster shot's program: the projectile variant a shot is
    /// on a lucky draw (none: the byte 0).
    pub buster_shot: Option<RecordHandle>,
    /// +0x4F: the charged shot's program, likewise (none: the byte 0, the
    /// plain charged shot).
    pub charge_shot_kind: Option<RecordHandle>,
    /// +0x48: the damage a B+Back special takes from the navi's stats
    /// (ProtoMan's reflecting guard, weapon routine 0x30; from the navi's
    /// starting row).
    pub back_special_damage: u16,
}

/// NaviCust bugs and program side effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NaviCustBugs {
    /// +0x11: random repeat steps after a move.
    pub auto_step: u8,
    /// +0x12: what a step leaves on the panel behind (1 break, 3 crack...).
    pub panel_trail_kind: u8,
    /// +0x13: how often a step leaves it (0 = never).
    pub panel_trail_level: u8,
    /// +0x14: buster slots (of 16) that fire a blank shot.
    pub buster_blanks: u8,
    /// +0x15: buster slots (of 16) that fire a charged shot.
    pub buster_charged: u8,
    /// +0x16: status taken on a hit (1 blind, 2 confusion, 3 HP bug + 1).
    pub hit_status: u8,
    /// +0x18: HP drain during the fight (level 0..7).
    pub hp_drain: u8,
    /// +0x19: HP drain while the custom screen is open (level 0..7).
    pub custom_drain: u8,
    /// +0x1A: a battle-start hook (9 and 10 pick a random variant).
    pub battle_start: u8,
    /// +0x24: emotion swings (with the Beast Out counter).
    pub emotion: u8,
    /// +0x31: steps go astray.
    pub processing: u8,
    /// +0x3D: damage at battle start (never kills).
    pub starting_damage: u8,
    /// +0x52: statuses are not applied.
    pub status_immunity: bool,
    /// +0x54: damage at custom-screen open (never kills).
    pub custom_damage: u16,
    /// +0x63: from this custom screen of a round on, each deals one
    /// chip fewer per screen (0 = never).
    pub hand_shrink_turn: u8,
}

/// A navi's in-battle stats (the game's 0x64-byte NaviStats block). Only
/// the bytes the engine uses are modeled, and the game's own beside them
/// (`game`); the compat crates' codecs know the block's layout (the field
/// comments give each one's offset).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NaviStats {
    /// +0x01: buster attack level.
    pub attack: u8,
    /// +0x02: buster rapid level.
    pub rapid: u8,
    /// +0x03: buster charge level.
    pub charge: u8,
    /// +0x06: the barrier the navi starts with (a `barrier` record of
    /// lib/barriers; the byte 0: none).
    pub first_barrier: Option<RecordHandle>,
    /// +0x08
    pub gauge_speed: GaugeSpeed,
    /// +0x09
    pub reg_up: u8,
    /// +0x0A
    pub custom_level: u8,
    /// +0x0B / +0x0C
    pub mega_level: u8,
    pub giga_level: u8,
    /// +0x0D: None when the byte is 0xFF.
    pub support: Option<Supports>,
    /// +0x0E: 0 worn out, 0x80 normal, 0xFF Full Synchro; hits wear it
    /// down.
    pub mood: u8,
    /// +0x10: MegaMan's base element byte (primary | secondary bits).
    pub element: u8,
    /// +0x17: the form at battle start (copied to `form` at init).
    pub starting_form: FormHandle,
    /// +0x1B / +0x1C / +0x1D / +0x23
    pub float_shoes: bool,
    pub air_shoes: bool,
    pub undershirt: bool,
    pub super_armor: bool,
    /// +0x29
    pub navi: NaviHandle,
    /// +0x2B: a per-navi variant (selects its move lag).
    pub navi_variant: u8,
    /// +0x2C
    pub form: FormHandle,
    /// +0x2D: the folder the navi brings (0-2).
    pub folder: u8,
    /// +0x2E / +0x2F: the folders' regular chips.
    pub folder_reg: [u8; 2],
    /// +0x3E / +0x40 / +0x42
    pub max_base_hp: u16,
    pub hp: u16,
    pub max_hp: u16,
    /// +0x50: HP healed per chip used.
    pub chip_recovery: u16,
    /// +0x56..+0x59: the folders' tag chips.
    pub folder_tags: [[u8; 2]; 2],
    pub weapons: NaviWeapons,
    pub bugs: NaviCustBugs,
    /// The stats of the navi's game's own (its rules' `stats`: EXE6's
    /// Beast Out turns and NaviCust ChpShufl, EXE5's Hub Style, ...), by
    /// the rules' schema: what the rules read and write by name, and the
    /// compat crates map to the block's bytes. The engine reads none of them
    /// but by a role ([`crate::content::StatRole`]).
    pub game: saito_content_api::SmallBlock,
}

impl NaviStats {
    /// `init_8013B64` (EXE5's 0x080111AA): `navi`'s stats, fresh: what the
    /// game's routine writes for every navi
    /// (`initNaviStats_WithDefaultStatsMaybe_8013438`, EXE5's 0x08010C00:
    /// the game's rule section `fresh_stats`, and the block's empty values)
    /// with what the navi comes with (`byte_80210DD`'s row: the navi's
    /// `fresh` and `weapons`). What a navi switch brings a link navi with,
    /// and what MegaMan's NaviCust starts from (`sub_8136C24`). None for a
    /// navi without a row. No value here is a game's: each is the game's
    /// rules' or the navi's, or none.
    pub fn fresh(navi: NaviHandle, content: &Content) -> Option<NaviStats> {
        let data = content.navi(navi);
        let fresh = data.fresh?;
        let game = content.rules().fresh_stats;
        let defaults = NaviStats::default();
        let base = content.base_form_for(navi);
        Some(NaviStats {
            reg_up: game.reg_up,
            custom_level: game.custom_level,
            mood: game.mood,
            // (The game's own: what its `fresh_stats` gives them, the rest
            // zero.)
            game: game.stats,
            // The block's empty values: the support byte there with no
            // support on (0xFF is no byte), the first folder, no Regular
            // chip and no tag chips.
            support: Some(Default::default()),
            form: base,
            starting_form: base,
            folder: 0,
            folder_reg: [0xFF; 2],
            folder_tags: [[0xFF; 2]; 2],
            navi,
            max_base_hp: fresh.hp,
            hp: fresh.hp,
            max_hp: fresh.hp,
            super_armor: fresh.super_armor,
            float_shoes: fresh.float_shoes,
            air_shoes: fresh.air_shoes,
            undershirt: fresh.undershirt,
            first_barrier: fresh.first_barrier,
            mega_level: fresh.mega_level,
            giga_level: fresh.giga_level,
            weapons: NaviWeapons {
                buster: data.weapons.buster,
                charge_shot: data.weapons.charge_shot,
                back_special: data.weapons.back_special,
                a_charge: data.weapons.a_charge,
                back_special_damage: fresh.back_special_damage,
                mode9_a: game.mode9_a,
                // (No shot programs: the bytes 0.)
                ..defaults.weapons
            },
            // (No panel trail: the byte 0xFF.)
            bugs: NaviCustBugs { panel_trail_kind: 0xFF, ..defaults.bugs },
            ..defaults
        })
    }

    /// The game's own stat `name` (its rules' `stats`), if the game has it.
    pub fn game_stat(&self, content: &Content, name: &str) -> Option<saito_content_api::FieldValue> {
        let schema = content.defs.schema(content.defs.rules()?.stats);
        (self.game.id() == content.defs.rules()?.stats).then_some(())?;
        Some(self.game.get(schema, schema.index_of(name)?))
    }

    /// Set the game's own stat `name` (its rules' `stats`); refused for a
    /// stat the game hasn't, or a value its type doesn't take.
    pub fn set_game_stat(&mut self, content: &Content, name: &str, v: saito_content_api::Value) -> Result<(), String> {
        let rules = content.defs.rules().ok_or("the content has no rules")?;
        let schema = content.defs.schema(rules.stats);
        if self.game.id() != rules.stats {
            self.game = saito_content_api::SmallBlock::new(rules.stats, schema).ok_or("the rules' stats are too large")?;
        }
        let i = schema.index_of(name).ok_or_else(|| format!("the game's stats have no `{name}`"))?;
        self.game.set(schema, i, v).map_err(|e| format!("{name}: {e}"))
    }
}

/// Wins/losses/round/max combo, carried between the rounds of a set
/// (from the local side's perspective).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SetScore {
    pub wins: u8,
    pub losses: u8,
    pub round: u8,
    pub max_combo: u8,
}

/// Where a round of a set is fought: a stage and the background to show
/// (a later round's is one pair of `byte_203CA50`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stage {
    pub stage: StageHandle,
    pub background: crate::content::BackgroundId,
}

/// The keys a round's host answers in the battle's place. The original's
/// battle runs on a console and answers every key itself (a recording's
/// round: [`HostKeys::NONE`]); a host that has menus of its own takes the
/// two that stop a battle or leave it. They are part of the setup, so the
/// peers of a netbattle and a replay of it take the same keys, and no
/// button of either player can pause or leave a round whose host took them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct HostKeys {
    /// START in the fight. The original pauses the battle for the player
    /// who pressed it (`sub_800A046`, fighting state 0x1C `sub_80083E4`:
    /// docs/engine/battle-flow.md §3.5). Taken, the fight goes on as on a
    /// tick without START, and the tick says who asked
    /// (`Battle::pause_requests`) for the host to open its own menu, and to
    /// stop running ticks itself where it may. START is every other key it
    /// was: the custom screen's (the cursor to OK), a window's, a chatbox's,
    /// a navi's own.
    pub pause: bool,
    /// L on the custom screen while it takes keys. The original's is the
    /// key to run from the battle: the run-away check in a battle that can
    /// be run from, and in any other the navi's message that it can't
    /// (state 0x1C `sub_8026E98`: docs/engine/custom-screen.md §3.5). Taken,
    /// it does nothing: no message, no sound, and no escape. L is every
    /// other key it was: in the fight (the custom screen's request, a
    /// turn), and any key a chatbox or a hidden window waits for.
    pub run: bool,
}

impl HostKeys {
    /// A console's battle: it answers every key itself.
    pub const NONE: HostKeys = HostKeys { pause: false, run: false };
}

/// Everything a round starts from.
#[derive(Clone, Debug, Hash)]
pub struct RoundSetup {
    /// The content the round runs on ([`Content::hash`]). `Battle::new`
    /// checks it against the content it is given; netplay peers whose
    /// setups agree run the same content.
    pub content: ContentHash,
    pub settings: BattleSettings,
    /// Both navis' stats, by side.
    pub navi_stats: [NaviStats; 2],
    /// The simulation RNG's state (both consoles agree on it).
    pub rng: u32,
    /// The console the simulation reproduces (0 = left). The original
    /// keeps a little per-console state (who fades in at the intro, what
    /// a blinded player sees, the chip-name and result banners, some
    /// sounds, the result as won/lost), and the engine keeps it for this
    /// side. In netplay both peers must use the same value, whichever
    /// side they present: it is part of the shared setup, not the viewer
    /// (docs/design/rollback.md).
    pub local_side: u8,
    pub score: SetScore,
    /// The stages of the set's rounds after the first, in order (the
    /// original's, which player 0 drew for the round's init exchange, are
    /// two: a triple battle's): when round `n` ends and the set goes on,
    /// round `n + 1` is fought on `later_stages[n - 1]`. The set is of one
    /// round more than it lists ([`RoundSetup::rounds`]).
    pub later_stages: Vec<Stage>,
    /// The local side's low-HP music latch starts set. The round's init counts the
    /// frames it waits for the link in the halfword the latch later uses
    /// (BattleState+0x20), so a round whose init had to wait starts with
    /// it set, and its first tick plays no pinch cue.
    pub low_hp_music_latched: bool,
    /// The keys the round's host answers in the battle's place (none, in a
    /// recording of the original).
    pub host_keys: HostKeys,
    /// The custom screen's time limit, in ticks (60 a second), none for
    /// none. saito's own, not the original's: a side's screen counts the
    /// ticks it chooses from the tick its window is in, and when they reach
    /// the limit it closes as if OK were pressed, with the chips picked so
    /// far (docs/engine/custom-screen.md §6.1). A match's host sets it for
    /// its rounds (the lobby's custom screen time); every other round,
    /// and a recording of the original's, has none.
    pub custom_screen_limit: Option<u16>,
    /// Per-effect bitmask of ChargeShot Addition effects whose probability fix
    /// is enabled for B-PowerAttack ChargeShot (EXE5/EXE6; 0 = original GBA).
    pub cs_prob_fix: u32,
    /// Per side: the battle folder and what the save unlocks on the
    /// custom screen.
    pub players: [crate::custom::PlayerSetup; 2],
}

impl RoundSetup {
    /// The set's rounds: the first and those it lists after it (a set of
    /// one round lists none).
    pub fn rounds(&self) -> usize {
        1 + self.later_stages.len()
    }

    /// The settings of the set's next round, fought on `stage` after this
    /// one (`battleSettings_802D2B2`): that table entry, with this
    /// round's effects and the stage's background.
    pub fn next_settings(&self, stage: Stage) -> BattleSettings {
        BattleSettings { stage: stage.stage, background: stage.background, effects: self.settings.effects }
    }
}

