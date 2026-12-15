//! Object behaviors the engine implements itself (`EngineKind`), reached
//! through the content's kind registry (`content::defs`), plus helpers
//! shared by many behaviors (HP changes, damage formulas). A kind the
//! content pack's scripts implement runs as content instead (`behavior`).

pub mod afterimage;
pub mod burst;
pub mod body_overlay;
pub mod bubble_visual;
pub mod charge_glow;
pub(crate) mod drive;
pub mod common;
pub mod effect;
pub mod form_overlay;
pub mod full_synchro_aura;
pub mod heal;
pub mod hit_marker;
pub mod hitbox;
pub mod ice_visual;
pub mod idle_overlay;
pub mod intro;
pub mod target_marker;
pub mod navi_warp;
pub mod obstacle;
pub mod palette_flash;
pub mod player;
pub mod spark;
pub mod status_visual;

use saito_content_api::{KindHandle, SpawnAt};

use crate::battle::Battle;
use crate::object::{New, ObjectRef, Pool, Vec3};

/// Behavior-private state. The game gives every object 0x2C (actors,
/// attacks) or 0x1C (effects) bytes of scratch; here each behavior gets a
/// typed struct, zeroed at spawn like the game's.
#[derive(Clone, Debug, Default, Hash)]
pub enum Vars {
    #[default]
    None,
    Intro(intro::Vars),
    ChargeGlow(charge_glow::Vars),
    Effect(effect::Vars),
    Hitbox(hitbox::Vars),
    Spark(spark::Vars),
    FormOverlay(form_overlay::Vars),
    Afterimage(afterimage::Vars),
    TargetMarker(target_marker::Vars),
    PaletteFlash(palette_flash::Vars),
    BodyOverlay(body_overlay::Vars),
    NaviWarp(navi_warp::Vars),
    StatusVisual(status_visual::Vars),
    IdleOverlay(idle_overlay::Vars),
    FullSynchroAura(full_synchro_aura::Vars),
    Burst(burst::Vars),
    /// A content kind's declared state, of this layout: its values are in
    /// the pool's arena (`Objects::state`).
    Content(saito_content_api::StateId),
}

impl Vars {
    /// An engine kind's state at spawn.
    pub fn for_engine(kind: EngineKind) -> Vars {
        match kind {
            EngineKind::Intro => Vars::Intro(Default::default()),
            EngineKind::ChargeGlow => Vars::ChargeGlow(Default::default()),
            EngineKind::Effect => Vars::Effect(Default::default()),

            EngineKind::Hitbox => Vars::Hitbox(Default::default()),
            EngineKind::Spark => Vars::Spark(Default::default()),
            EngineKind::FormOverlay => Vars::FormOverlay(Default::default()),
            EngineKind::Afterimage => Vars::Afterimage(Default::default()),
            EngineKind::TargetMarker => Vars::TargetMarker(Default::default()),
            EngineKind::PaletteFlash => Vars::PaletteFlash(Default::default()),
            EngineKind::BodyOverlay => Vars::BodyOverlay(Default::default()),
            EngineKind::IdleOverlay => Vars::IdleOverlay(Default::default()),
            EngineKind::FullSynchroAura => Vars::FullSynchroAura(Default::default()),
            EngineKind::Burst => Vars::Burst(Default::default()),
            EngineKind::Player
            | EngineKind::BubbleVisual
            | EngineKind::NaviWarp
            | EngineKind::StatusVisual
            | EngineKind::IceVisual
            | EngineKind::HitMarker => Vars::None,
        }
    }
}

/// Spawn an object of kind `kind` where `at` says in the update list, with
/// its kind's state at spawn: an engine kind's, or a content kind's zeroed
/// declared state. None when its pool is full.
pub fn spawn(b: &mut Battle, kind: KindHandle, at: SpawnAt, pos: Vec3, params: [u8; 4]) -> Option<ObjectRef> {
    use crate::content::KindImpl;
    let k = b.content.defs.kind(kind);
    let (vars, state_size) = match k.implementation {
        KindImpl::Engine(e) => (Vars::for_engine(e), 0),
        KindImpl::Script { .. } => (Vars::Content(k.schema), b.content.defs.schema(k.schema).size()),
    };
    let new = New { pool: k.pool, kind, vars, state_size, pos, params };
    match at {
        SpawnAt::AfterCurrent => b.objects.spawn(new),
        SpawnAt::End => b.objects.spawn_at_end(new),
    }
}

/// Spawn one of the engine's kinds, right after the object updating.
pub fn spawn_engine(b: &mut Battle, kind: EngineKind, pos: Vec3, params: [u8; 4]) -> Option<ObjectRef> {
    let h = b.content.defs.engine(kind);
    spawn(b, h, SpawnAt::AfterCurrent, pos, params)
}

/// The object kinds the engine implements itself (the rest are content's:
/// `content::defs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineKind {
    Player,
    Intro,
    ChargeGlow,
    Effect,
    Hitbox,
    Spark,
    BubbleVisual,
    IceVisual,
    HitMarker,
    FormOverlay,
    Afterimage,
    TargetMarker,
    PaletteFlash,
    BodyOverlay,
    IdleOverlay,
    FullSynchroAura,
    Burst,
    NaviWarp,
    StatusVisual,
}

/// The engine's kinds: their keys (`engine/...`) and pools. (The object
/// slots they fill in the original, which the traces compare, are the
/// validator's, by key.)
pub const ENGINE_KINDS: [(EngineKind, &str, Pool); 19] = [
    (EngineKind::Player, "engine/player", Pool::Actor),
    (EngineKind::Intro, "engine/intro", Pool::Effect),
    (EngineKind::ChargeGlow, "engine/charge-glow", Pool::Effect),
    (EngineKind::Effect, "engine/effect", Pool::Effect),
    (EngineKind::Hitbox, "engine/hitbox", Pool::Attack),
    (EngineKind::Spark, "engine/spark", Pool::Effect),
    (EngineKind::BubbleVisual, "engine/bubble-visual", Pool::Effect),
    (EngineKind::IceVisual, "engine/ice-visual", Pool::Effect),
    (EngineKind::HitMarker, "engine/hit-marker", Pool::Effect),
    (EngineKind::FormOverlay, "engine/form-overlay", Pool::Actor),
    (EngineKind::Afterimage, "engine/afterimage", Pool::Effect),
    (EngineKind::TargetMarker, "engine/target-marker", Pool::Effect),
    (EngineKind::PaletteFlash, "engine/palette-flash", Pool::Effect),
    (EngineKind::BodyOverlay, "engine/body-overlay", Pool::Actor),
    (EngineKind::IdleOverlay, "engine/idle-overlay", Pool::Actor),
    (EngineKind::FullSynchroAura, "engine/full-synchro-aura", Pool::Actor),
    (EngineKind::Burst, "engine/burst", Pool::Effect),
    (EngineKind::NaviWarp, "engine/navi-warp", Pool::Actor),
    (EngineKind::StatusVisual, "engine/status-visual", Pool::Effect),
];

/// Run one object's update: its kind's.
pub fn update(b: &mut Battle, r: ObjectRef) {
    use crate::content::KindImpl;
    let kind = b.objects.get(r).kind;
    match b.content.defs.kind(kind).implementation {
        KindImpl::Script { update } => {
            if !drive::step(b, r) {
                crate::behavior::run_object(b, kind, update, r)
            }
        }
        KindImpl::Engine(k) => match k {
            EngineKind::Player => player::update(b, r),
            EngineKind::Intro => intro::update(b, r),
            EngineKind::ChargeGlow => charge_glow::update(b, r),
            EngineKind::Effect => effect::update(b, r),
            EngineKind::Hitbox => hitbox::update(b, r),
            EngineKind::Spark => spark::update(b, r),
            EngineKind::BubbleVisual => bubble_visual::update(b, r),
            EngineKind::IceVisual => ice_visual::update(b, r),
            EngineKind::HitMarker => hit_marker::update(b, r),
            EngineKind::FormOverlay => form_overlay::update(b, r),
            EngineKind::Afterimage => afterimage::update(b, r),
            EngineKind::TargetMarker => target_marker::update(b, r),
            EngineKind::PaletteFlash => palette_flash::update(b, r),
            EngineKind::BodyOverlay => body_overlay::update(b, r),
            EngineKind::IdleOverlay => idle_overlay::update(b, r),
            EngineKind::FullSynchroAura => full_synchro_aura::update(b, r),
            EngineKind::Burst => burst::update(b, r),
            EngineKind::NaviWarp => navi_warp::update(b, r),
            EngineKind::StatusVisual => status_visual::update(b, r),
        },
    }
}

/// `object_genericDestroy`: drop reservations, free collision, free.
pub fn generic_destroy(b: &mut Battle, r: ObjectRef) {
    b.release_reservations(r);
    if let Some(c) = b.objects.get(r).collision {
        b.collision.free(c);
    }
    b.objects.free(r);
}

/// `object_subtractHP`: the HP down by `amount`, to 0; by EXE5's rules
/// also its side's gauge, and at 0 the side's rules asked
/// (`player::lose_hp_and_gauge`). Whether the register its callers read
/// next (r1) is left non-zero: the HP left, or at 0 the rules' answer
/// (EXE5's `applyDamageToPlayer` shows the hit by it).
pub fn subtract_hp(b: &mut Battle, r: ObjectRef, amount: u16) -> bool {
    if b.game_rules().intake.hp_loss == crate::content::HpLoss::Gauge {
        return player::lose_hp_and_gauge(b, r, amount);
    }
    if b.absorb_infinite_hp_damage(r, amount) {
        return true;
    }
    let o = b.objects.get_mut(r);
    o.hp = o.hp.saturating_sub(amount);
    o.hp != 0
}

/// `sub_801A29A`: thaw a frozen object.
pub fn thaw(b: &mut Battle, r: ObjectRef) {
    let Some(c) = b.objects.get(r).collision else { return };
    let s = b.collision.get_mut(c);
    s.f1 &= !crate::collision::f1::FROZEN;
    s.f2 &= !crate::collision::f1::FROZEN;
    s.status_timers[crate::collision::timer::FREEZE] = 0;
}

/// `sub_802CEC8`: a defensive-chip record goes when the navi that used
/// the chip is deleted (its HP reaches 0).
pub fn update_linked_registry(b: &mut Battle) {
    for side in 0..2 {
        if let Some(owner) = b.linked[side].owner
            && b.objects.get(owner).hp == 0
        {
            let alliance = b.objects.get(owner).alliance;
            b.clear_linked(alliance);
        }
    }
}

/// `sub_802CDFE`: age the per-side damage-carry records.
pub fn shift_damage_carry(b: &mut Battle) {
    for side in 0..2 {
        let c = &mut b.damage_carry[side];
        c.previous = c.this_tick;
        c.this_tick = 0;
    }
}

/// A chip's damage by its formula (`off_80109DC`, which the original
/// indexes with the chip's damage past 999; the table ends at formula 44).
pub fn chip_damage_formula(b: &Battle, id: saito_content_api::ChipHandle, side: u8, formula: &crate::content::DamageFormula) -> u16 {
    use crate::content::DamageFormula as F;
    // EXE5's: a fixed damage in the own-gauges mode.
    if let F::Count { operation_battle: Some(d), .. } = formula
        && b.round.flags & crate::battle::battle_flags::OWN_GAUGES != 0
    {
        return *d;
    }
    match formula {
        F::OpponentHp => opponent_hp(b, side),
        F::Count { of, by_count, .. } => {
            let n = counted(b, side, of);
            *by_count.get(n.min(by_count.len().saturating_sub(1))).unwrap_or_else(|| {
                panic!("chip {:?}'s damage by count has no counts", b.content.defs.chip(id).key)
            })
        }
        F::Gauge { full } => gauge_damage_or(b, side, full.unwrap_or(10)),
        F::HpLost { cap } => damage_taken(b, side, cap.unwrap_or(500)),
        F::HpLastDigits => hp_last_digits(b, side),
        F::HalfOpponentMaxHp => half_opponent_max_hp(b, side),
        F::NaviLevel { base, per_level } => navi_chip_damage(b, side, *base, *per_level),
        // What the content gave the side for the round (`crate::given`:
        // EXE5's team navis' own chips, their row at the side's level).
        F::Given(_) => b.given.damage(id, side).unwrap_or_else(|| {
            panic!("chip {:?}'s damage, a function of the side, wasn't asked as the round was set up", b.content.defs.chip(id).key)
        }),
        F::GaugeLevel { base } => gauge_level_damage(b, side, *base),
    }
}

/// `BattleState+0x90`: side 1's alive actors, from which the single-player
/// formulas read the opponents (the first three for side 0, the first one
/// for side 1).
fn single_player_opponents(b: &Battle, side: u8) -> impl Iterator<Item = ObjectRef> + '_ {
    let n = if side & 1 == 0 { 3 } else { 1 };
    b.round.alive_actors[1][..n].iter().flatten().copied()
}

/// `sub_8010A90`: the opponent's HP, at most 500: in link battles the other
/// side's player's, else the highest of the opponents'.
fn opponent_hp(b: &Battle, side: u8) -> u16 {
    let hp = if b.setup.settings.effects & crate::setup::effects::LINK != 0 {
        let Some(p) = b.player(side ^ 1) else {
            panic!("damage formula 0 reads the HP of a missing navi (sub_8010A90)");
        };
        b.objects.get(p).hp
    } else {
        single_player_opponents(b, side).map(|r| b.objects.get(r).hp).max().unwrap_or(0)
    };
    hp.min(500)
}

/// `sub_8010B78`: damage by how full the custom gauge is (the side's own
/// gauge plus 0x1500 in the own-gauges mode): 10 to 32 over the first
/// half, to 128 by seven eighths, to 255 short of full; a full gauge (or
/// more) gives 10.
pub(crate) fn gauge_damage(b: &Battle, side: u8) -> u16 {
    gauge_damage_or(b, side, 10)
}

/// [`gauge_damage`] with `full` for a full gauge (EXE4's formula 45 gives 0).
fn gauge_damage_or(b: &Battle, side: u8, full: u16) -> u16 {
    let gauge = if b.game_rules().flow.real_operation() {
        b.sides[side as usize & 1].gauge as u32
    } else if b.round.flags & crate::battle::battle_flags::OWN_GAUGES != 0 {
        b.sides[side as usize & 1].gauge as u32 + 0x1500
    } else {
        b.gauge.value as u32
    };
    let g = gauge >> 7;
    if g >= 0x80 {
        full
    } else if g <= 0x40 {
        (0x16 * g / 0x40 + 0xA) as u16
    } else if g <= 0x70 {
        (0x60 * (g - 0x40) / 0x30 + 0x20) as u16
    } else {
        (0x80 * (g - 0x70) / 0xF + 0x80) as u16
    }
}

/// EXE5's 0x0800EB1E (CusVolt's formulas 73 to 75): `base` plus 100 by the
/// gauge's level (the side's own gauge in the own-gauges mode, with
/// none of `sub_8010B78`'s 0x1500): 100 × level / 95 below level 96, 100 to
/// level 126, nothing from 127.
fn gauge_level_damage(b: &Battle, side: u8, base: u16) -> u16 {
    let gauge = if b.round.flags & crate::battle::battle_flags::OWN_GAUGES != 0 {
        b.sides[side as usize & 1].gauge as u32
    } else {
        b.gauge.value as u32
    };
    let level = gauge >> 7;
    if level < 96 {
        (100 * level / 95) as u16 + base
    } else if level <= 126 {
        100 + base
    } else {
        base
    }
}

/// `sub_8010BF0` (NumbrBl's): the last two digits of the side's player's
/// HP (0 without one).
fn hp_last_digits(b: &Battle, side: u8) -> u16 {
    b.player(side).map_or(0, |p| b.objects.get(p).hp % 100)
}

/// `sub_8010C06`: half the opponent's max HP, at most 999: in link battles
/// the other side's player's (0 without one), else the highest of the
/// opponents'.
fn half_opponent_max_hp(b: &Battle, side: u8) -> u16 {
    let max_hp = if b.setup.settings.effects & crate::setup::effects::LINK != 0 {
        let Some(p) = b.player(side ^ 1) else { return 0 };
        b.objects.get(p).max_hp
    } else {
        // Always the first three, whichever side.
        b.round.alive_actors[1][..3].iter().flatten().map(|&r| b.objects.get(r).max_hp).max().unwrap_or(0)
    };
    (max_hp >> 1).min(999)
}

/// `sub_8010BD0` (Muramasa's): the HP the side's player has lost, at most
/// `cap` (EXE6's 500, EXE5's 999). `sub_80103BC` (`Battle::player`) looks for the player among the
/// side's actors as spawned, but its loop never advances, so it only ever
/// checks the first slot four times: with no player there the damage is 0.
fn damage_taken(b: &Battle, side: u8, cap: u16) -> u16 {
    let Some(r) = b.player(side & 1) else { return 0 };
    let o = b.objects.get(r);
    // A signed difference, capped (an HP above the maximum would give a
    // negative damage, cut to 16 bits).
    let lost = o.max_hp as i32 - o.hp as i32;
    lost.min(cap as i32) as u16
}

/// What a `DamageFormula::Count` counts for `side`.
fn counted(b: &Battle, side: u8, of: &crate::content::Counted) -> usize {
    use crate::content::Counted as C;
    match *of {
        C::SideStat(n) => b.side_stats[side as usize & 1][n as usize & 0xF] as usize,
        // `object_dead_getPanelsTypeAllianceCount`: the field's panels.
        C::OwnPanels(t) => (1..=3u8)
            .flat_map(|y| (1..=6u8).map(move |x| (x, y)))
            .filter(|&(x, y)| b.field.panel(x, y).is_some_and(|p| p.kind == t && p.alliance == side))
            .count(),
        C::Panels(t) => (1..=3u8)
            .flat_map(|y| (1..=6u8).map(move |x| (x, y)))
            .filter(|&(x, y)| b.field.panel(x, y).is_some_and(|p| p.kind == t))
            .count(),
        // 0x0800E994: the turn byte less one, compared unsigned.
        C::TurnsBefore => (b.round.turn as u32).wrapping_sub(1) as usize,
    }
}

/// `sub_8010C50`: a link navi's chip's damage, from the side's player navi
/// (none: 0): its base, plus its step for each level of the navi's buster
/// attack (`sub_8012642`), up to 5.
fn navi_chip_damage(b: &Battle, side: u8, base: u8, per_level: u8) -> u16 {
    let Some(navi) = b.player(side) else { return 0 };
    let level = player::idle::buster_damage(b, navi).min(5);
    base as u16 + per_level as u16 * level
}

#[cfg(test)]
mod tests {
    /// NumbrBl's damage (formula 21) is the last two digits of its user's
    /// HP.
    #[test]
    fn formula_21_is_the_players_hp_mod_100() {
        use crate::content::testing;
        let stats = testing::stats(1000);
        let setup = testing::round_setup(testing::LINK_BATTLE, stats);
        let mut b = crate::battle::Battle::new(setup, testing::content());
        b.spawn_actors();
        b.run_objects();
        for (hp, want) in [(1234, 34), (100, 0), (99, 99)] {
            let p = b.player(1).unwrap();
            b.objects.get_mut(p).hp = hp;
            let formula = crate::content::DamageFormula::HpLastDigits;
            assert_eq!(super::chip_damage_formula(&b, testing::chip_handle(testing::SUN_GUN_3), 1, &formula), want, "HP {hp}");
        }
    }
}
