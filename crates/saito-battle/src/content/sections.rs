//! The rule sections as the game's typed tables (`Rules`): the fields of
//! its rules (rules/init.luau: `panels = require("@self/panels")`,
//! each a plain table its module returns; docs/design/content-model-v2.md
//! §3.8), each read against its schema when the content is defined (a
//! message names the place: `rules: panels.types.grass.flags`).
//!
//! **The engine has no game's rules of its own.** The rules state every
//! rule that has no neutral value: the sections [`REQUIRED`], and in them
//! every field but those that are none for a game without the feature (a
//! missing one is a load error that names it: `rules: flow: missing
//! field `escape_check``). What may be left out
//! reads as nothing for every game: a feature's section a game hasn't
//! (`lockon`, `banners`) and a table
//! that is empty without it (`elements`, `buster`, `math`); in a section, a list or an attribute of one entry
//! that is none unless stated (a panel type's `expires`).
//! Content whose rules are Rust tables (`Content::base_rules`: a tool's
//! decode of a ROM, a test's content of a few modules) states them there,
//! and its rules' sections replace those. (The engine's test content
//! states its rules in its rules, as a game does.)

use std::collections::BTreeMap;

use saito_content_api::{ContentError, Data, DataKey, Definitions};
use serde::Deserialize;

use super::reader::SpecReader;
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ElementsSection {
    weakness: BTreeMap<String, [u8; 6]>,
    /// The chip families, each name with its number (`ChipFamilies`).
    families: BTreeMap<String, u8>,
    /// The non-elemental family's name.
    non_elemental: String,
    #[serde(default)]
    family_elements: BTreeMap<String, SecondaryElements>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelTypeSection {
    flags: u32,
    #[serde(default)]
    carries: Option<SlideVector>,
    /// A sound asset, as the content names it.
    #[serde(default)]
    trail_sound: Option<u16>,
    #[serde(default)]
    expires: Option<u16>,
    #[serde(default)]
    submerges: bool,
    /// An element by name.
    #[serde(default)]
    cleared_by: Option<String>,
    /// An element by name.
    #[serde(default)]
    doubles: Option<String>,
    #[serde(default)]
    damage_shift: u8,
    #[serde(default)]
    unbreakable: bool,
    #[serde(default)]
    traps: bool,
    /// By the direction of the move, the steps tried in turn.
    #[serde(default)]
    carries_by_move: Option<Vec<Vec<SlideStep>>>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct SlideStep {
    dx: i8,
    dy: i8,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct MendSection {
    normal: u16,
    battle_mode_1: u16,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct StepSection {
    grounded: [PanelCondition; 2],
    floor_free: [PanelCondition; 2],
}

impl StepSection {
    fn rules(self) -> StepRuleSet {
        StepRuleSet { grounded: self.grounded, floor_free: self.floor_free }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelsSection {
    types: BTreeMap<String, PanelTypeSection>,
    mend: MendSection,
    start_visible: [[bool; 8]; 5],
    front_edges: [[bool; 8]; 5],
    /// The game's panel types by its own numbers (names).
    numbers: Vec<String>,
    /// The types the engine's own code needs, by name.
    roles: PanelRolesSection,
    step: StepSection,
    dash_step: StepSection,
    any_side_step: StepSection,
    reservations: super::rules::Reservations,
    type_mask: u32,
    #[serde(default = "default_occupied_mask")]
    occupied_mask: u32,
    #[serde(default)]
    cycle: Option<u32>,
    #[serde(default)]
    drawn: super::rules::PanelDrawn,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelRolesSection {
    missing: String,
    broken: String,
    cracked: String,
    normal: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReactionsSection {
    push: [SlideVector; 10],
    push_reading: super::rules::PushReading,
    #[serde(default)]
    hit_modifier: super::rules::HitModifierMode,
    hit_test: super::rules::HitTest,
    obstacle_slide_bounds: bool,
    #[serde(default)]
    obstacle_slide_enters_bodies: bool,
    #[serde(default)]
    slide_rows: Option<[SlideVector; 6]>,
    move_direction: super::rules::MoveDirection,
    bubble_bob: [i8; 32],
    slide_speed: super::rules::SlideSpeed,
    overlay_restart: super::rules::OverlayRestart,
    stance_counter: super::rules::StanceCounter,
    trap_counter: super::rules::StanceCounter,
    idle_entry_counter: bool,
    dead_player: super::rules::DeadPlayer,
    attack_end_lockout: super::rules::AttackEndLockout,
    #[serde(default)]
    idle_action_priority: super::rules::IdleActionPriority,
    request_clears: super::rules::RequestClears,
    status_end: super::rules::StatusEnd,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MathSection {
    sine: Vec<i16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomScreenSection {
    slots: Vec<SlotSection>,
    #[serde(default)]
    add_mode: super::custom::AddMode,
    #[serde(default)]
    ok_down_requires_empty_selection: super::rules::RuleExtension<bool>,
    // (The neighbors' scans: a screen whose slots list their moves has
    // none.)
    #[serde(default)]
    left_scan_top: Vec<u8>,
    #[serde(default)]
    left_scan_bottom: Vec<u8>,
    #[serde(default)]
    right_scan_top: Vec<u8>,
    #[serde(default)]
    right_scan_bottom: Vec<u8>,
    #[serde(default)]
    left_scan_start: Vec<u8>,
    #[serde(default)]
    right_scan_start: Vec<u8>,
    /// (None listed: a re-deal keeps none, whatever the hand.)
    #[serde(default)]
    redeal_kept: Vec<u8>,
    emblem_at_window_return: bool,
    chatbox_commands_wait_for_text: bool,
    talking_characters: super::custom::TalkingCharacters,
    first_choosing_tick_reads_keys: bool,
    run_message_at_key: bool,
    invalid_picks: super::custom::InvalidPicks,
    special_codes: super::custom::SpecialCodes,
    program_advances: super::custom::ProgramAdvanceRules,
    modifier_passes_regular: bool,
    #[serde(default = "default_true")]
    giga_holdback: bool,
    status_until: super::custom::StatusUntil,
    hover: HoverSection,
    restore_players: Vec<u8>,
    gauge_empties_at_open: bool,
    fades_clear_at_ok: bool,
    cursor_after_leaving: bool,
    frame_counts_first: bool,
    states_in_choosing: bool,
    chatbox_end_clears_tiles: bool,
    chatbox_character_ends_tick: bool,
    variable_damage_shows: super::custom::VariableDamageShows,
    /// (A screen without one: none.)
    #[serde(default)]
    form_list: Option<super::custom::FormListRules>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HoverSection {
    runs: super::custom::HoverRuns,
    to_dark: Vec<RampTick>,
    to_clear: Vec<RampTick>,
    players: [u8; 2],
    sound: super::custom::HoverSound,
}

/// A tick of the hover's ramp: its two volumes, or none (`{}`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RampTick {
    #[serde(default)]
    music: Option<u16>,
    #[serde(default)]
    screen: Option<u16>,
}

impl HoverSection {
    fn rules(self, at: &str) -> Result<super::custom::HoverRules, String> {
        let ramp = |ticks: Vec<RampTick>, name: &str| -> Result<Vec<Option<[u16; 2]>>, String> {
            if ticks.is_empty() {
                return Err(format!("{at}: hover.{name}: a ramp has a tick at least"));
            }
            ticks
                .into_iter()
                .map(|t| match (t.music, t.screen) {
                    (Some(m), Some(s)) => Ok(Some([m, s])),
                    (None, None) => Ok(None),
                    _ => Err(format!("{at}: hover.{name}: a tick sets both volumes (`music`, `screen`) or neither (`{{}}`)")),
                })
                .collect()
        };
        if let super::custom::HoverSound::FromOpening { every: 0 } | super::custom::HoverSound::WhileDark { every: 0 } = self.sound {
            return Err(format!("{at}: hover.sound: `every` is a tick at least"));
        }
        Ok(super::custom::HoverRules {
            runs: self.runs,
            to_dark: ramp(self.to_dark, "to_dark")?,
            to_clear: ramp(self.to_clear, "to_clear")?,
            players: self.players,
            sound: self.sound,
        })
    }
}

/// A slot of the section: its kind, and its neighbors (`vertical`, `left`,
/// `right`, the screen's neighbors model) or its keys and their moves
/// (`keys`, `up`, `down`, `left`, `right`: lists of slots).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SlotSection {
    kind: TemplateSlot,
    #[serde(default)]
    vertical: Option<u8>,
    #[serde(default)]
    left: Option<Neighbor>,
    #[serde(default)]
    right: Option<Neighbor>,
    #[serde(default)]
    keys: Option<Vec<super::custom::ScreenKey>>,
    #[serde(default)]
    up: Option<Vec<u8>>,
    #[serde(default)]
    down: Option<Vec<u8>>,
}

/// A slot's neighbor: one slot (the neighbors model), or the slots a key
/// goes to (the first that is there).
#[derive(Deserialize)]
#[serde(untagged)]
enum Neighbor {
    Slot(u8),
    Candidates(Vec<u8>),
}

impl SlotSection {
    /// The slot as the layout keeps it: a slot with `keys` lists its moves,
    /// one without names its neighbors.
    fn layout(self, slot_count: u8, at: &str) -> Result<SlotLayout, String> {
        let moves = match self.keys {
            Some(keys) => {
                if self.vertical.is_some() {
                    return Err(format!("{at}: a slot that lists its keys goes UP and DOWN by `up` and `down`, not `vertical`"));
                }
                let list = |n: Option<Neighbor>, name: &str| match n {
                    None => Ok(Vec::new()),
                    Some(Neighbor::Candidates(v)) => Ok(v),
                    Some(Neighbor::Slot(_)) => Err(format!("{at}: a slot that lists its keys states `{name}` as a list of slots")),
                };
                let (left, right) = (list(self.left, "left")?, list(self.right, "right")?);
                let moves = SlotMoves::Candidates { keys, up: self.up.unwrap_or_default(), down: self.down.unwrap_or_default(), left, right };
                if let SlotMoves::Candidates { up, down, left, right, .. } = &moves
                    && up.iter().chain(down).chain(left).chain(right).any(|&s| s >= slot_count)
                {
                    return Err(format!("{at}: a move goes to a slot of 0 to {}", slot_count - 1));
                }
                moves
            }
            None => {
                if self.up.is_some() || self.down.is_some() {
                    return Err(format!("{at}: `up` and `down` go with `keys` (a slot that lists its keys)"));
                }
                let slot = |n: Option<Neighbor>, name: &str| match n {
                    Some(Neighbor::Slot(s)) => Ok(s),
                    _ => Err(format!("{at}: missing field `{name}` (a slot's neighbor, a slot number)")),
                };
                let vertical = self.vertical.ok_or_else(|| format!("{at}: missing field `vertical`"))?;
                SlotMoves::Neighbors { vertical, left: slot(self.left, "left")?, right: slot(self.right, "right")? }
            }
        };
        Ok(SlotLayout { kind: self.kind, moves })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BusterSection {
    recovery: Vec<[u8; 6]>,
    empty_hand: EmptyHandChip,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BannersSection {
    #[serde(default)]
    holding: Vec<BannerId>,
}

fn default_true() -> bool {
    true
}

fn default_mercy_flash_ticks() -> u16 {
    120
}

fn default_occupied_mask() -> u32 {
    crate::field::pflags::OCCUPIED
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusSection {
    hp_drain: super::rules::HpDrainRule,
    custom_drain: super::rules::CustomDrainRule,
    form_tick: bool,
    form_keeps_back_special: bool,
    flash_hides_on_clear: bool,
    #[serde(default)]
    invis_hides_from_opponent: bool,
    #[serde(default = "default_mercy_flash_ticks")]
    mercy_flash_ticks: u16,
    #[serde(default)]
    mercy_white_flash_ticks: u16,
    #[serde(default = "default_true")]
    flinch_restarts: bool,
    /// The status word a navi without collision data reads as.
    missing_collision_status: u32,
    reactions: super::rules::Reactions,
    reaction_actions: super::rules::ReactionActions,
    drag: super::rules::DragRule,
    bugs_before_drain: bool,
    no_charge_drive: bool,
    hp_loss: super::rules::HpLoss,
    hit_sound: super::rules::HitSound,
    barrier: super::rules::BarrierTick,
    anti_traps: super::rules::AntiTraps,
    chip_destruction: super::rules::ChipDestruction,
    #[serde(default)]
    navi_status_immune_effect: Option<u32>,
    #[serde(default = "default_true")]
    pierce_ends_flash: bool,
    #[serde(default)]
    paralyze_clears_flash: bool,
    #[serde(default)]
    freeze_mash: Option<super::rules::FreezeMash>,
    #[serde(default)]
    iron_body_divisor: super::rules::RuleExtension<Option<std::num::NonZeroU8>>,
    #[serde(default = "default_true")]
    hit_ends_submerged: bool,
    #[serde(default)]
    direct_damage_judged: bool,
    emotion: super::rules::EmotionRules,
    #[serde(default = "default_true")]
    counter_hits: bool,
    form_break: super::FormBreak,
    weakness_hit_breaks_form: bool,
    weakness_mark: super::rules::WeaknessMark,
    paused_navi: super::rules::PausedNavi,
    timers_while_paused: bool,
    idle_stands: bool,
    idle_asks_controller: bool,
    link_body_damage: Option<super::rules::LinkBodyDamage>,
    #[serde(default = "super::rules::default_link_body_hit_mod")]
    link_body_hit_mod: u8,
}

/// The `fresh_stats` section but its weapon (`mode9_a`, a definition) and
/// the game's own stats (by the rules' `stats`): the rules' [`link`] gives
/// those.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FreshStatsSection {
    reg_up: u8,
    custom_level: u8,
    mood: u8,
}

/// The engine's fields of the `fresh_stats` section; the rest are the
/// game's own stats.
const FRESH_STATS: [&str; 4] = ["reg_up", "custom_level", "mood", "mode9_a"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkPickSection {
    first_round_stages: usize,
    #[serde(default)]
    single_battle_stages: super::rules::RuleExtension<Option<std::num::NonZeroUsize>>,
}

/// The names the elements section uses for the weakness table's rows.
const ELEMENT_NAMES: [&str; 6] = ["null", "fire", "aqua", "elec", "wood", "drain"];

/// The rule sections rules may name, by field (the engine's
/// schemas).
pub(crate) const SECTIONS: &[&str] = &[
    "banners",
    "buster",
    "chip_use",
    "custom_screen",
    "effects",
    "elements",
    "flow",
    "fresh_stats",
    "link_pick",
    "math",
    "panels",
    "pools",
    "reactions",
    "status",
];

/// The rule sections the rules state, whatever else they do: those with a
/// rule that has no neutral value (a choice between games' behaviors, a
/// size, a speed). The engine has no game's to fall back on.
pub(crate) const REQUIRED: &[&str] =
    &["chip_use", "custom_screen", "effects", "flow", "fresh_stats", "link_pick", "panels", "pools", "reactions", "status"];

/// What is stated of the rules, by section: a rules' sections, over
/// the content's Rust tables when it has them.
#[derive(Default)]
struct Stated {
    elements: Option<([[u8; 6]; 6], ChipFamilies, Vec<SecondaryElements>)>,
    panels: Option<PanelRules>,
    reactions: Option<ReactionsSection>,
    sine: Option<Vec<i16>>,
    pools: Option<PoolSizes>,
    custom_screen: Option<CustomScreenLayout>,
    buster: Option<BusterSection>,
    holding_banners: Option<Vec<BannerId>>,
    status: Option<StatusSection>,
    chip_use: Option<super::rules::ChipUseRules>,
    flow: Option<super::rules::FlowRules>,
    effects: Option<super::rules::EffectsRules>,
    fresh_stats: Option<super::rules::FreshStatsRules>,
    link_pick: Option<LinkPickSection>,
}

impl Stated {
    /// Every section, as Rust tables state it.
    fn of(r: &Rules) -> Stated {
        Stated {
            elements: Some((r.element_weakness, r.chip_families.clone(), r.family_elements.clone())),
            panels: Some(r.panels.clone()),
            reactions: Some(ReactionsSection {
                push: r.push_vectors,
                push_reading: r.push_reading.clone(),
                hit_modifier: r.hit_modifier.clone(),
                hit_test: r.hit_test,
                obstacle_slide_bounds: r.obstacle_slide_bounds,
                obstacle_slide_enters_bodies: r.obstacle_slide_enters_bodies,
                slide_rows: r.slide_rows,
                move_direction: r.move_direction,
                bubble_bob: r.bubble_bob,
                slide_speed: r.slide_speed,
                overlay_restart: r.overlay_restart,
                stance_counter: r.stance_counter,
                trap_counter: r.trap_counter,
                idle_entry_counter: r.idle_entry_counter,
                dead_player: r.dead_player,
                attack_end_lockout: r.attack_end_lockout,
                idle_action_priority: r.idle_action_priority,
                request_clears: r.request_clears,
                status_end: r.status_end,
            }),
            sine: Some(r.sine.clone()),
            pools: Some(r.pools),
            custom_screen: Some(r.custom_screen.clone()),
            buster: Some(BusterSection { recovery: r.buster_recovery.clone(), empty_hand: r.empty_hand }),
            holding_banners: Some(r.holding_banners.clone()),
            status: Some(StatusSection {
                hp_drain: r.hp_drain,
                custom_drain: r.custom_drain,
                form_tick: r.form_tick,
                form_keeps_back_special: r.form_keeps_back_special,
                flash_hides_on_clear: r.flash_hides_on_clear,
                invis_hides_from_opponent: r.invis_hides_from_opponent,
                mercy_flash_ticks: r.mercy_flash_ticks,
                mercy_white_flash_ticks: r.mercy_white_flash_ticks,
                flinch_restarts: r.flinch_restarts,
                missing_collision_status: r.missing_collision_status.0,
                reactions: r.reactions,
                reaction_actions: r.reaction_actions,
                drag: r.drag,
                bugs_before_drain: r.intake.bugs_before_drain,
                no_charge_drive: r.intake.no_charge_drive,
                hp_loss: r.intake.hp_loss,
                hit_sound: r.intake.hit_sound,
                barrier: r.intake.barrier.clone(),
                anti_traps: r.intake.anti_traps,
                chip_destruction: r.intake.chip_destruction,
                navi_status_immune_effect: r.intake.navi_status_immune_effect,
                pierce_ends_flash: r.intake.pierce_ends_flash,
                paralyze_clears_flash: r.intake.paralyze_clears_flash,
                freeze_mash: r.intake.freeze_mash,
                iron_body_divisor: r.intake.iron_body_divisor,
                hit_ends_submerged: r.intake.hit_ends_submerged,
                direct_damage_judged: r.intake.direct_damage_judged,
                emotion: r.emotion.clone(),
                counter_hits: r.counter_hits,
                form_break: r.form_break,
                weakness_hit_breaks_form: r.weakness_hit_breaks_form,
                weakness_mark: r.weakness_mark,
                paused_navi: r.paused_navi,
                timers_while_paused: r.status_timers_while_paused,
                idle_stands: r.idle_stands,
                idle_asks_controller: r.idle_asks_controller,
                link_body_damage: r.link_body_damage,
                link_body_hit_mod: r.link_body_hit_mod,
            }),
            chip_use: Some(r.chip_use),
            flow: Some(r.flow),
            link_pick: Some(LinkPickSection {
                first_round_stages: r.link_pick.first_round_stages,
                single_battle_stages: r.link_pick.single_battle_stages,
            }),
            effects: Some(r.effects.clone()),
            fresh_stats: Some(r.fresh_stats),
        }
    }

    /// The rules: every section of [`REQUIRED`] stated (else an error at
    /// `at` that names the first one that isn't), the others' tables empty
    /// where nothing states them.
    fn rules(self, at: &str) -> Result<Rules, ContentError> {
        let missing = |name: &str| {
            ContentError::new(format!(
                "{at}: it states no `{name}` section: the rules state every rule of their game ({}), and the engine has no game's rules of its own",
                REQUIRED.join(", ")
            ))
        };
        let chip_use = self.chip_use.ok_or_else(|| missing("chip_use"))?;
        let custom_screen = self.custom_screen.ok_or_else(|| missing("custom_screen"))?;
        let effects = self.effects.ok_or_else(|| missing("effects"))?;
        let flow = self.flow.ok_or_else(|| missing("flow"))?;
        let link_pick = self.link_pick.ok_or_else(|| missing("link_pick"))?;
        let fresh_stats = self.fresh_stats.ok_or_else(|| missing("fresh_stats"))?;
        let panels = self.panels.ok_or_else(|| missing("panels"))?;
        let pools = self.pools.ok_or_else(|| missing("pools"))?;
        let reactions = self.reactions.ok_or_else(|| missing("reactions"))?;
        let status = self.status.ok_or_else(|| missing("status"))?;
        let (element_weakness, chip_families, family_elements) = self.elements.unwrap_or_default();
        let buster = self.buster.unwrap_or(BusterSection { recovery: Vec::new(), empty_hand: EmptyHandChip::default() });
        Ok(Rules {
            element_weakness,
            chip_families,
            family_elements,
            panels,
            holding_banners: self.holding_banners.unwrap_or_default(),
            hp_drain: status.hp_drain,
            custom_drain: status.custom_drain,
            form_tick: status.form_tick,
            form_keeps_back_special: status.form_keeps_back_special,
            flash_hides_on_clear: status.flash_hides_on_clear,
            invis_hides_from_opponent: status.invis_hides_from_opponent,
            mercy_flash_ticks: status.mercy_flash_ticks,
            mercy_white_flash_ticks: status.mercy_white_flash_ticks,
            flinch_restarts: status.flinch_restarts,
            missing_collision_status: super::rules::MissingCollisionStatus(status.missing_collision_status),
            reactions: status.reactions,
            reaction_actions: status.reaction_actions,
            drag: status.drag,
            emotion: status.emotion,
            counter_hits: status.counter_hits,
            form_break: status.form_break,
            weakness_hit_breaks_form: status.weakness_hit_breaks_form,
            weakness_mark: status.weakness_mark,
            paused_navi: status.paused_navi,
            status_timers_while_paused: status.timers_while_paused,
            idle_stands: status.idle_stands,
            idle_asks_controller: status.idle_asks_controller,
            link_body_damage: status.link_body_damage,
            link_body_hit_mod: status.link_body_hit_mod,
            intake: super::rules::IntakeRules {
                bugs_before_drain: status.bugs_before_drain,
                no_charge_drive: status.no_charge_drive,
                hp_loss: status.hp_loss,
                hit_sound: status.hit_sound,
                barrier: status.barrier,
                anti_traps: status.anti_traps,
                chip_destruction: status.chip_destruction,
                navi_status_immune_effect: status.navi_status_immune_effect,
                pierce_ends_flash: status.pierce_ends_flash,
                paralyze_clears_flash: status.paralyze_clears_flash,
                freeze_mash: status.freeze_mash,
                iron_body_divisor: status.iron_body_divisor,
                hit_ends_submerged: status.hit_ends_submerged,
                direct_damage_judged: status.direct_damage_judged,
            },
            empty_hand: buster.empty_hand,
            buster_recovery: buster.recovery,
            // (Its stages are `link`'s to resolve.)
            link_pick: super::rules::LinkPick {
                stages: Vec::new(),
                first_round_stages: link_pick.first_round_stages,
                single_battle_stages: link_pick.single_battle_stages,
                match_stages: Vec::new(),
                legacy_stages: Default::default(),
                pools: Vec::new(),
            },
            sine: self.sine.unwrap_or_default(),
            push_vectors: reactions.push,
            push_reading: reactions.push_reading,
            hit_modifier: reactions.hit_modifier,
            hit_test: reactions.hit_test,
            obstacle_slide_bounds: reactions.obstacle_slide_bounds,
            obstacle_slide_enters_bodies: reactions.obstacle_slide_enters_bodies,
            slide_rows: reactions.slide_rows,
            move_direction: reactions.move_direction,
            slide_speed: reactions.slide_speed,
            overlay_restart: reactions.overlay_restart,
            stance_counter: reactions.stance_counter,
            trap_counter: reactions.trap_counter,
            idle_entry_counter: reactions.idle_entry_counter,
            dead_player: reactions.dead_player,
            attack_end_lockout: reactions.attack_end_lockout,
            idle_action_priority: reactions.idle_action_priority,
            request_clears: reactions.request_clears,
            status_end: reactions.status_end,
            bubble_bob: reactions.bubble_bob,
            flow,
            effects,
            chip_use,
            fresh_stats,
            custom_screen,
            pools,
        })
    }
}

/// The content's rules: what its rules state over its Rust tables
/// (`base`), if it has either. Rules that leaves out a section of
/// [`REQUIRED`] that no Rust table states, or a field of one, is an error
/// naming it. Without rules, the Rust tables alone; without either, a
/// game pack (`game`) is an error too, and modules of no game have no
/// rules (a test's: no battle can be made of them).
fn rules(base: Option<&Rules>, game: Option<&str>, r: &SpecReader, definitions: &Definitions) -> Result<Option<Rules>, ContentError> {
    let Some(d) = super::defs::rules_definition(definitions) else {
        return match (base, game) {
            (None, Some(game)) => Err(ContentError::new(format!(
                "{game}/{}.luau: game pack {game} defines no rules (its root's `rules`, its rules/init.luau): a game states its rules, and the engine has no game's rules of its own",
                saito_content_api::packs::INIT
            ))),
            _ => Ok(base.cloned()),
        };
    };
    let mut stated = base.map(Stated::of).unwrap_or_default();
    let at = format!("{}.luau: rules", saito_content_api::keys::module_path(&d.module));
    if let Data::Map(fields) = &d.spec {
        for (field, spec) in fields {
            let DataKey::Str(name) = field else { continue };
            if SECTIONS.contains(&name.as_str()) {
                section(&mut stated, name, spec, &format!("{at}: {name}"), r)?;
            }
        }
    }
    stated.rules(&at).map(Some)
}

/// Section `name` (`spec`, at `at`) into what is stated.
fn section(stated: &mut Stated, name: &str, spec: &Data, at: &str, r: &SpecReader) -> Result<(), ContentError> {
    {
        let at = at.to_string();
        let e = |m: String| ContentError::new(m);
        match name {
            "elements" => {
                let s: ElementsSection = r.read(spec, &at).map_err(e)?;
                let mut weakness = [[0u8; 6]; 6];
                for (name, row) in &s.weakness {
                    let i = ELEMENT_NAMES
                        .iter()
                        .position(|n| n == name)
                        .ok_or_else(|| e(format!("{at}: weakness.{name} is not an element")))?;
                    weakness[i] = *row;
                }
                let mut by_number: Vec<(String, ChipFamily)> = s.families.iter().map(|(n, &f)| (n.clone(), ChipFamily(f))).collect();
                by_number.sort_by_key(|&(_, f)| f);
                if let Some(w) = by_number.windows(2).find(|w| w[0].1 == w[1].1) {
                    return Err(e(format!("{at}: families.{} and families.{} are both {}", w[0].0, w[1].0, w[0].1.0)));
                }
                let non_elemental = by_number
                    .iter()
                    .find(|(n, _)| *n == s.non_elemental)
                    .map(|&(_, f)| f)
                    .ok_or_else(|| e(format!("{at}: non_elemental {:?} is none of the families", s.non_elemental)))?;
                let chip_families = ChipFamilies { families: by_number, non_elemental };
                let mut families = vec![SecondaryElements::default(); chip_families.families.last().map_or(0, |&(_, f)| f.0 as usize + 1)];
                for (name, bits) in &s.family_elements {
                    let f = chip_families.by_name(name).ok_or_else(|| e(format!("{at}: family_elements.{name} is none of the families")))?;
                    families[f.0 as usize] = *bits;
                }
                stated.elements = Some((weakness, chip_families, families));
            }
            "panels" => {
                // (The types' hooks are functions, which the rules'
                // definition holds: `RulesDef::panel_hook`.)
                let mut spec = spec.clone();
                if let Data::Map(fields) = &mut spec
                    && let Some((_, Data::Map(types))) = fields.iter_mut().find(|(k, _)| matches!(k, DataKey::Str(s) if s == "types"))
                {
                    let hooks: Vec<&str> = saito_content_api::PanelHook::ALL.iter().map(|h| h.name()).collect();
                    for (_, t) in types.iter_mut() {
                        super::reader::strip(t, &hooks);
                    }
                }
                let s: PanelsSection = r.read(&spec, &at).map_err(e)?;
                // The game's types, by its numbers (docs/design/exe5-map.md
                // §15.3 item 1): EXE6's 13, EXE5's 11, EXE4's 12.
                let mut types = Vec::with_capacity(s.numbers.len());
                for (n, name) in s.numbers.iter().enumerate() {
                    if s.numbers[..n].contains(name) {
                        return Err(e(format!("{at}: numbers names {name:?} twice")));
                    }
                    let rule = s.types.get(name).ok_or_else(|| e(format!("{at}: numbers names {name:?}, which types doesn't state")))?;
                    let element = |field: &str, v: &Option<String>| -> Result<Option<u8>, ContentError> {
                        match v {
                            Some(element) => Ok(Some(
                                ELEMENT_NAMES
                                    .iter()
                                    .position(|n| n == element)
                                    .ok_or_else(|| e(format!("{at}.types.{name}.{field}: {element:?} is not an element")))?
                                    as u8,
                            )),
                            None => Ok(None),
                        }
                    };
                    let cleared_by = element("cleared_by", &rule.cleared_by)?;
                    let doubles = element("doubles", &rule.doubles)?;
                    let carries_by_move = match &rule.carries_by_move {
                        Some(by_direction) => {
                            if by_direction.len() != 6 || by_direction.iter().any(|tries| tries.len() > 4) {
                                return Err(e(format!(
                                    "{at}.types.{name}.carries_by_move: six directions (none, up, down, back, forward, other), four steps or fewer each"
                                )));
                            }
                            let mut s = PanelSlide::default();
                            for (d, tries) in by_direction.iter().enumerate() {
                                for (i, step) in tries.iter().enumerate() {
                                    s.tries[d][i] = Some((step.dx, step.dy));
                                }
                            }
                            Some(s)
                        }
                        None => None,
                    };
                    types.push(PanelTypeRule {
                        flags: rule.flags,
                        carries: rule.carries,
                        trail_sound: rule.trail_sound.map(crate::sound::SoundId),
                        expires: rule.expires,
                        submerges: rule.submerges,
                        carries_by_move,
                        cleared_by,
                        doubles,
                        damage_shift: rule.damage_shift,
                        unbreakable: rule.unbreakable,
                        traps: rule.traps,
                    });
                }
                if types.len() > 16 {
                    return Err(e(format!("{at}: numbers names {} types; a panel's flags word holds 16", types.len())));
                }
                if let Some(unnumbered) = s.types.keys().find(|k| !s.numbers.contains(k)) {
                    return Err(e(format!("{at}: types states {unnumbered:?}, which numbers doesn't number")));
                }
                let role = |role: &str, name: &str| {
                    s.numbers
                        .iter()
                        .position(|n| n == name)
                        .map(|i| crate::field::PanelType(i as u8))
                        .ok_or_else(|| e(format!("{at}: roles.{role} names {name:?}, none of its types")))
                };
                let roles = super::rules::PanelRoles {
                    missing: role("missing", &s.roles.missing)?,
                    broken: role("broken", &s.roles.broken)?,
                    cracked: role("cracked", &s.roles.cracked)?,
                    normal: role("normal", &s.roles.normal)?,
                };
                let names = s.numbers.clone();
                stated.panels = Some(PanelRules {
                    types,
                    cycle: s.cycle,
                    names,
                    roles,
                    start_visible: s.start_visible,
                    front_edges: s.front_edges,
                    step: s.step.rules(),
                    dash_step: s.dash_step.rules(),
                    any_side_step: s.any_side_step.rules(),
                    mend: s.mend.normal,
                    mend_in_battle_mode_1: s.mend.battle_mode_1,
                    reservations: s.reservations,
                    type_mask: s.type_mask,
                    occupied_mask: s.occupied_mask,
                    drawn: s.drawn,
                });
            }
            "reactions" => stated.reactions = Some(r.read(spec, &at).map_err(e)?),
            "math" => stated.sine = Some(r.read::<MathSection>(spec, &at).map_err(e)?.sine),
            "pools" => {
                let s: PoolSizes = r.read(spec, &at).map_err(e)?;
                if s.slots().iter().any(|&n| n == 0 || n as usize > crate::object::SLOTS) {
                    return Err(e(format!("{at}: a pool holds 1 to {} objects", crate::object::SLOTS)));
                }
                stated.pools = Some(s);
            }
            "custom_screen" => {
                let s: CustomScreenSection = r.read(spec, &at).map_err(e)?;
                let slot_count = s.slots.len();
                if slot_count != 12 && slot_count != super::custom::MAX_CUSTOM_SLOTS {
                    return Err(e(format!("{at}: slots must have 12 or {} entries, got {slot_count}", super::custom::MAX_CUSTOM_SLOTS)));
                }
                if let Some(list) = &s.form_list {
                    if list.opens_from.iter().any(|&slot| slot >= 12) || list.opening == 0 || list.closing == 0 {
                        return Err(e(format!("{at}: form_list opens from slots 0 to 11, and opens and closes in a tick at least")));
                    }
                }
                if s.talking_characters.only.is_some() == s.talking_characters.all_but.is_some() {
                    return Err(e(format!("{at}: talking_characters states `only` or `all_but`, one of the two")));
                }
                let mut slots = Vec::with_capacity(super::custom::MAX_CUSTOM_SLOTS);
                for (i, slot) in s.slots.into_iter().enumerate() {
                    slots.push(slot.layout(slot_count as u8, &format!("{at}.slots[{}]", i + 1)).map_err(e)?);
                }
                let neighbors = slots.iter().filter(|s| s.moves.neighbors().is_some()).count();
                if neighbors != 0 && neighbors != slots.len() {
                    return Err(e(format!("{at}: every slot names its neighbors, or every one lists its keys")));
                }
                if neighbors == 0 && [&s.left_scan_top, &s.left_scan_bottom, &s.right_scan_top, &s.right_scan_bottom].iter().any(|l| !l.is_empty()) {
                    return Err(e(format!("{at}: the neighbors' scans go with slots that name their neighbors")));
                }
                let pad_slot = if neighbors == 0 {
                    SlotLayout {
                        kind: TemplateSlot::Hidden,
                        moves: SlotMoves::Candidates { keys: Vec::new(), up: Vec::new(), down: Vec::new(), left: Vec::new(), right: Vec::new() },
                    }
                } else {
                    SlotLayout { kind: TemplateSlot::Hidden, moves: SlotMoves::Neighbors { vertical: 0, left: 0, right: 0 } }
                };
                while slots.len() < super::custom::MAX_CUSTOM_SLOTS {
                    slots.push(pad_slot.clone());
                }
                let scan_starts = |v: Vec<u8>, field: &str| -> Result<[u8; super::custom::MAX_CUSTOM_SLOTS], ContentError> {
                    if !v.is_empty() && v.len() != slot_count {
                        return Err(e(format!("{at}: {field} must be empty or have {slot_count} entries")));
                    }
                    let mut out = [0u8; super::custom::MAX_CUSTOM_SLOTS];
                    for (dst, src) in out.iter_mut().zip(v) {
                        *dst = src;
                    }
                    Ok(out)
                };
                let left_scan_start = scan_starts(s.left_scan_start, "left_scan_start")?;
                let right_scan_start = scan_starts(s.right_scan_start, "right_scan_start")?;
                stated.custom_screen = Some(CustomScreenLayout {
                    slots: slots.try_into().unwrap_or_else(|_| unreachable!("seventeen slots")),
                    add_mode: s.add_mode,
                    ok_down_requires_empty_selection: s.ok_down_requires_empty_selection,
                    first_choosing_tick_reads_keys: s.first_choosing_tick_reads_keys,
                    run_message_at_key: s.run_message_at_key,
                    invalid_picks: s.invalid_picks,
                    special_codes: s.special_codes,
                    program_advances: s.program_advances,
                    modifier_passes_regular: s.modifier_passes_regular,
                    giga_holdback: s.giga_holdback,
                    status_until: s.status_until,
                    hover: s.hover.rules(&at).map_err(e)?,
                    restore_players: s.restore_players,
                    gauge_empties_at_open: s.gauge_empties_at_open,
                    fades_clear_at_ok: s.fades_clear_at_ok,
                    cursor_after_leaving: s.cursor_after_leaving,
                    frame_counts_first: s.frame_counts_first,
                    states_in_choosing: s.states_in_choosing,
                    chatbox_end_clears_tiles: s.chatbox_end_clears_tiles,
                    chatbox_character_ends_tick: s.chatbox_character_ends_tick,
                    variable_damage_shows: s.variable_damage_shows,
                    left_scan_top: s.left_scan_top,
                    left_scan_bottom: s.left_scan_bottom,
                    right_scan_top: s.right_scan_top,
                    right_scan_bottom: s.right_scan_bottom,
                    left_scan_start,
                    right_scan_start,
                    redeal_kept: s.redeal_kept,
                    emblem_at_window_return: s.emblem_at_window_return,
                    chatbox_commands_wait_for_text: s.chatbox_commands_wait_for_text,
                    talking_characters: s.talking_characters,
                    form_list: s.form_list,
                });
            }
            "buster" => stated.buster = Some(r.read(spec, &at).map_err(e)?),
            "banners" => stated.holding_banners = Some(r.read::<BannersSection>(spec, &at).map_err(e)?.holding),
            "status" => stated.status = Some(r.read(spec, &at).map_err(e)?),
            "chip_use" => stated.chip_use = Some(r.read(spec, &at).map_err(e)?),
            "flow" => stated.flow = Some(r.read(spec, &at).map_err(e)?),
            "link_pick" => {
                // (Its stages are definitions, which `link` resolves once
                // they have their handles; stated all the same. Both
                // fields are asked for here: a section with one alone
                // reads as an empty table once the stages are out.)
                for field in ["stages", "first_round_stages", "match_stages"] {
                    if matches!(spec.field(field), Data::Nil) {
                        return Err(e(format!("{at}: missing field `{field}`")));
                    }
                }
                let mut data = spec.clone();
                super::reader::strip(&mut data, &["stages", "match_stages", "legacy_stages", "pools"]);
                stated.link_pick = Some(r.read(&data, &at).map_err(e)?);
            }
            "effects" => stated.effects = Some(r.read(spec, &at).map_err(e)?),
            "fresh_stats" => {
                // (Its weapon is a definition, which `link` resolves once
                // the definitions have their handles.)
                let mut data = spec.clone();
                let own: Vec<String> = match spec {
                    Data::Map(entries) => entries.iter().map(|(k, _)| k.to_string()).filter(|k| !FRESH_STATS.contains(&k.as_str())).collect(),
                    _ => Vec::new(),
                };
                let own: Vec<&str> = own.iter().map(String::as_str).collect();
                super::reader::strip(&mut data, &own);
                super::reader::strip(&mut data, &["mode9_a"]);
                let s: FreshStatsSection = r.read(&data, &at).map_err(e)?;
                stated.fresh_stats = Some(super::rules::FreshStatsRules {
                    reg_up: s.reg_up,
                    custom_level: s.custom_level,
                    mood: s.mood,
                    stats: Default::default(),
                    mode9_a: None,
                });
            }
            other => return Err(e(format!("{at}: the engine has no rule section `{other}` ({})", SECTIONS.join(", ")))),
        }
    }
    Ok(())
}

/// The content's rules (`Content::rules`): what its rules state, over
/// its Rust tables when it has them.
pub fn build(content: &mut Content, definitions: &Definitions) -> Result<(), ContentError> {
    let r = SpecReader::new(&content.assets, definitions);
    let games = content.scripts.games();
    let rules = rules(content.base_rules.as_ref(), games.first().map(String::as_str), &r, definitions)?;
    content.rules = rules;
    Ok(())
}

/// The rules' references to definitions, once those have their handles
/// (`Defs::build`): the fresh stats' `mode9_a`, a weapon, and the link
/// pick's `stages`. Rules that states no `fresh_stats` section (a
/// test's, whose rules are Rust tables) keeps what the tables have.
pub fn link(content: &mut Content) -> Result<(), ContentError> {
    let Some(d) = super::defs::rules_definition(&content.defs.definitions) else { return Ok(()) };
    let path = saito_content_api::keys::module_path(&d.module);
    // A section's list of stages (`link_pick.stages`, `link_pick.match_stages`),
    // resolved: none where it states none.
    let stages_of = |content: &Content, field: &str| -> Result<Option<Vec<saito_content_api::StageHandle>>, ContentError> {
        let at = format!("{path}.luau: rules: link_pick.{field}");
        let items: &[Data] = match d.spec.field("link_pick").field(field) {
            Data::Nil => return Ok(None),
            Data::List(items) => items,
            // (An empty table is an empty list.)
            Data::Map(entries) if entries.is_empty() => &[],
            other => return Err(ContentError::new(format!("{at}: a list of stages, not {other:?}"))),
        };
        let mut stages = Vec::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            let Data::Ref(saito_content_api::Registry::Stage, key) = item else {
                return Err(ContentError::new(format!("{at}[{}]: a stage (one of the root's `stages`), not {item:?}", i + 1)));
            };
            stages.push(content.defs.stage_by_key(key).ok_or_else(|| ContentError::new(format!("{at}[{}]: the content has no stage {key:?}", i + 1)))?);
        }
        Ok(Some(stages))
    };
    if let Some(mut named) = stages_of(content, "match_stages")? {
        named.sort();
        named.dedup();
        if let Some(rules) = content.rules.as_mut() {
            rules.link_pick.match_stages = named;
        }
    }
    if let Some(legacy) = stages_of(content, "legacy_stages")?
        && let Some(rules) = content.rules.as_mut()
    {
        rules.link_pick.set_legacy_stages(legacy);
    }
    match stages_of(content, "stages")? {
        None => {}
        Some(stages) => {
            if let Some(rules) = content.rules.as_mut() {
                // The first round's are some of them, and one at least where
                // there are any.
                let first = rules.link_pick.first_round_stages;
                if first > stages.len() || (first == 0) != stages.is_empty() {
                    return Err(ContentError::new(format!(
                        "{path}.luau: rules: link_pick.first_round_stages is {first}: how many of its {} stages, from the first, a set's first round picks among",
                        stages.len()
                    )));
                }
                let single = rules.link_pick.first_round_count(1);
                if single > stages.len() {
                    return Err(ContentError::new(format!(
                        "{path}.luau: rules: link_pick.single_battle_stages is {single}, but there are only {} stage entries",
                        stages.len()
                    )));
                }
                rules.link_pick.stages = stages;
            }
        }
    }
    match d.spec.field("link_pick").field("pools") {
        Data::Nil => {}
        Data::List(pool_items) => {
            let at = format!("{path}.luau: rules: link_pick.pools");
            let mut pools = Vec::with_capacity(pool_items.len());
            for (pi, pool) in pool_items.iter().enumerate() {
                let items: &[Data] = match pool {
                    Data::List(items) => items,
                    Data::Map(entries) if entries.is_empty() => &[],
                    other => return Err(ContentError::new(format!("{at}[{}]: a list of stages, not {other:?}", pi + 1))),
                };
                let mut resolved = Vec::with_capacity(items.len());
                for (si, item) in items.iter().enumerate() {
                    let Data::Ref(saito_content_api::Registry::Stage, key) = item else {
                        return Err(ContentError::new(format!(
                            "{at}[{}][{}]: a stage (one of the root's `stages`), not {item:?}",
                            pi + 1,
                            si + 1
                        )));
                    };
                    resolved.push(
                        content
                            .defs
                            .stage_by_key(key)
                            .ok_or_else(|| ContentError::new(format!("{at}[{}][{}]: the content has no stage {key:?}", pi + 1, si + 1)))?,
                    );
                }
                pools.push(resolved);
            }
            if let Some(rules) = content.rules.as_mut() {
                rules.link_pick.pools = pools;
            }
        }
        Data::Map(entries) if entries.is_empty() => {}
        other => {
            let at = format!("{path}.luau: rules: link_pick.pools");
            return Err(ContentError::new(format!("{at}: a list of stage lists, not {other:?}")));
        }
    }
    let section = d.spec.field("fresh_stats");
    // The game's own stats, fresh: a block of the rules' `stats`, with the
    // section's values of them.
    if let Some(rules_def) = content.defs.rules() {
        let id = rules_def.stats;
        let schema = content.defs.schema(id);
        let path = saito_content_api::keys::module_path(&d.module);
        let mut block = saito_content_api::SmallBlock::new(id, schema).ok_or_else(|| {
            ContentError::new(format!(
                "{path}.luau: rules: their `stats` take {} bytes; a navi's stats keep {} of the game's own",
                schema.size(),
                saito_content_api::SMALL_BLOCK
            ))
        })?;
        if let Data::Map(entries) = section {
            for (k, v) in entries {
                let name = k.to_string();
                if FRESH_STATS.contains(&name.as_str()) {
                    continue;
                }
                let at = format!("{path}.luau: rules: fresh_stats.{name}");
                let i = schema.index_of(&name).ok_or_else(|| ContentError::new(format!("{at}: neither the engine's nor the rules' `stats`")))?;
                let value = match v {
                    Data::Bool(b) => saito_content_api::Value::Bool(*b),
                    Data::Int(n) => saito_content_api::Value::Int(*n),
                    other => return Err(ContentError::new(format!("{at}: a number or a flag, not {other:?}"))),
                };
                block.set(schema, i, value).map_err(|e| ContentError::new(format!("{at}: {e}")))?;
            }
        }
        if let Some(rules) = content.rules.as_mut() {
            rules.fresh_stats.stats = block;
        }
    }
    if matches!(section, Data::Nil) {
        return Ok(());
    }
    let at = format!("{}.luau: rules: fresh_stats.mode9_a", saito_content_api::keys::module_path(&d.module));
    let weapon = match section.field("mode9_a") {
        Data::Nil => None,
        Data::Ref(saito_content_api::Registry::Weapon, key) => {
            Some(content.defs.weapon_by_key(key).ok_or_else(|| ContentError::new(format!("{at}: the content has no weapon {key:?}")))?)
        }
        other => return Err(ContentError::new(format!("{at}: a weapon (a `new.weapon`), not {other:?}"))),
    };
    if let Some(rules) = content.rules.as_mut() {
        rules.fresh_stats.mode9_a = weapon;
    }
    Ok(())
}
