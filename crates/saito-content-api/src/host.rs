//! [`ContentHost`]: a runtime holding content (Luau). The engine plans what
//! the runtime binds from its content ([`BindPlan`]: the functions it will
//! call, each a function slot of a definition, and the state layouts); the runtime loads the pack's modules, checks it reads the same
//! definitions the content was made from, and the engine calls the
//! functions by [`FnId`].

use std::fmt;

use crate::api::CoreApi;
use crate::definitions::Definitions;
use crate::registry::Registry;
use crate::assets::AssetNames;
use crate::state::{Schema, StateId, Value};
use crate::types::{ObjectRef, PanelPos};

/// Where a function content implements is: a function slot of a
/// definition (`update` of kind `bomb`, `dimming` of chip `areagrab`;
/// docs/design/content-model-v2.md §3.10). `path` is the field's place in
/// the spec, dot-separated.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FnSource {
    pub registry: Registry,
    pub key: String,
    pub path: String,
}

impl FnSource {
    /// A definition's slot.
    pub fn slot(registry: Registry, key: &str, path: &str) -> FnSource {
        FnSource { registry, key: key.to_string(), path: path.to_string() }
    }
}

impl fmt::Display for FnSource {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} {}'s {}", self.registry, self.key, self.path)
    }
}

/// An index into [`BindPlan::functions`]: a function the engine calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FnId(pub u32);

/// What a runtime loads, as the engine planned it from its content: the
/// functions it will call, the state layouts, and the definitions the
/// runtime's define phase must read back. Nothing in the engine or the
/// runtime names a particular kind, action or module.
#[derive(Clone, Debug, Default)]
pub struct BindPlan {
    /// The functions the engine calls, by [`FnId`].
    pub functions: Vec<FnSource>,
    /// Content state layouts, by [`StateId`].
    pub schemas: Vec<Schema>,
    /// What the define phase read when the content was made; a runtime must
    /// read the same.
    pub definitions: Definitions,
    /// The handle of each definition, in `definitions.defs`' order (a
    /// registry's handles also number the engine's own entries, so they are
    /// not the definitions' positions).
    pub handles: Vec<u16>,
    /// The registries' entries that are no definition (the engine's own),
    /// by registry, handle and key: a script reaches them as stand-in
    /// values (`me.kind` of one of the engine's objects).
    pub entries: Vec<(Registry, u16, String)>,
    /// The assets content can name (`asset.sprite("bomb")`).
    pub assets: AssetNames,
}

/// What a runtime loaded that the binding reads: the state layouts.
#[derive(Clone, Debug, Default)]
pub struct Manifest {
    pub schemas: Vec<Schema>,
}

impl Manifest {
    pub fn schema(&self, id: StateId) -> &Schema {
        &self.schemas[id.0 as usize]
    }
}

/// What a dimming chip's controller is spawned with (the user's attack:
/// the registers `sub_80EBD9C` passes to `off_802CCB4[subtype]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DimmingChipSpec {
    /// The attack's element byte (primary | secondary bits).
    pub element: u8,
    /// The damage word: damage | hit parameter << 16.
    pub damage: u32,
    /// The chip (none: an attack without one), and the Atk+ / cross bonus
    /// the telop shows with it.
    pub chip: Option<crate::ChipHandle>,
    pub bonus: u16,
}

/// What an instant chip's effect runs with (the registers `sub_80EC39C`
/// passes to `off_80EC3F0[subtype]`: the user's panel and Z, and its
/// attack).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstantChipSpec {
    /// The user's panel.
    pub panel: PanelPos,
    /// The attack's element byte.
    pub element: u8,
    /// The user's Z, 16.16.
    pub z: i32,
    /// The damage word (damage | hit parameter << 16) plus the Atk+ /
    /// cross bonus's low byte.
    pub damage: u32,
}

/// What a stage places, as the kind's `place` reads it (the original's
/// spawner for the actor list's entry, `off_80073A0[type]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaceSpec {
    pub panel: PanelPos,
    /// The entry's side (the one navis take; field objects take their
    /// panel's).
    pub side: u8,
    /// Which of the kind's variants the stage names (a record of the
    /// kind's: a rock's).
    pub variant: Option<crate::RecordHandle>,
    /// The HP the entry gives it, if it states one.
    pub hp: Option<u16>,
}

/// A call of a hook, with its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookCall {
    /// `setup(navi)`: returns the action it starts (an action definition).
    Weapon { navi: ObjectRef },
    /// `dimming_chip(user, spec)`: returns the controller, or nil (a cut-in
    /// chip's `dimming`, a handed-off chip's `navi`).
    DimmingChip { user: ObjectRef, spec: DimmingChipSpec },
    /// `instant_chip(user, spec)`: its result is unused.
    InstantChip { user: ObjectRef, spec: InstantChipSpec },
    /// A kind's `place(spec)`: returns what it placed, or nil.
    Place { spec: PlaceSpec },
    /// A kind's `encased(me)`: an obstacle of the kind starts being encased
    /// (the obstacle framework's encasing, its first step). Its result is
    /// unused.
    Encased { obstacle: ObjectRef },
    /// A role hook the rules call with a navi (the roles' `hooks`):
    /// its result is unused.
    RoleNavi { navi: ObjectRef },
    /// A form's hook the engine calls with the navi in it (its `reset`:
    /// what else the status reset does in the form, EXE5's souls'), and a
    /// chip's `setup`, called with the navi whose use of it is prepared.
    /// Its result is unused.
    FormNavi { navi: ObjectRef },
    /// `encased(obstacle, ice, class)` (`sub_801813A`'s end, the obstacle out
    /// of the field-object registry): the game's own of an obstacle encased
    /// in ice (`ice`) or a bubble (its wind registry, `sub_80E544C`), then
    /// what it becomes on its panel; its registry class (none: it wasn't
    /// registered). Its result is unused.
    RoleEncased { obstacle: ObjectRef, ice: bool, class: Option<u8> },
    /// A definition's function of a side, which the round's setup asks
    /// once for each side after its rules' `round_setup` (a chip's
    /// `damage` that goes by the side, a navi's `chip_bonus.damage`,
    /// `charged_chips.when` and `fire_charge`: what the side's level gives,
    /// as its game's rules read it): called with the side, then the chip
    /// whose damage it is (nil for a navi's); its result is a number, a
    /// flag or nil, which the battle keeps for the round
    /// (`Battle::given`).
    Given { side: u8, chip: Option<crate::ChipHandle> },
    /// A hook of the game's rules for side `side` (docs/design/
    /// rules-in-luau.md §4.1): while it runs, `rules.state()` is the rules'
    /// state of that side. It is called with the side, then the navi, the
    /// chip and the weapon the hook is about, where it has them (nil in
    /// between); a party's hooks with the side, then the navi where they
    /// have one, then the member of the side's party they are about and a
    /// mood (`member`, `mood`); a list's with the side and the entry of the
    /// list they are about (`entry`: `custom.choose_form`'s); a custom
    /// screen's take-back's with the side, the chip where it has one, and
    /// the place among the picks it was taken back from (`place`). Its
    /// result is the hook's.
    Rules {
        side: u8,
        hook: RulesHook,
        navi: Option<ObjectRef>,
        chip: Option<crate::ChipHandle>,
        weapon: Option<crate::WeaponHandle>,
        member: Option<u8>,
        mood: Option<u8>,
        entry: Option<u8>,
        place: Option<u8>,
    },
    /// A hook of a panel type's (its rules' `panels.types.<name>.<hook>`):
    /// what the type does where the engine meets it, with the body it
    /// meets there (docs/design/rules-in-luau.md, "Panels into Luau").
    Panel(PanelCall),
}

/// Which hook of a panel type's is called: where the engine meets the type,
/// in the original's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelHook {
    /// `burn(body, player)`: at the start of a navi's hit intake (EXE5's
    /// 0x080178EC, EXE4's 0x08013128 for a player, 0x0801309E for another
    /// body), and an object's `burn_on_panel`: the body stands on the type.
    /// `player`: the body is a player's navi. Its result is unused.
    Burn,
    /// `stand(body)`: each tick of the fight, in a navi's intake where the
    /// standing effects run (`sub_801A186`), not paused or dimmed, while
    /// the body has a region: the body stands on the type. (Without the
    /// hook the body's standing count goes to 0.) Its result is unused.
    Stand,
    /// `rest(body)`: a navi at rest on the type (`sub_801A36A`'s first
    /// test: not dragged or moving, its slide cooldown not just out): true
    /// says it handled the body, and the move's end waits (EXE6's roads).
    Rest,
    /// `move_end(body)`: a navi's move ended on the type (`sub_801A36A`
    /// consumed its move-complete flag, or its slide cooldown just ran
    /// out). Its result is unused.
    MoveEnd,
    /// `slide(body, how)`: a slide (a navi's: `sub_8016730`), a drag
    /// (`sub_80178D4`'s arrival) or an obstacle's slide reaches the type:
    /// "on" (one panel further), "carry" (a navi's slide is carried the
    /// type's way: roads, EXE5's magnet), "stop", or nil (as any panel).
    Slide,
    /// `hit(body, element)`: in the hit kernel, an object that isn't a body
    /// (an attack, of `element`) touches a body standing on the type, the
    /// body not invulnerable and the object's hit flags' bit 0 clear (EXE6's
    /// ice: an aqua attack freezes the body and the panel turns normal). Its
    /// result is unused.
    Hit,
    /// `tick(x, y)`: each panel update (`sub_800C380`), for a panel of the
    /// type that isn't missing, broken or cracked (EXE6's volcano erupts,
    /// EXE4's pitfall crumbles); a type without one that expires counts down
    /// its `expires`. Its result is unused.
    Tick,
    /// `changed(x, y)`: the panel became the type (`_object_setPanelType`,
    /// EXE4's 0x08009DC4: the pitfall counts at once). Its result is unused.
    Changed,
    /// `start(x, y)`: the round's field starts with the panel of the type
    /// (EXE4's 0x08009120: a stage's pitfall waits, armed). Its result is
    /// unused.
    Start,
    /// `trail(x, y)`: a NaviCust panel trail stepped off `(x, y)` into the
    /// type (`movement::panel_trail`, e.g. EXE3's `0x080B0CBC` Poison Trail
    /// SFX `0xB6` + purple `Effect_RisingPuff`). Its result is unused.
    Trail,
}

impl PanelHook {
    /// Every hook, in order.
    pub const ALL: [PanelHook; 10] = [
        PanelHook::Burn,
        PanelHook::Stand,
        PanelHook::Rest,
        PanelHook::MoveEnd,
        PanelHook::Slide,
        PanelHook::Hit,
        PanelHook::Tick,
        PanelHook::Changed,
        PanelHook::Start,
        PanelHook::Trail,
    ];

    /// The hook's name in a panel type's table.
    pub fn name(self) -> &'static str {
        match self {
            PanelHook::Burn => "burn",
            PanelHook::Stand => "stand",
            PanelHook::Rest => "rest",
            PanelHook::MoveEnd => "move_end",
            PanelHook::Slide => "slide",
            PanelHook::Hit => "hit",
            PanelHook::Tick => "tick",
            PanelHook::Changed => "changed",
            PanelHook::Start => "start",
            PanelHook::Trail => "trail",
        }
    }
}

/// A panel hook's call, with its arguments: the body it meets, or the
/// panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelCall {
    Burn { body: ObjectRef, player: bool },
    Stand { body: ObjectRef },
    Rest { body: ObjectRef },
    MoveEnd { body: ObjectRef },
    Slide { body: ObjectRef, how: SlideHow },
    Hit { body: ObjectRef, element: u8 },
    Tick { x: u8, y: u8 },
    Changed { x: u8, y: u8 },
    Start { x: u8, y: u8 },
    Trail { x: u8, y: u8 },
}

impl PanelCall {
    /// The hook it calls.
    pub fn hook(self) -> PanelHook {
        match self {
            PanelCall::Burn { .. } => PanelHook::Burn,
            PanelCall::Stand { .. } => PanelHook::Stand,
            PanelCall::Rest { .. } => PanelHook::Rest,
            PanelCall::MoveEnd { .. } => PanelHook::MoveEnd,
            PanelCall::Slide { .. } => PanelHook::Slide,
            PanelCall::Hit { .. } => PanelHook::Hit,
            PanelCall::Tick { .. } => PanelHook::Tick,
            PanelCall::Changed { .. } => PanelHook::Changed,
            PanelCall::Start { .. } => PanelHook::Start,
            PanelCall::Trail { .. } => PanelHook::Trail,
        }
    }
}

/// What reaches a panel in a panel type's `slide`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlideHow {
    /// A navi's slide (a push's, ice's, a road's).
    Slide,
    /// A navi's drag.
    Drag,
    /// An obstacle's slide.
    Obstacle,
}

impl SlideHow {
    pub fn name(self) -> &'static str {
        match self {
            SlideHow::Slide => "slide",
            SlideHow::Drag => "drag",
            SlideHow::Obstacle => "obstacle",
        }
    }
}

/// A panel type's `slide`'s answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlideAnswer {
    /// One panel further.
    On,
    /// Carried the type's way (a navi's slide).
    Carry,
    Stop,
}

impl SlideAnswer {
    /// Every answer, by the number a hook's result carries (1 up).
    pub const ALL: [SlideAnswer; 3] = [SlideAnswer::On, SlideAnswer::Carry, SlideAnswer::Stop];

    pub fn name(self) -> &'static str {
        match self {
            SlideAnswer::On => "on",
            SlideAnswer::Carry => "carry",
            SlideAnswer::Stop => "stop",
        }
    }
}

/// Which hook of the rules is called (docs/design/rules-in-luau.md §4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RulesHook {
    /// `round_setup(side)`: once per side as the round is set up
    /// (`Battle::new`), before anything reads the side's navi stats: the
    /// rules may change them (EXE6's patch cards). Its result is unused.
    RoundSetup,
    /// `round_start(side)`: once per side, after the navis spawn. Its result
    /// is unused.
    RoundStart,
    /// `turn_opened(side)`: the turn-start sequencer's check begins
    /// (`sub_801486C`'s entry; EXE5's 0x08011DDC), each side in turn, before
    /// either side's `turn_check` or change of form: a side's request for
    /// the turn is read (EXE5's ColonelSoul takes its arm chip, 0x080124AE).
    /// Its result is unused.
    TurnOpened,
    /// `turn_check(side)`: the turn-start sequencer's check of a side that
    /// isn't changing form (`sub_801486C`), or that asks for a navi switch:
    /// a form whose time ran out asks to revert.
    TurnCheck,
    /// `turn_started(side)`: the turn starts, after the sequencer
    /// (`sub_800840C`'s end): a turn in a form is spent.
    TurnStarted,
    /// `custom_requested(side)`: a custom screen was asked for in the
    /// middle of the fight (`sub_8008452`), before the reversions.
    CustomRequested,
    /// `custom_result(side)`: both results are in and each hand with chips
    /// is installed (`sub_800B3D8`), the tick before the fight resumes, each
    /// side in turn: EXE4's dark chips cost their user as its hand takes
    /// them (0x0801EA1E). Its result is unused.
    CustomResult,
    /// `custom_closed(side)`: both results are in and the fight resumes
    /// (`sub_8009338`).
    CustomClosed,
    /// `navi_panel(side, navi)`: each tick of the fight, in the navi's
    /// intake (`sub_801AC6C`) after the standing effects and before
    /// `navi_intake`, while the navi's panel is of a kind the rules listen
    /// for (`CoreApi::listen_panels`; none at first): EXE5's light and dark
    /// part clears the holy panel a dark MegaMan stands on (0x08017136).
    /// Its result is unused.
    NaviPanel,
    /// `navi_intake(side, navi)`: each tick of the fight, in the navi's
    /// intake (`sub_801AC6C`) after the standing effects (and
    /// `navi_panel`): EXE4's souls ask for their change there. Its result
    /// is unused.
    NaviIntake,
    /// `chip_check(side, navi, chip)`: a chip's use is prepared (the end of
    /// `sub_80127C0`, where EXE5's 0x080100E6 checks it): nil lets it be
    /// used; a chip is what the navi uses instead (EXE5's light and dark
    /// part refuses a chip its MegaMan may not use: 0x08010118). The
    /// first part that answers decides.
    ChipCheck,
    /// `cut_in_barred(side, navi, chip)`: while dimmed, the navi asks to
    /// cut in on the other side's dimming with its next chip, a dimming
    /// chip (`sub_8017AB4`), before anything of the chip's use is
    /// prepared: true bars it, the request dropped and the chip left in
    /// the hand (EXE4's 0x08010C64 and EXE5's 0x0801452E ask whether its
    /// MegaMan may use the chip). Any part that answers true bars it.
    CutInBarred,
    /// `chip_cost(side, navi, chip)`: earlier in a chip use's preparation,
    /// before the hand bonus's panel is spent (EXE5's 0x08010030: a dark
    /// chip's use, which may fizzle, and the chip's cost, 0x0802C934). It
    /// answers as `chip_check` does; a chip in the use's place skips the
    /// rest of the preparation, `chip_check` too.
    ChipCost,
    /// `chip_substitute(side, navi, chip)`: a chip's use is prepared, before
    /// its record is loaded (`sub_80127C0`'s `sub_8010D58`): a chip is what
    /// the navi uses in its place, with its own record, damage and bonus
    /// (EXE6's dark chips' substitute, with no bug frag left); nil, the chip.
    /// The first part that answers decides.
    ChipSubstitute,
    /// `chip_prepared(side, navi, chip)`: a chip's use was prepared
    /// (`sub_80127C0`, on each of its paths: a use, the wrapper's chain, the
    /// counter cut-in's), its substitute taken: `chip` the chip it uses.
    /// EXE6's dark chips worsen the user's HP bug (`sub_800B79A`). Its result
    /// is unused.
    ChipPrepared,
    /// `chip_ready(side, navi, chip)`: a chip's use, prepared, passed the
    /// rules' checks (`chip_cost`, `chip_check`), before its action is
    /// chosen: `chip` the chip it uses (EXE5 DS's MegaMan's chip voice,
    /// 0x020070D6). Its result is unused.
    ChipReady,
    /// `chip_used(side, navi, chip, weapon)`: a chip's use started
    /// (`sub_800FB54`, its action set): `chip` the chip it reads (the
    /// zeroed chip for the empty hand), `weapon` the form's weapon run
    /// instead of it (a charged use), else nil. EXE6's rules/beast decides
    /// whether it runs inside the rush (the attack's `wrapped`). Its result
    /// is unused.
    ChipUsed,
    /// `controller(side, navi)`: each tick of the idle action of a navi whose
    /// form is `controlled` (EXE6's Beast Over: `sub_802D322`), in place of
    /// the player's decisions: "nothing", "chip" (a chip's use started),
    /// "buster" (the buster is to fire) or "moved" (a step started); the
    /// framework carries it out as idle does. The first part that
    /// answers decides.
    Controller,
    /// `takeover_requested(side, navi)`: idle finds the navi's takeover
    /// request (`sub_802E4E4`; EXE6's DarkInvs asks for its Cross
    /// special): the rules start it (`battle.take_over`). Its result is
    /// unused.
    TakeoverRequested,
    /// `takeover(side, navi)`: each tick of the idle action of a navi whose
    /// side's takeover runs (`sub_802D4C6`, the Cross special), in place
    /// of the player's decisions: what it did, as `controller` answers,
    /// or "own_chip" (an attack of its own started: the attack's chip). The
    /// rules end it (`battle.end_takeover`). The first part that
    /// answers decides.
    Takeover,
    /// `countered(side, victim)`: side `side`'s navi landed a counter on
    /// `victim` (`sub_801A200`): EXE6's rules/emotion gives Full Synchro
    /// unless the victim's mood is held. Its result is unused.
    Countered,
    /// `navi_tick(side, navi)`: each unpaused tick, after the navi's input
    /// (`sub_8013DA0`'s place), for a navi the rules asked it for (its
    /// `ticked`): EXE6's NaviCust emotion-swing bug. Its result is unused.
    NaviTick,
    /// `starting_mood(side)`: the mood the side's navi starts the round with
    /// (`sub_8015C2C`'s 0x80, set where `sub_8013892` sets it): EXE5's light
    /// and dark part's by the light/dark value (0x0801283A). The first
    /// part that answers decides; none, 0x80.
    StartingMood,
    /// `navi_palette(side, navi)`: each tick, the sprite palette of the
    /// side's navi of a player's kind (presentation; `sub_80100EC`'s
    /// `sub_801002C`, EXE5's 0x0800DD94: rules/light_dark's). The
    /// first part that answers decides; none, the framework's (EXE6's).
    /// Asked again only when the navi, its side's navi stats, its navi
    /// states, AI index, identity or B charge, or its side's party member
    /// on the field differ from the last answer's: it is a function of
    /// those, and of what is fixed for the battle.
    NaviPalette,
    /// `navi_shader(side, navi)`: each tick of the navi's status routine's
    /// tail, after its status shaders and the counter's, the color shader
    /// the rules put over them (presentation; EXE4's 0x0800BB18: the dark
    /// soul's last 90 ticks pulse blue). None: the shader stays.
    NaviShader,
    /// `charge_released(side, navi)`: a full B charge is released while the
    /// rules' own B charge is armed (`b_charge_time`; EXE5's Chaos Unison,
    /// 0x0801086E): the rules note what it does (EXE5's: by its cycle's
    /// window), which idle has them start (`release_taken`). Its result is
    /// unused.
    ChargeReleased,
    /// `release_taken(side, navi)`: idle takes that release (EXE5's
    /// 0x080F034E and 0x080F0382), the navi out of idle: the rules start
    /// what it does (EXE5's chaos weapon, or its failure). Its result is
    /// unused.
    ReleaseTaken,
    /// `hit_bug(side, navi)`: any navi (a player's or not) takes the bugs
    /// its hit's code brings every navi (EXE6's `sub_801A6B4` and
    /// `sub_801A720`: the HP bug's level up, and paralysis and blindness),
    /// before its status and damage; asked only when a hit brought a code.
    /// Its result is unused.
    HitBug,
    /// `bug_mark(side, navi)`: whether the navi's hit's bug shows the HP
    /// bug's marker (`sub_801A4A6`), asked as its hits' effects show and
    /// only when a hit brought a code.
    BugMark,
    /// `navi_flinched(side, navi)`: a player's navi's hits ask it to flinch
    /// or be dragged (its requests 0x104: `sub_8013F1E`, EXE5's
    /// 0x0801156E), before the hit's status takes: the NaviCust's hit bug
    /// (the `hit_status` stat), behind the game's gate (EXE6's: a hit,
    /// damage, once a hit sequence), puts its status there or raises the HP
    /// bug. Its result is unused.
    NaviFlinched,
    /// `navi_bug(side, navi)`: the navi takes its hit's NaviCust bug
    /// (`sub_80139F6`, EXE5's 0x0801103E: the collision's `inflicted_bugs`,
    /// its code and argument): the game's table of its codes, which writes
    /// the stat a code names, and answers "edited" (its abilities and form
    /// flags come back), nil (nothing of the stats changed), or "spared"
    /// (nothing at all: EXE5's for hit flag 0x400 on a light/dark value of
    /// 1000 or more, and a drain that wouldn't rise); but "spared", its
    /// weapons are reloaded after.
    NaviBug,
    /// `hp_emptied(side, navi)`: a loss of HP brought the side's navi (an
    /// object with actor data) to 0, by a game whose HP loss asks
    /// (`status.hp_loss = "gauge"`: EXE5's `object_subtractHP`,
    /// 0x0800C6E0, which calls 0x0802C16C): the rules may hold it (EXE5's
    /// last stand: its HP back to 1, and the volley asked for), and answer
    /// true: the hit shows (white, its sounds: EXE5's
    /// `applyDamageToPlayer`, 0x080185A2, by the register the check
    /// leaves). None answering true: it doesn't.
    HpEmptied,
    /// `navi_falling(side, navi)`: the side's navi is at 0 HP where the
    /// framework would delete it (each tick it is: `applyDamageToPlayer`'s
    /// test, after the last stand): true keeps it this tick. The rules
    /// keep a navi they revive (EXE5's party battle, the DS's ToadMan
    /// rescue, 0x020048E8: they ask for its `revival`). None answering true:
    /// a switched-in navi falls back, else it is deleted.
    NaviFalling,
    /// `switch_requested(side, member)`: the side's player asks this tick
    /// to switch to `member` of its party (`PlayerTick::switch_to`, a side
    /// with partners), before the request goes into the side's input
    /// record: false refuses it (the DS's bottom screen panel, 0x02036F80:
    /// its limit, a member at 0 HP, its refusal's sound). None answering:
    /// it stands.
    SwitchRequested,
    /// `switch_asked(side, navi, member)`: the navi's input sees its switch
    /// request (the DS's input handler's end, 0x0203C5F6, on a tick that
    /// asks no chip): false takes it no further (the DS's battle mode 6,
    /// where it calls a partner instead of switching). None answering: the
    /// framework's switch request follows.
    SwitchAsked,
    /// `member_busy(side, member)`: whether `member` can't be switched to
    /// now (the DS's party block's busy flags, 0x02004B80, which its
    /// supports set), asked by the in-battle switch and the custom screen's;
    /// true refuses (the rules play its sound). None answering: not busy.
    MemberBusy,
    /// `mic_heard(side)`: each fight tick the side's microphone level isn't 0
    /// (`CoreApi::mic_level`, the player's `PlayerTick::mic_loud`), just
    /// before the navis copy their input (the DS's 0x022261A4: a loud
    /// enough shout at a low enough HP starts its heal). Its result is
    /// unused.
    MicHeard,
    /// `fight_tick(side)`: each tick of the fight, each side, side 0
    /// first, before `mic_heard` and before the navis copy their input (the
    /// DS's 0x0208DDE8: its party supports, 0x02003764). Its result is
    /// unused.
    FightTick,
    /// `fight_started(side)`: the start banner is done and the fight starts
    /// (`sub_8008064`'s end), each side, side 0 first (the DS's 0x0208DDD2:
    /// its party supports' turn flags start over, 0x02003B98). Its result
    /// is unused.
    FightStarted,
    /// `max_mode_activated(side)`: Turn-16 MAX MODE / FINAL MATCH activated
    /// (`B6XJ OV0 0x0206CF7E..0x0206D014`), each side, side 0 first, right
    /// after `round.max_mode` is latched and stats/HP are reset. Its result
    /// is unused.
    MaxModeActivated,
    /// `custom_hold(side)`: a party battle's custom screen was asked for in
    /// the fight, each side, side 0 first (EXE5 DS's fighting state 0x24,
    /// 0x0208E1F8, before the reversions): the rules may act (EXE5 DS's
    /// Meddy's HealPulse) and answer the ticks they hold the flow; the
    /// longest answer holds it (none, it goes on at once).
    CustomHold,
    /// `opponent_chip(side, navi)`: the opponent's navi `navi` starts a
    /// chip from idle (after the NaviCust supports' interception,
    /// `loc_80F057C`): true stops it (its attack ends; EXE5 DS's SearchMan's
    /// support in a link battle, 0x020778F4). None answering true: it goes
    /// on.
    OpponentChip,
    /// `low_hp(side, navi)`: the navi, idle, is at a quarter of its HP or
    /// less and no NaviCust support came for it (`sub_8010660`, EXE5 DS's
    /// 0x02098A84 after its Tango): true when the rules sent something for
    /// it (EXE5 DS's Mag-Barr and ShadowMan's ambush), and the navi does
    /// nothing else this tick.
    LowHp,
    /// `hit_guard(side, navi)`: no trap caught the hit the navi took this
    /// tick (`sub_802CEF4`, EXE5 DS's 0x02063B72): true and the hit is
    /// swallowed as a trap swallows it (EXE5 DS's KnightMan's guard).
    HitGuard,
    /// `hit_swallowed(side, navi)`: a trap or the rules swallow the hit,
    /// its damage still on the navi's collision (EXE5 DS's 0x02063BC2: what
    /// KnightMan's guard takes). Its result is unused.
    HitSwallowed,
    /// `chip_ended(side, navi)`: the navi's chip attack (its `set_attack`
    /// slot 2) ends for the idle action (`sub_801171C`), after its lockout
    /// is handed on and before its requests and charge are cleared (the
    /// DS's 0x0200634C, where NumberMan's DiceBons may follow). Its result
    /// is unused.
    ChipEnded,
    /// `attack_ended(side, navi)`: a non-move attack exits via the full
    /// lockout-handing path (`exit_attack()` / `hands_on = true`, BR4J
    /// `0x0800D5BC` clearing `0x603F`, as opposed to `exit_attack(true)` /
    /// BR4J `0x0800D5EC` clearing `0x3F`). Its result is unused.
    AttackEnded,
    /// `navi_hit_shown(side, navi)`: a hit on the side's player navi shows
    /// (white, then its sounds: EXE5's `applyDamageToPlayer`, 0x080185A2),
    /// before its sounds (where the DS's 0x02062C40 picks MegaMan's hurt
    /// voice on his own console's RNG1). Its result is unused.
    NaviHitShown,
    /// `navi_switched(side, navi, member, mood)`: a switch of the side's
    /// party settled, in battle or while paused (the end of the DS's
    /// settle steps, 0x0202C8F8 and 0x0202C130: where its Double Attack
    /// launcher and trigger run), before the action ends: `navi` the
    /// incoming navi, `member` the outgoing member, `mood` the outgoing
    /// navi's mood as it left (before its anger ended). Its result is
    /// unused.
    NaviSwitched,
    /// `obstacle_reaction(side, obstacle)`: an obstacle's reaction (after
    /// the damage and the crushing hits) leaves it standing, outside the
    /// dimming and past its first action: the rules may turn it into
    /// something else and break it (its HP and max HP to 0: EXE5's
    /// ColonelSoul army, 0x080CAB02 from its four obstacle reactions, while
    /// a side's army is armed). `side` is the obstacle's. Its result is
    /// unused.
    ObstacleReaction,
    /// `status_reset(side, navi)`: the navi's status reset starts
    /// (`sub_80144CA`, after the hand's charge bonuses are cleared; EXE5's
    /// disarms the side's ColonelSoul army there, 0x08011B3C). Its result
    /// is unused.
    StatusReset,
    /// `switch_finished(side, navi)`: a navi switch's change, or a party's
    /// knockout's take-back, finishes (`sub_8014216`, after the hand's
    /// charge bonuses are cleared, before the incoming navi's reset; EXE5's
    /// disarms the side's ColonelSoul army there, 0x08011918). Its result
    /// is unused.
    SwitchFinished,
    /// `revert_finished(side, navi)`: a form's revert (`sub_8015614`) or
    /// break (`sub_8015766`) finishes, its 30 ticks up, after the states it
    /// ends are cleared (EXE5 DS's guard and dive end there, 0x020605A0 and
    /// 0x020606AA). Its result is unused.
    RevertFinished,
    /// `weapons_loaded(side, navi)`: the navi's weapons are loaded
    /// (`sub_800FEEC`), from its navi stats or its form's (EXE5's drops its
    /// own B charge there, 0x0800DCD8: Chaos Unison's). Its result is
    /// unused.
    WeaponsLoaded,
    /// `custom.hand_size(side)`: how many chips the side's custom screen
    /// deals (`sub_802A40C`; EXE5's `sub_802A49C`), asked as it opens. The
    /// first part that answers decides; none answering, the framework's
    /// rule (the custom level and the hand-shrink bug).
    CustomHandSize,
    /// `custom.deal(side)`: the side's custom screen deals, before
    /// `custom.open`: the folder as the last screen left it (the chips used
    /// still leave their places empty: `custom.folder`), with the
    /// framework's hand size (`custom.hand_size`); EXE5's custom screen
    /// opening (0x08022C5C) offers a worried or dark MegaMan a dark chip
    /// there (0x08025114, rules/light_dark's). Its result is
    /// unused.
    CustomDeal,
    /// `custom.open(side)`: the side's custom screen opens, before its hand
    /// size and its layout (EXE6's: ChargeCross's screens counted, the
    /// round's first screen forgetting the round's Beast Out). Its result
    /// is unused.
    CustomOpen,
    /// `custom.chip_picked(side, chip)`: a chip of the hand was picked (EXE6's
    /// BeastOut chip starts its animation, `sub_802A00C`). Its result is
    /// unused.
    CustomChipPicked,
    /// `custom.chip_taken_back(side, chip, place)`: a chip's pick in place
    /// `place` (from 0) of the picks was taken back (B, the last; an
    /// `Unpick`, any), or a chip that had left the picks for a button went
    /// back to the hand from there (EXE6's BeastOut chip: its face goes,
    /// `sub_802A0EC`; EXE4's offered dark chips' places). Its result is
    /// unused.
    CustomChipTakenBack,
    /// `custom.confirmed(side)`: OK was pressed and the hand is built (the
    /// round's Beast Out or Cross noted). Its result is unused.
    CustomConfirmed,
    /// `custom.choose_form(side, entry)`: choosing chips, the player chose
    /// entry `entry` (from 0) of the rules' form list (EXE6's Cross window's
    /// A, `sub_8028A78`: the Cross chosen, its window). The list's browsing
    /// is the player's layer's (its view's fields, `form_list.*`, what it
    /// shows); the choice is the rules', who check it. Its result is
    /// unused.
    CustomChooseForm,
    /// `custom.unchoose_form(side)`: B with nothing picked
    /// (`sub_8029032`), or the player's `Unchoose` with picks too: whether
    /// the rules un-chose the form their list chose (EXE6's Cross), the
    /// picks kept. The first part that answers true did; none, and it is
    /// refused.
    CustomUnchooseForm,
    /// A window's `update(side)`, each tick it is up: whether it
    /// stays up (`custom.window_tick` counts its ticks from 1).
    WindowUpdate,
    /// A button's `taken_back(side, place)`: its pick in place `place` (from
    /// 0) of the picks was taken back, or the chip it held or was picked in
    /// the place of went back (EXE6's Beast Out: its face goes).
    ButtonTakenBack,
    /// A custom-screen button's `shown(side)` (§4.4), as the
    /// screen opens: whether it is on the screen. (Not in `hooks`: each
    /// button names its own functions.)
    ButtonShown,
    /// A button's `state(side)`, at the open and after each pick unless it
    /// is selected: "selectable" or "unavailable". A button without one is
    /// selectable at the open and left as it is.
    ButtonState,
    /// A button's `pressed(side)`: A on it.
    ButtonPressed,
    /// A button's `chip(side)`, as the screen lays it out: the chip it
    /// shows, if any (EXE5's capsules: the chip window shows it, R describes
    /// it).
    ButtonChip,
    /// A button's `hand_chip(side)`, at OK while it is picked: the chip it
    /// puts in the hand in its place, if any (EXE4's soul button: the soul's
    /// chip, which changes the navi as the turn starts).
    ButtonHandChip,
    /// `form_reverted(side, navi)`: the framework reverts the navi to its
    /// base form, its form not yet changed (`sub_80158CC`): EXE6's spends a
    /// Beast Out and exhausts a Beast Over. Its result is unused.
    FormReverted,
    /// `folder_check(side)`: a tool asks whether a folder keeps the side's
    /// game's folder rules (`Battle::check_folder`, not the simulation):
    /// the folder is `battle.checked_folder()`, and its answer the rules it
    /// breaks, each a problem as `validate`'s. Nothing: none.
    FolderCheck,
    /// `folder_view(side)`: a tool asks what the side's folder rules allow
    /// of the folder `battle.checked_folder()` (`Battle::folder_view`, not
    /// the simulation): its limits, what it holds against them, and each
    /// chip of the game that can't go into it now, with why (a problem).
    /// Its answer is plain data, which the tool reads.
    FolderView,
    /// `overview(side)`: a tool asks what the side's setup comes to once
    /// the round is set up (`Battle::overview`, not the simulation): what
    /// the rules alone know of it (EXE6's: the NaviCust programs at work
    /// and the bugs they bring). Its answer is plain data, which the tool
    /// reads.
    Overview,
    /// `build_check(side)`: a tool asks what is wrong with side `side`'s
    /// setup as a player's build (`Battle::build_problems`, not the
    /// simulation), beside what `validate` says of any setup: what a round
    /// would play and no save made by play holds (EXE4's patch card in a
    /// slot that isn't its own). Problems as `validate`'s. Nothing: none.
    BuildCheck,
    /// `validate(side)`: a tool asks what is wrong with side `side`'s
    /// setup (`Battle::validate`, not the simulation), once the round is
    /// set up (the stats its rules built): a list of problems, each a
    /// table of its `kind` (what is wrong, by a name the tool knows), its
    /// `text` (a sentence, for a log), the setup field it is of and the
    /// entry of a list field (`field`, `entry`, from 1), and the kind's
    /// own numbers and definitions. Nothing: none.
    Validate,
}

impl RulesHook {
    /// Whether the hook is one a tool asks (never the simulation), whose
    /// answer the battle keeps as plain data (`CoreApi::tool_answer`).
    pub fn for_tools(self) -> bool {
        matches!(self, RulesHook::FolderCheck | RulesHook::FolderView | RulesHook::Overview | RulesHook::Validate | RulesHook::BuildCheck)
    }

    /// The hook named `name` (its name in the rules' `hooks` table).
    pub fn named(name: &str) -> Option<RulesHook> {
        RulesHook::ALL.into_iter().find(|h| h.name() == name)
    }

    /// The hook's bit in a set of hooks (one of at most 128).
    pub fn bit(self) -> u128 {
        1 << self as u32
    }

    /// The hook's name in the rules' `hooks` table.
    pub fn name(self) -> &'static str {
        match self {
            RulesHook::RoundSetup => "round_setup",
            RulesHook::RoundStart => "round_start",
            RulesHook::TurnOpened => "turn_opened",
            RulesHook::TurnCheck => "turn_check",
            RulesHook::TurnStarted => "turn_started",
            RulesHook::CustomRequested => "custom_requested",
            RulesHook::CustomResult => "custom_result",
            RulesHook::CustomClosed => "custom_closed",
            RulesHook::FolderCheck => "folder_check",
            RulesHook::FolderView => "folder_view",
            RulesHook::Overview => "overview",
            RulesHook::Validate => "validate",
            RulesHook::BuildCheck => "build_check",
            RulesHook::NaviPanel => "navi_panel",
            RulesHook::NaviIntake => "navi_intake",
            RulesHook::ChipCheck => "chip_check",
            RulesHook::CutInBarred => "cut_in_barred",
            RulesHook::ChipCost => "chip_cost",
            RulesHook::ChipSubstitute => "chip_substitute",
            RulesHook::ChipPrepared => "chip_prepared",
            RulesHook::ChipUsed => "chip_used",
            RulesHook::Controller => "controller",
            RulesHook::FormReverted => "form_reverted",
            RulesHook::TakeoverRequested => "takeover_requested",
            RulesHook::Countered => "countered",
            RulesHook::NaviTick => "navi_tick",
            RulesHook::StartingMood => "starting_mood",
            RulesHook::NaviPalette => "navi_palette",
            RulesHook::NaviShader => "navi_shader",
            RulesHook::NaviBug => "navi_bug",
            RulesHook::HitBug => "hit_bug",
            RulesHook::ChargeReleased => "charge_released",
            RulesHook::ReleaseTaken => "release_taken",
            RulesHook::BugMark => "bug_mark",
            RulesHook::NaviFlinched => "navi_flinched",
            RulesHook::HpEmptied => "hp_emptied",
            RulesHook::NaviFalling => "navi_falling",
            RulesHook::SwitchRequested => "switch_requested",
            RulesHook::SwitchAsked => "switch_asked",
            RulesHook::MemberBusy => "member_busy",
            RulesHook::NaviSwitched => "navi_switched",
            RulesHook::MicHeard => "mic_heard",
            RulesHook::FightTick => "fight_tick",
            RulesHook::FightStarted => "fight_started",
            RulesHook::MaxModeActivated => "max_mode_activated",
            RulesHook::CustomHold => "custom_hold",
            RulesHook::OpponentChip => "opponent_chip",
            RulesHook::LowHp => "low_hp",
            RulesHook::HitGuard => "hit_guard",
            RulesHook::HitSwallowed => "hit_swallowed",
            RulesHook::ChipReady => "chip_ready",
            RulesHook::ChipEnded => "chip_ended",
            RulesHook::AttackEnded => "attack_ended",
            RulesHook::NaviHitShown => "navi_hit_shown",
            RulesHook::ObstacleReaction => "obstacle_reaction",
            RulesHook::StatusReset => "status_reset",
            RulesHook::SwitchFinished => "switch_finished",
            RulesHook::RevertFinished => "revert_finished",
            RulesHook::WeaponsLoaded => "weapons_loaded",
            RulesHook::CustomHandSize => "custom.hand_size",
            RulesHook::CustomDeal => "custom.deal",
            RulesHook::CustomOpen => "custom.open",
            RulesHook::CustomConfirmed => "custom.confirmed",
            RulesHook::CustomChooseForm => "custom.choose_form",
            RulesHook::CustomUnchooseForm => "custom.unchoose_form",
            RulesHook::CustomChipPicked => "custom.chip_picked",
            RulesHook::CustomChipTakenBack => "custom.chip_taken_back",
            RulesHook::WindowUpdate => "window.update",
            RulesHook::ButtonTakenBack => "button.taken_back",
            RulesHook::ButtonShown => "button.shown",
            RulesHook::ButtonState => "button.state",
            RulesHook::ButtonPressed => "button.pressed",
            RulesHook::ButtonChip => "button.chip",
            RulesHook::ButtonHandChip => "button.hand_chip",
            RulesHook::Takeover => "takeover",
        }
    }

    pub const ALL: [RulesHook; 75] = [
        RulesHook::RoundSetup,
        RulesHook::RoundStart,
        RulesHook::TurnOpened,
        RulesHook::TurnCheck,
        RulesHook::TurnStarted,
        RulesHook::CustomRequested,
        RulesHook::CustomResult,
        RulesHook::CustomClosed,
        RulesHook::FolderCheck,
        RulesHook::NaviPanel,
        RulesHook::NaviIntake,
        RulesHook::ChipCheck,
        RulesHook::CutInBarred,
        RulesHook::ChipCost,
        RulesHook::ChipSubstitute,
        RulesHook::ChipPrepared,
        RulesHook::ChipUsed,
        RulesHook::Controller,
        RulesHook::FormReverted,
        RulesHook::TakeoverRequested,
        RulesHook::Takeover,
        RulesHook::Countered,
        RulesHook::NaviTick,
        RulesHook::StartingMood,
        RulesHook::NaviPalette,
        RulesHook::NaviShader,
        RulesHook::NaviBug,
        RulesHook::HitBug,
        RulesHook::ChargeReleased,
        RulesHook::ReleaseTaken,
        RulesHook::BugMark,
        RulesHook::NaviFlinched,
        RulesHook::HpEmptied,
        RulesHook::NaviFalling,
        RulesHook::SwitchRequested,
        RulesHook::SwitchAsked,
        RulesHook::MemberBusy,
        RulesHook::NaviSwitched,
        RulesHook::MicHeard,
        RulesHook::FightTick,
        RulesHook::FightStarted,
        RulesHook::MaxModeActivated,
        RulesHook::CustomHold,
        RulesHook::OpponentChip,
        RulesHook::LowHp,
        RulesHook::HitGuard,
        RulesHook::HitSwallowed,
        RulesHook::ChipReady,
        RulesHook::ChipEnded,
        RulesHook::AttackEnded,
        RulesHook::NaviHitShown,
        RulesHook::ObstacleReaction,
        RulesHook::StatusReset,
        RulesHook::SwitchFinished,
        RulesHook::RevertFinished,
        RulesHook::WeaponsLoaded,
        RulesHook::CustomHandSize,
        RulesHook::ButtonShown,
        RulesHook::ButtonState,
        RulesHook::ButtonPressed,
        RulesHook::ButtonChip,
        RulesHook::ButtonHandChip,
        RulesHook::CustomOpen,
        RulesHook::CustomDeal,
        RulesHook::CustomConfirmed,
        RulesHook::WindowUpdate,
        RulesHook::ButtonTakenBack,
        RulesHook::CustomChipPicked,
        RulesHook::CustomChipTakenBack,
        RulesHook::CustomChooseForm,
        RulesHook::CustomUnchooseForm,
        RulesHook::Validate,
        RulesHook::FolderView,
        RulesHook::Overview,
        RulesHook::BuildCheck,
    ];
}

/// A content error: a bug in the content, or a script breaking the
/// runtime's rules. The engine stops the battle on one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentError {
    pub message: String,
}

impl ContentError {
    pub fn new(message: impl Into<String>) -> ContentError {
        ContentError { message: message.into() }
    }
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ContentError {}

/// A content runtime. Its functions must be deterministic functions of the
/// engine state they read through `api`: the host keeps nothing between
/// calls that affects the battle (so a battle snapshot doesn't include
/// it).
pub trait ContentHost {
    /// A short name for messages ("luau").
    fn runtime(&self) -> &str;
    fn manifest(&self) -> &Manifest;
    /// One tick of object `me`: function `f` is its kind's `update`.
    fn update_object(&self, api: &mut dyn CoreApi, f: FnId, me: ObjectRef) -> Result<(), ContentError>;
    /// One tick of an action for the navi `me`: function `f` is the
    /// action's `update`, and its second argument is the attack state as a
    /// state of layout `state`.
    /// `rules`: the side whose rules' state the action reaches, for an
    /// action of the rules' (the rules' `actions`,
    /// docs/design/rules-in-luau.md §5.3).
    fn update_action(
        &self,
        api: &mut dyn CoreApi,
        f: FnId,
        me: ObjectRef,
        state: StateId,
        rules: Option<u8>,
    ) -> Result<(), ContentError>;
    /// Call function `f` for a hook.
    fn call_hook(&self, api: &mut dyn CoreApi, f: FnId, call: HookCall) -> Result<Value, ContentError>;
    /// What module `module` (by its name: a game pack's module by its pack
    /// and path, `exe6:rules/navicust/board`) returned as the content
    /// loaded, as plain data: for a tool reading a game's data (the
    /// editor's NaviCust board). Nothing is called, and a function in it is
    /// left out. None: no module of that name was loaded.
    fn module_data(&self, _module: &str) -> Option<Result<crate::Data, ContentError>> {
        None
    }
}
