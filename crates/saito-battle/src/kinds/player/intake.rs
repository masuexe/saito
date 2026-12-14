//! Stage A of the damage pipeline (`sub_801AC6C`): unregister the body
//! (resolving hits against whatever is on its panels), then turn this
//! tick's hit results into requests, statuses and the final damage. See
//! objects-and-player.md §H2 and field-collision-damage.md §4.1-§4.11.

use super::{
    ActorType, ai, ai_mut, battle_mode, clear_flag2, coll, coll_id, coll_mut, flag1, flag2, panel_kind,
    form_of, navi_of, refresh_abilities, reload_base_weapons, set_flag2, stats, stats_mut,
};
use crate::battle::{Battle, battle_flags};
use crate::collision::{CollisionData, f1, timer};
use crate::content::{EffectRole, SparkRole, StatusRole, StatusTimer};
use crate::object::{ObjectRef, Vec3};

/// `sub_801AC6C`.
pub(super) fn collect_hits(b: &mut Battle, r: ObjectRef) {
    // sprite_clearFinalPalette.
    b.objects.sprite_mut(r).look.white = false;
    if b.round.flags & battle_flags::FIGHTING == 0 {
        return;
    }
    b.remove_collision(coll_id(b, r));
    if b.is_battle_over() || flag1(b, r) & f1::DEAD != 0 {
        return;
    }
    // (EXE5's lava burns first: 0x080178EC; EXE4's a player's, 0x08013128.)
    crate::kinds::common::panel_burn(b, r, true);
    timing_guard_halve(b, r);
    let traps_first = b.game_rules().intake.anti_traps.before_barrier;
    if traps_first {
        anti_damage_traps(b, r);
    }
    barrier(b, r);
    standing_effects(b, r);
    // The side's rules, each tick (EXE5's light and dark: a dark MegaMan
    // clears the holy panel he stands on, 0x08017136; EXE6's call nothing).
    let side = b.objects.get(r).alliance;
    b.rules_navi_panel(side, r);
    b.rules_navi_intake(side, r);
    slide_triggers(b, r);
    // (EXE5's takes the hit's NaviCust bug before the HP bug drains: the
    // navi's game's intake rules.)
    let bugs_first = b.game_rules().intake.bugs_before_drain;
    drop_cursor_trap(b, r);
    if !traps_first {
        anti_damage_traps(b, r);
    }
    if bugs_first {
        bug_navicust(b, r);
    }
    hp_bug_drain(b, r);
    hit_bug(b, r);
    if !bugs_first {
        bug_navicust(b, r);
    }
    let prev_flinch_flash = flag2(b, r) & 0x6;
    hit_modifier_requests(b, r);
    counter_paralysis(b, r);
    navicust_hit_bug(b, r);
    let s = stats(b, r);
    // (TomahawkMan and TomahawkCross / TomahawkSoul: the navi's and the form's
    // `status_immune`; EXE5 gates the navi trait to 5DS via `navi_status_immune_effect`.)
    let navi_immune = navi_of(b, r).traits.has(crate::content::NaviTraits::STATUS_IMMUNE)
        && b.game_rules().intake.navi_status_immune_effect.is_none_or(|bit| b.setup.settings.effects & bit != 0);
    let immune = navi_immune || form_of(b, r).traits.has(crate::content::FormTraits::STATUS_IMMUNE);
    if !(immune || s.bugs.status_immunity) {
        apply_status(b, r);
    }
    lose_chip(b, r);
    drain_heal(b, r);
    armor_halve_non_weak(b, r);
    final_damage(b, r, prev_flinch_flash);
    tick_counter_window(b, r);
    count_stun_ticks(b, r);
    anger_trigger(b, r);
    hit_ends_submerged(b, r);
    pierce_ends_flash(b, r);
    guard_spark(b, r);
    if b.game_rules().intake.no_charge_drive {
        no_charge_timer(b, r);
    }
}

/// EXE5's 0x0800DBE0 (its intake's last step): with the no-charge state,
/// unless the battle is dimmed or paused, the drive's ticks run down (from
/// any count but 0 and 0xFFFF); their end asks for the stun strike (EXE5's
/// action 0x49: the drive's end).
fn no_charge_timer(b: &mut Battle, r: ObjectRef) {
    if ai(b, r).status & crate::actor::status::NO_CHARGE == 0 || b.is_dimmed() || b.paused {
        return;
    }
    let a = ai_mut(b, r);
    let t = a.no_charge_timer;
    if t == 0xFFFF || t == 0 {
        return;
    }
    a.no_charge_timer = t - 1;
    if t - 1 == 0 {
        a.requests |= crate::actor::request::STUN_STRIKE;
    }
}

/// The navi type's intake (EXE5's 0x08017688, EXE6's `sub_801A9B8`): a navi
/// no player controls takes its hits as a player does, without what only a
/// player has (the NaviCust's HP drain, hit bug and stat edits, the stunned
/// ticks and anger, the opponent's support Tango), with whatever status a
/// hit carries, and its drain hits credited to the other side's player
/// without its own healing (`sub_801A308`).
pub(super) fn collect_hits_navi(b: &mut Battle, r: ObjectRef) {
    b.objects.sprite_mut(r).look.white = false;
    if b.round.flags & battle_flags::FIGHTING == 0 {
        return;
    }
    b.remove_collision(coll_id(b, r));
    if b.is_battle_over() || flag1(b, r) & f1::DEAD != 0 {
        return;
    }
    crate::kinds::common::panel_burn(b, r, false);
    let traps_first = b.game_rules().intake.anti_traps.before_barrier;
    if traps_first {
        anti_damage_traps(b, r);
    }
    barrier(b, r);
    standing_effects(b, r);
    let side = b.objects.get(r).alliance;
    b.rules_navi_panel(side, r);
    b.rules_navi_intake(side, r);
    slide_triggers(b, r);
    drop_cursor_trap(b, r);
    if !traps_first {
        anti_damage_traps(b, r);
    }
    hit_bug(b, r);
    hit_modifier_requests(b, r);
    counter_paralysis(b, r);
    apply_status(b, r);
    lose_chip(b, r);
    drain_credit(b, r);
    final_damage(b, r, 0);
    tick_counter_window(b, r);
    hit_ends_submerged(b, r);
    pierce_ends_flash(b, r);
    guard_spark(b, r);
}

/// `object_addHP`: heal, up to MaxHP.
pub(super) fn add_hp(b: &mut Battle, r: ObjectRef, n: u32) {
    let o = b.objects.get_mut(r);
    o.hp = (o.hp as u32 + n).min(o.max_hp as u32) as u16;
}

/// EXE3 Timing Guard damage halving (`A6BE 0x080B4C04..0x080B4C3C` &
/// `0x080B55B8`): when armed during screen dimming, halves all accumulated
/// element damage buckets with ceiling rounding `(d + 1) >> 1` before barriers,
/// traps, and Holy Panel reduction. If any halved damage is non-zero, spawns
/// the Timing Guard impact effect (`14-05` anim 10, `z = 0`) and plays its
/// chime (`0x109`).
fn timing_guard_halve(b: &mut Battle, r: ObjectRef) {
    if !b.is_dimmed() || b.setup.settings.effects & crate::setup::effects::TIMING_GUARD == 0 {
        return;
    }
    let side = b.objects.get(r).alliance as usize & 1;
    if !b.timing_guard[side].active {
        return;
    }
    let sum: u32 = {
        let c = coll_mut(b, r);
        let mut total = 0u32;
        for d in &mut c.acc.element_damage[..6] {
            let v = (*d as u32 + 1) >> 1;
            *d = v as u16;
            total += v;
        }
        for d in &mut c.acc.raw_element_damage[..5] {
            *d = ((*d as u32 + 1) >> 1) as u16;
        }
        c.acc.elec_damage = ((c.acc.elec_damage as u32 + 1) >> 1) as u16;
        total
    };
    if sum > 0 {
        if let Some(look) = b.roles().try_effect(EffectRole::TimingGuard) {
            let o = b.objects.get(r);
            let pos = Vec3 { x: o.pos.x, y: o.pos.y, z: 0 };
            let flip = o.alliance & 1;
            crate::kinds::effect::spawn(b, pos, look, flip, 0, 0);
        }
        b.sound(crate::content::SoundRole::TimingGuard);
    }
}

/// Zero this tick's damage and hit results (a barrier or trap absorbed
/// the hit). `+0x8C` (element 5 / poison) is not touched.
fn absorb_hit(c: &mut CollisionData) {
    for d in &mut c.acc.element_damage[..5] {
        *d = 0;
    }
    c.acc.mood_damage = 0;
    c.acc.counter = 0;
    c.acc.drain_hits = 0;
    c.hit_mod_final = 0;
    // (EXE5's by-side modifiers go with it: an absorbed hit pushes nothing.)
    c.hit_mod_by_side = [0; 2];
    c.push_sides = 0;
    c.status_final = None;
    c.status_final2 = None;
    c.acc.inflicted_bugs = 0;
}

// ---- Barrier ---------------------------------------------------------------

/// A barrier's u16 HP view.
fn barrier_hp16(c: &CollisionData) -> u16 {
    c.barrier_hp
}

fn set_barrier_hp16(c: &mut CollisionData, v: u16) {
    c.barrier_hp = v;
    if v == 0 {
        c.barrier_threshold = 0;
    }
}

/// `sub_801A802`: barriers and auras absorb this tick's hits (fed by the
/// raw channel), wear down, time out and regrow (§4.2).
fn barrier(b: &mut Battle, r: ObjectRef) {
    let rule = b.game_rules().intake.barrier.clone();
    if b.paused && rule.stops_while_paused {
        return;
    }
    let dimmed = b.is_dimmed();
    let action = super::navi_action(b, r);
    // (A type that divides the damage on it divides what a barrier absorbs:
    // holy's halving.)
    let shift = {
        let c = coll(b, r);
        if c.barrier != 0 { b.game_rules().panels.rule(panel_kind(b, c.panel)).damage_shift as u32 } else { 0 }
    };
    let push_bits = b.game_rules().push_reading.collision_pushes;
    let c = coll_mut(b, r);
    let barrier = c.barrier;
    if barrier == 0 {
        return;
    }
    let mut spec = rule.rule_for(barrier);
    let regrowing = spec.regrow && barrier_hp16(c) == 0;
    if spec.wind_pops && !regrowing {
        match rule.wind {
            crate::content::BarrierWind::Pops if c.acc.raw_elements & 0x20 != 0 || c.acc.raw_hit_flags & 0xA20 != 0 => {
                // Popped (wind): absorbs everything until its visual clears it.
                let popped_id = rule.popped_id();
                c.barrier = popped_id;
                spec = rule.rule_for(popped_id);
                set_barrier_hp16(c, 0);
                c.barrier_saved_hmf = c.hit_mod_final;
            }
            crate::content::BarrierWind::TakesAway if c.acc.raw_hit_flags & 0x20 != 0 => {
                // Gone at once (EXE4's 0x08012E1E); the rest of the tick goes on
                // by the type it had.
                c.barrier = 0;
                set_barrier_hp16(c, 0);
            }
            crate::content::BarrierWind::TakesAwayPasses if c.acc.raw_hit_flags & 0x20 != 0 => {
                // Gone at once (EXE3's 0x080AD890): no absorbed hit, so wind damage & status pass through.
                c.barrier = 0;
                set_barrier_hp16(c, 0);
                return;
            }
            _ => {}
        }
    }
    if spec.regrow {
        if spec.regen_interval != 0 {
            let hp = barrier_hp16(c);
            if hp == 0 {
                if dimmed {
                    return;
                }
                let t = ((c.barrier_timer >> 8) as u8).wrapping_add(1);
                c.barrier_timer = (c.barrier_timer & 0xFF) | (t as u16) << 8;
                if t as u16 >= spec.regrow_ticks {
                    set_barrier_hp16(c, spec.regrow_hp);
                }
                return;
            }
            // Regenerates 1 HP every `regen_interval` ticks up to `regrow_hp`. At full HP the low
            // timer byte gets a stale register (the raw hit flags).
            let t = if hp < spec.regrow_hp {
                let t = (c.barrier_timer as u8).wrapping_add(1);
                if t >= spec.regen_interval {
                    set_barrier_hp16(c, hp + 1);
                    0
                } else {
                    t
                }
            } else {
                c.acc.raw_hit_flags as u8
            };
            c.barrier_timer = (c.barrier_timer & 0xFF00) | t as u16;
        } else if barrier_hp16(c) == 0 {
            if dimmed || (spec.regrow_blocked_by_status && matches!(action, super::NaviAction::Freeze | super::NaviAction::Bubble)) {
                return;
            }
            if rule.types.is_empty() && spec.id == 4 && rule.regrowing.is_none() {
                panic!("content error: a regrowing barrier, and the rules' barrier tick has no `regrowing`");
            }
            c.barrier_timer = c.barrier_timer.wrapping_add(1);
            if c.barrier_timer >= spec.regrow_ticks {
                set_barrier_hp16(c, spec.regrow_hp);
            }
            return;
        }
    } else if (spec.popped || rule.ticks_while_dimmed || !dimmed) && c.barrier_timer != 0xFFFF {
        // A popped barrier times out even while dimmed.
        let t = c.barrier_timer as i32 - 1;
        c.barrier_timer = t as u16;
        if t <= 0 {
            c.barrier = 0;
        }
    }
    // Elec breaks a barrier with `elec_pops` (and its damage counts double);
    // the weak element passes through.
    let breaks = if spec.elec_pops && c.acc.raw_element_damage[3] != 0 {
        c.acc.element_damage[3] = c.acc.element_damage[3].wrapping_add(c.acc.elec_damage);
        true
    } else {
        let e = c.barrier_weak as usize;
        e != 0 && *c.acc.raw_element_damage.get(e).expect("barrier weak element") != 0
    };
    if breaks {
        c.barrier = 0;
        c.barrier_timer = 0;
        c.barrier_hp = 0;
        return;
    }
    let mut sum: u32 = c.acc.raw_element_damage[..5].iter().map(|&d| d as u32).sum();
    sum = (sum + (1 << shift) - 1) >> shift;
    if !spec.threshold_aura || sum >= c.barrier_threshold as u32 {
        let left = c.barrier_hp as i32 - sum as i32;
        c.barrier_hp = left.max(0) as u16;
        if left <= 0 {
            if !spec.regrow && !spec.popped {
                c.barrier = 0;
            }
            c.barrier_timer = 0;
            c.barrier_hp = 0;
        }
    }
    absorb_hit(c);
    c.acc.exclamation = 0;
    c.acc.damage_multiplier = 0;
    c.acc.damage_elements = 0;
    c.acc.hit_flags &= !0x50;
    if let Some(bits) = push_bits {
        c.acc.hit_flags &= !bits.all_mask();
    }
    if spec.heals_owner && sum > 0 {
        add_hp(b, r, sum);
        let pos = b.objects.get(r).pos;
        let look = b.roles().effect(EffectRole::Recovery);
        crate::kinds::effect::spawn(b, pos, look, 0, 0, 0);
        b.sound(crate::content::SoundRole::Recovery);
    }
}

// ---- Panels ------------------------------------------------------------------

/// `sub_801A186`: the standing effects: the panel under the body does what
/// its type does to a body standing on it (its `stand`: poison's drain, a
/// drain of a body's element, EXE5's sea's, grass's heal); a type without
/// one zeroes the body's standing count. Not while dimmed or paused, nor
/// for a body without a region. (EXE4's, 0x08012FF2, has no pause test: its
/// player stops for pauses once in control, the rules' `paused_navi`, so it
/// never runs paused.)
fn standing_effects(b: &mut Battle, r: ObjectRef) {
    if b.is_dimmed() || b.paused || coll(b, r).region.is_none() {
        return;
    }
    let p = coll(b, r).panel;
    let Some(t) = b.field.panel(p.x, p.y).map(|p| p.kind) else { return };
    if b.call_panel(t, saito_content_api::PanelCall::Stand { body: r }).is_none() {
        coll_mut(b, r).standing_count = 0;
    }
}

/// `sub_801A36A`: what the panel under a navi does to it at rest (its
/// type's `rest`: EXE6's roads carry it) and at a move's end (consuming
/// MOVE_COMPLETE, or as its slide cooldown runs out: the type's `move_end`:
/// ice's slide or EXE4's push, EXE5's magnet's slide and sea's hold). The
/// cooldown counts down outside pauses and the dimming.
fn slide_triggers(b: &mut Battle, r: ObjectRef) {
    let mut cooldown_ended = false;
    if !b.paused && !b.is_dimmed() && ai(b, r).slide_cooldown != 0 {
        let a = ai_mut(b, r);
        a.slide_cooldown -= 1;
        cooldown_ended = a.slide_cooldown == 0;
    }
    if !cooldown_ended {
        let f = flag1(b, r);
        if f & (f1::DRAG | f1::MOVING) != 0 {
            return;
        }
        let kind = panel_kind(b, coll(b, r).panel);
        if b.call_panel(kind, saito_content_api::PanelCall::Rest { body: r }) == Some(saito_content_api::Value::Bool(true)) {
            return;
        }
        if f & f1::MOVE_COMPLETE == 0 {
            return;
        }
    }
    super::clear_flag1(b, r, f1::MOVE_COMPLETE);
    let p = coll(b, r).panel;
    let Some(kind) = b.field.panel(p.x, p.y).map(|p| p.kind) else { return };
    b.call_panel(kind, saito_content_api::PanelCall::MoveEnd { body: r });
}

// ---- NaviCust bugs and traps ------------------------------------------------------

/// `sub_8010230` (EXE4's 0x0800C164): the NaviCust HP bug drains 1 HP
/// every so many ticks (never below 1), by the rule `hp_drain`: its period
/// by the bug's level or the stat itself, and whether a pause holds it.
fn hp_bug_drain(b: &mut Battle, r: ObjectRef) {
    let rule = b.game_rules().hp_drain;
    if b.is_dimmed() || (rule.stops_while_paused && b.paused) || b.objects.get(r).hp <= 1 {
        return;
    }
    let period = rule.periods.period(stats(b, r).bugs.hp_drain);
    let a = ai_mut(b, r);
    if period != 0 {
        a.hp_drain_counter = a.hp_drain_counter.wrapping_add(1);
        if a.hp_drain_counter < period {
            return;
        }
        crate::kinds::subtract_hp(b, r, 1);
    }
    ai_mut(b, r).hp_drain_counter = 0;
}

/// `sub_802CFF8`: a cursor hit cancels the side's defensive chip.
fn drop_cursor_trap(b: &mut Battle, r: ObjectRef) {
    let side = b.objects.get(r).alliance;
    if coll(b, r).acc.damage_elements & 0x40 != 0 && b.linked[side as usize].chip.is_some() {
        b.clear_linked(side);
        b.sound(crate::content::SoundRole::Fade);
    }
}

/// `sub_802CEF4`: anti-damage traps (and the heat trap) swallow the hit
/// and raise a trap request (§4.3), as the game's rules say what each
/// catches (`intake.anti_traps`); where none caught it, the side's rules
/// may swallow it (`hit_guard`: EXE5 DS's 0x02063B72, KnightMan's guard).
fn anti_damage_traps(b: &mut Battle, r: ObjectRef) {
    let side = b.objects.get(r).alliance as usize;
    if ai(b, r).status & crate::actor::status::HEAT_TRAP != 0 && coll(b, r).acc.element_damage[1] == 0 {
        let d = &coll(b, r).acc.element_damage;
        if d[0] | d[2] | d[3] | d[4] != 0 {
            ai_mut(b, r).attack.marker = 1;
            b.sound(crate::content::SoundRole::Guard);
        }
        zero_trapped_hit(b, r);
        return;
    }
    // The trap the side's defensive-chip record holds.
    use crate::content::Trap;
    let chip = b.linked_trap(side as u8);
    let rules = b.game_rules().intake.anti_traps;
    let (trap, min, swallows_below) = if let Some(trap @ (Trap::AntiDamage | Trap::BodyGuard)) = chip {
        (trap, rules.damage_min as u32, false)
    } else if ai(b, r).status & crate::actor::status::TRAP_ARMED != 0 {
        (Trap::AntiDamage, 1, rules.armed_swallows_below)
    } else {
        if chip == Some(Trap::AntiSword) {
            use crate::actor::request::ANTI_SWORD_TRIGGERED;
            if ai(b, r).requests & ANTI_SWORD_TRIGGERED != 0 {
                zero_trapped_hit(b, r);
                return;
            }
            let ffc = coll(b, r).acc.hit_flags;
            if ffc & 0x2000 != 0 && ffc & rules.sword_spares == 0 {
                b.triggered_linked[side] = Some(b.linked[side]);
                ai_mut(b, r).requests |= ANTI_SWORD_TRIGGERED;
                zero_trapped_hit(b, r);
                return;
            }
        }
        if b.rules_hit_guard(side as u8, r) {
            zero_trapped_hit(b, r);
        }
        return;
    };
    if ai(b, r).requests & (crate::actor::request::ANTI_DAMAGE_TRIGGERED | crate::actor::request::BODY_GUARD_TRIGGERED) != 0 {
        zero_trapped_hit(b, r);
        return;
    }
    if coll(b, r).acc.hit_flags & 0xFF80_0000 == 0 {
        return;
    }
    let sum: u32 = coll(b, r).acc.element_damage[..5].iter().map(|&d| d as u32).sum();
    if sum < min {
        if swallows_below {
            zero_trapped_hit(b, r);
        }
        return;
    }
    if chip.is_some() {
        b.triggered_linked[side] = Some(b.linked[side]);
    }
    ai_mut(b, r).requests |=
        if trap == Trap::AntiDamage { crate::actor::request::ANTI_DAMAGE_TRIGGERED } else { crate::actor::request::BODY_GUARD_TRIGGERED };
    zero_trapped_hit(b, r);
}

/// The trap's ZERO path: the side's rules see the hit swallowed
/// (`hit_swallowed`: EXE5 DS's 0x02063BC2), then the hit and any running
/// paralysis, freeze and bubble are dropped, and the pending requests the
/// rules' `drops_requests` name.
fn zero_trapped_hit(b: &mut Battle, r: ObjectRef) {
    let side = b.objects.get(r).alliance;
    b.rules_hit_swallowed(side, r);
    let traps_first = b.game_rules().intake.anti_traps.before_barrier;
    let drops = b.game_rules().intake.anti_traps.drops_requests;
    let push_bits = b.game_rules().push_reading.collision_pushes;
    let c = coll_mut(b, r);
    absorb_hit(c);
    c.acc.exclamation = 0;
    c.acc.damage_multiplier = 0;
    c.acc.damage_elements = 0;
    c.acc.raw_elements = 0;
    c.status_timers[timer::PARALYZE] = 0;
    c.status_timers[timer::FREEZE] = 0;
    c.status_timers[timer::BUBBLE] = 0;
    if traps_first {
        // EXE2 `0x08085D76..0x08085D88` & EXE3 `0x080B5040..0x080B5050` / `0x080B50AE..0x080B50C0`:
        // clear the full incoming hit flags and raw barrier channel so subsequent barrier intake
        // and Shadow sword-break checks see no hit.
        for d in &mut c.acc.raw_element_damage[..5] {
            *d = 0;
        }
        c.acc.raw_hit_flags = 0;
        c.acc.hit_flags = 0;
    } else {
        c.acc.hit_flags &= !0x40;
        if let Some(bits) = push_bits {
            c.acc.hit_flags &= !bits.all_mask();
        }
    }
    c.f2 &= !drops;
}

/// `sub_801A6B4` and `sub_801A720`: the bugs a hit's code brings any
/// navi, which its side's rules say (`hit_bug`: EXE6's HP bug codes and its
/// paralyzing, blinding one), when a hit brought a code.
fn hit_bug(b: &mut Battle, r: ObjectRef) {
    if coll(b, r).acc.inflicted_bugs & 0xFF == 0 {
        return;
    }
    let side = b.objects.get(r).alliance;
    b.rules_hit_bug(side, r);
}

/// `sub_8014080` and `sub_80140EE` (an uninstall, without `undershirt`):
/// MegaMan's body programs go: SuperArmor, FloatShoe (the body back on the
/// ground), Undershirt, AirShoe and the B+Back special (in base form, the
/// navi's too). Link navis keep theirs. Whether the navi changes form (a
/// game's bug codes 0xFB and 0xF8 call it: their rules).
pub(crate) fn strip_body_programs(b: &mut Battle, r: ObjectRef, undershirt: bool) -> bool {
    if !super::is_megaman(b, r) {
        return false;
    }
    super::clear_flag1(b, r, f1::SUPERARMOR);
    stats_mut(b, r).super_armor = false;
    super::clear_flag1(b, r, f1::FLOATSHOE);
    let hm = super::body_hit_modifier(b);
    super::reset_body_types(b, r, false, hm);
    stats_mut(b, r).float_shoes = false;
    if undershirt {
        super::clear_flag1(b, r, f1::UNDERSHIRT);
        stats_mut(b, r).undershirt = false;
    }
    super::clear_flag1(b, r, f1::AIRSHOE);
    stats_mut(b, r).air_shoes = false;
    stats_mut(b, r).weapons.back_special = None;
    if super::in_base_form(b, r) {
        ai_mut(b, r).back_special = None;
    }
    true
}

/// `sub_80139F6` (EXE5's 0x0801103E): the navi takes its hit's NaviCust
/// bug (the code its collision's `inflicted_bugs` holds), which its side's
/// rules say what it does to (`navi_bug`: a game's table of its codes, a
/// stat each code below 0x64 names, by name); then, unless they spare it,
/// its weapon routines are reloaded, and where they edited its stats its
/// abilities and form flags come back first. The rules are asked on a tick
/// something hit it (a code, or the hit flags their answer may read: EXE5's
/// light MegaMan's).
fn bug_navicust(b: &mut Battle, r: ObjectRef) {
    let c = coll(b, r);
    if c.acc.inflicted_bugs != 0 || c.acc.hit_flags != 0 {
        let side = b.objects.get(r).alliance;
        match b.rules_navi_bug(side, r) {
            crate::rules::NaviBug::Spared => return,
            crate::rules::NaviBug::Edited => {
                refresh_abilities(b, r);
                super::form::refresh_form_flags(b, r);
            }
            crate::rules::NaviBug::Untouched => {}
        }
    }
    reload_base_weapons(b, r);
}

/// For tests and tools: side `side`'s navi takes bug `bugs` (the code, and its
/// argument in the high byte) as a hit's ([`bug_navicust`]).
pub fn take_navi_bug(b: &mut Battle, side: u8, bugs: u16) {
    let r = b.player(side).expect("the side's navi");
    coll_mut(b, r).acc.inflicted_bugs = bugs;
    bug_navicust(b, r);
}

// ---- Hit results -------------------------------------------------------------------

/// `sub_801AEB0` (EXE4's in 0x08013858): hit modifier bits to requests: 1
/// flinch (not with SuperArmor or anger), 2 flash, a push (the rules'
/// push bits: EXE6's 0x04-0x20, EXE4's 0x04-0x80) a slide, or with the
/// rules' drag bit (EXE6's 0x40, EXE4's the flinch bit) a drag. (EXE4's
/// sets no slide type: its slides read the push whatever the type, and
/// none but the push's is set in it.)
fn hit_modifier_requests(b: &mut Battle, r: ObjectRef) {
    let hm = coll(b, r).hit_mod_final;
    let read_pushes = match b.game_rules().hit_modifier.clone() {
        crate::content::HitModifierMode::Bitfield => {
            if !b.round.max_mode && flag1(b, r) & (f1::SUPERARMOR | f1::ANGER) == 0 && hm & 1 != 0 {
                set_flag2(b, r, 0x4);
            }
            if hm & 2 != 0 {
                set_flag2(b, r, 0x2);
            }
            true
        }
        crate::content::HitModifierMode::MaxIndexTable { table, read_pushes, dimmed_reactions, .. } => {
            // Gen-1 (AE2E `0x08085BE8`, A6BE `0x080B4D1A`): dimmed hits skip flinch and mercy flash.
            // OSS (`B6XJ OV0 0x0206E92C`, `dimmed_reactions = true`) queues them while dimmed (applied on undim).
            // EXE1 `MAX MODE` (`AREE 0x080566EC`: `navi[+0x0B] == 5`) skips flinch animation while keeping 78f mercy flash.
            if (!b.is_dimmed() || dimmed_reactions)
                && let Some(&entry) = table.get(hm as usize)
            {
                if !b.round.max_mode
                    && entry.knockback
                    && (entry.ignores_super_armor || flag1(b, r) & (f1::SUPERARMOR | f1::ANGER) == 0)
                {
                    set_flag2(b, r, 0x100);
                    clear_flag2(b, r, 0x4);
                    b.objects.get_mut(r).slide_type = 4;
                } else if !b.round.max_mode
                    && flag1(b, r) & f1::IRON_BODY == 0
                    && entry.flinch
                    && (entry.ignores_super_armor || flag1(b, r) & (f1::SUPERARMOR | f1::ANGER) == 0)
                {
                    set_flag2(b, r, 0x4);
                }
                if entry.flash {
                    set_flag2(b, r, 0x2);
                }
                if entry.requests != 0 {
                    set_flag2(b, r, entry.requests);
                }
                if dimmed_reactions && b.is_dimmed() && hm != 0 {
                    coll_mut(b, r).hit_mod_final = 0;
                }
            }
            read_pushes
        }
    };
    if read_pushes {
        let reading = &b.game_rules().push_reading;
        if hm & reading.mask() == 0 {
            return;
        }
        if hm & reading.drag_bit != 0 {
            set_flag2(b, r, 0x100);
            clear_flag2(b, r, 0x4);
            b.objects.get_mut(r).slide_type = 1;
        } else if flag1(b, r) & (f1::DRAG | f1::MOVING) == 0 {
            set_flag2(b, r, 0x10);
            b.objects.get_mut(r).slide_type = 1;
        }
    } else if let Some(bits) = b.game_rules().push_reading.collision_pushes {
        let hf = coll(b, r).acc.hit_flags;
        let blocked = flag1(b, r) & (f1::DRAG | f1::MOVING | f1::SLIDING | f1::IMMOBILIZED) != 0;
        if !b.is_dimmed() && !blocked && ((hf & bits.actor_right_mask() != 0) ^ (hf & bits.actor_left_mask() != 0)) {
            set_flag2(b, r, 0x10);
            b.objects.get_mut(r).slide_type = 1;
        }
    }
}

/// `sub_800EB26`: a counter hit paralyzes (150 ticks) instead of flinching
/// or flashing, unless a bubble status landed.
fn counter_paralysis(b: &mut Battle, r: ObjectRef) {
    if !b.game_rules().counter_hits {
        return;
    }
    let c = coll(b, r);
    let survives = c.status_final.is_some_and(|s| b.content.status(s).survives_counter)
        || c.status_final2.is_some_and(|s| b.content.status(s).survives_counter);
    if c.acc.hit_flags & 0x40 == 0 || survives {
        return;
    }
    let status = b.roles().status(StatusRole::CounterParalysis);
    let cm = coll_mut(b, r);
    cm.status_final = Some(status);
    cm.status_final2 = None;
    set_flag2(b, r, 0x4000);
    clear_flag2(b, r, 0x6);
}

/// `sub_8013F1E` (EXE5's 0x0801156E): a hit that asks the navi to flinch
/// or be dragged (the requests 0x104) is the side's rules' to hear of
/// (`navi_flinched`: the NaviCust's hit bug, the `hit_status` stat, behind
/// the game's gate, which may put a status in place of the hit's).
fn navicust_hit_bug(b: &mut Battle, r: ObjectRef) {
    if flag2(b, r) & 0x104 == 0 {
        return;
    }
    let side = b.objects.get(r).alliance;
    b.rules_navi_flinched(side, r);
}

/// `sub_801A554`: apply the status(es) the hit carried: set their timers and
/// raise their requests (§4.8).
fn apply_status(b: &mut Battle, r: ObjectRef) {
    let (s1, s2) = {
        let c = coll(b, r);
        (c.status_final, c.status_final2)
    };
    if let Some(s) = s1 {
        take_status(b, r, s);
    }
    if let Some(s) = s2 {
        take_status(b, r, s);
    }
}

/// A6BE `0x080B5832`: clear Invis, mercy flash, and Mole/Submerged without
/// playing the Invis-end `Appear` SFX, restoring visibility immediately if
/// the target was mid-blink (including during dimming).
fn clear_stealth_on_paralyze(b: &mut Battle, r: ObjectRef) {
    let was_blinking = super::flag1(b, r) & (f1::INVISIBLE | f1::FLASHING) != 0;
    coll_mut(b, r).status_timers[timer::FLASH] = 0;
    super::clear_flag1(b, r, f1::INVISIBLE | f1::FLASHING);
    if was_blinking {
        b.objects.get_mut(r).set_visible(true);
    }
    super::cancel_submerged(b, r);
}

/// [`apply_status`]'s work for status `s`: its timer set and its requests
/// raised (the rules' `take_status` too: a bug's paralysis and blindness,
/// `sub_801A77A`).
pub(crate) fn take_status(b: &mut Battle, r: ObjectRef, s: saito_content_api::StatusHandle) {
    let e = b.content.status(s);
    let c = coll_mut(b, r);
    let t = match e.timer {
        StatusTimer::CollisionPanel => {
            // Garbage entries (the original's statuses past a group's end)
            // write the collision panel.
            c.panel.x = e.duration as u8;
            c.panel.y = (e.duration >> 8) as u8;
            return set_flag2(b, r, e.requests);
        }
        StatusTimer::Other(off) => panic!("status {} writes CollisionData+{off:#x}", b.content.defs.statuses[s.index()].key),
        t => t.timer().expect("one of the engine's status timers"),
    };
    c.status_timers[t] = e.duration;
    set_flag2(b, r, e.requests);
    if t == timer::PARALYZE {
        if e.requests & super::F2_VINE_BIND != 0 {
            // EXE3 Vine Bind (A6BE 0x080B4EF8): set VINE_BOUND immediately, clear Invis/Flash/Mole
            // (0x080B5832), and spawn EffectObj 0x16 wood-vines (0x080ADAC2) even while dimmed.
            super::set_flag1(b, r, f1::VINE_BOUND);
            clear_stealth_on_paralyze(b, r);
            if let Some(old) = coll_mut(b, r).vine_visual.take() {
                let o = b.objects.get_mut(old);
                if o.flags & crate::object::flags::ACTIVE != 0 {
                    o.state = crate::object::state::DESTROY;
                    o.action = 0;
                    o.phase = 0;
                    o.phase_init = 4;
                }
            }
            if let Some(kind) = b.roles().try_kind(crate::content::KindRole::VineVisual) {
                let (pos, alliance) = {
                    let o = b.objects.get(r);
                    (o.pos, o.alliance)
                };
                if let Some(v) = crate::kinds::spawn(b, kind, saito_content_api::SpawnAt::AfterCurrent, pos, [0; 4]) {
                    let o = b.objects.get_mut(v);
                    o.alliance = alliance;
                    o.related[0] = Some(r);
                    o.flags |= crate::object::flags::RUN_WHILE_DIMMED;
                    coll_mut(b, r).vine_visual = Some(v);
                }
            }
        } else {
            super::clear_flag1(b, r, f1::VINE_BOUND);
            clear_flag2(b, r, super::F2_VINE_BIND);
            {
                let c = coll_mut(b, r);
                c.vine_visual = None;
                c.vine_damage_timer = 0;
            }
            if b.game_rules().intake.paralyze_clears_flash {
                clear_stealth_on_paralyze(b, r);
            }
        }
    }
    if e.cancels_flinch {
        clear_flag2(b, r, 0x6);
    }
}

/// `sub_801A2CC`: chip destruction, a hit (self bit 0x10) that destroys the
/// chip the navi names and, of a player's hand, what its game's intake
/// rules say (`chip_destruction`): the next chip, or the hand.
fn lose_chip(b: &mut Battle, r: ObjectRef) {
    if coll(b, r).acc.hit_flags & 0x10 == 0 {
        return;
    }
    b.objects.get_mut(r).chip = None;
    if ai(b, r).actor_type != ActorType::Player {
        b.objects.get_mut(r).chips_held = 0;
        return;
    }
    let takes = b.game_rules().intake.chip_destruction;
    let hand = &mut b.hands[b.objects.get(r).alliance as usize];
    match takes {
        crate::content::ChipDestruction::Next => {
            if hand.ids.get(hand.cursor as usize).is_some_and(|id| id.is_some()) {
                hand.cursor += 1;
            }
        }
        crate::content::ChipDestruction::Hand => {
            hand.cursor = 0;
            hand.ids[..5].fill(None);
        }
    }
    // A chip asked for with none left to use: the request ends. EXE4's
    // intake does it (0x08013280 clears requests 0x0C once the hand is
    // gone). EXE5's 0x0801709A and EXE6's `sub_801A2CC` leave the request,
    // and the navi's idle then uses chip 0xFFFF: a record 0xFFFF places
    // past the chip table, other bytes in each ROM (the table's address
    // goes by version and region), so two consoles of different versions
    // wouldn't agree. The engine doesn't port that read: a deliberate
    // departure (docs/engine/chips.md §2.9).
    if super::next_chip(b, r).is_none() {
        ai_mut(b, r).requests &= !(crate::actor::request::CHIP | crate::actor::request::CHARGED_CHIP);
    }
}

/// `sub_801A324`: drain hits credit the attacker, who heals MaxHP/10 per
/// credit on its own next stage A.
fn drain_heal(b: &mut Battle, r: ObjectRef) {
    drain_credit(b, r);
    let a = ai_mut(b, r);
    let credits = a.drain_heal_credits as u32;
    a.drain_heal_credits = 0;
    let heal = (b.objects.get(r).max_hp / 10) as u32 * credits;
    if heal == 0 {
        return;
    }
    add_hp(b, r, heal);
    let pos = b.objects.get(r).pos;
    let look = b.roles().effect(EffectRole::Recovery);
    crate::kinds::effect::spawn(b, pos, look, 0, 0, 0);
    b.sound(crate::content::SoundRole::Recovery);
}

/// `sub_801A308`: drain hits credit the other side's player (`sub_801A324`'s
/// first part).
fn drain_credit(b: &mut Battle, r: ObjectRef) {
    let side = b.objects.get(r).alliance;
    let opponent = b.player(side ^ 1).expect("the opponent's player");
    let hits = coll(b, r).acc.drain_hits;
    let o = ai_mut(b, opponent);
    o.drain_heal_credits = o.drain_heal_credits.wrapping_add(hits as u8);
}

/// EXE1 `CalcMegaManArmorDamage` (`AREE 0x08002EEC`): when wearing an elemental
/// armor (`ARMOR_HALVE_NON_WEAK` and `def_elem != 0`), halve `(d + 1) >> 1` all
/// non-weakness element buckets (`Null` included) after barriers and guards.
fn armor_halve_non_weak(b: &mut Battle, r: ObjectRef) {
    if !form_of(b, r).traits.has(crate::content::FormTraits::ARMOR_HALVE_NON_WEAK) {
        return;
    }
    let def_elem = coll(b, r).element as usize;
    if def_elem == 0 {
        return;
    }
    let Some(weak_row) = b.content.rules().element_weakness.get(def_elem).copied() else {
        return;
    };
    let c = coll_mut(b, r);
    for (e, d) in c.acc.element_damage[..5].iter_mut().enumerate() {
        if weak_row[e] == 0 && *d != 0 {
            *d = (*d + 1) >> 1;
        }
    }
}

/// `object_calculateFinalDamage1`: sum the element damage (divided,
/// rounding up, per element by the shift of the panel's type under the
/// object: holy's halving), through the side's damage-carry record.
fn final_damage(b: &mut Battle, r: ObjectRef, prev_flinch_flash: u32) {
    let k = b.game_rules().panels.rule(panel_kind(b, b.objects.get(r).panel)).damage_shift as u32;
    let c = coll_mut(b, r);
    let mut sum = 0u32;
    for d in &mut c.acc.element_damage[..5] {
        let v = (*d as u32 + (1 << k) - 1) >> k;
        *d = v as u16;
        sum += v;
    }
    // A6BE 0x080AD82E..0x080AD83A -> 0x080ADBD8 (`Actor_TickVineBindDamage`):
    // Outside time-freeze, while VINE_BOUND, count down 60 ticks and add 30 Null
    // damage AFTER BarrierHandler & Holy Panel halving (and BEFORE CopyDmg / UnderShirt).
    if !b.is_dimmed() && !b.paused {
        let c = coll_mut(b, r);
        if c.f1 & f1::VINE_BOUND != 0 {
            let cur = if c.vine_damage_timer == 0 { 60 } else { c.vine_damage_timer };
            let next = cur - 1;
            if next == 0 {
                c.acc.element_damage[0] = c.acc.element_damage[0].wrapping_add(30);
                sum += 30;
            }
            c.vine_damage_timer = next;
        } else {
            c.vine_damage_timer = 0;
        }
    }
    // Act00_DamageIntake (AREE 0x08056E90): after armor, round the
    // combined damage once. Direct HP loss is outside these five buckets.
    if flag1(b, r) & f1::IRON_BODY != 0 {
        let divisor = b.game_rules().iron_body_divisor();
        sum = sum.div_ceil(u32::from(divisor));
    }
    let sum = damage_carry(b, r, sum);
    coll_mut(b, r).acc.final_damage = sum as u16;
    if let crate::content::HitModifierMode::MaxIndexTable { flinch_min_damage, .. } = b.game_rules().hit_modifier
        && flinch_min_damage > 0
        && (sum as u16) < flinch_min_damage
        && flag1(b, r) & f1::IRON_BODY == 0
        && flag2(b, r) & (0x100 | 0x8 | 0x20 | 0x40 | 0x80 | 0x10000 | 0x20000) == 0
    {
        // B6XJ OV0 0x0206EB72..0x0206EB88: hits dealing < 10 final damage
        // (without status/knockback/IronBody) skip both flinch and 78f mercy flash,
        // without erasing previously qualified dimmed or step-drain requests.
        clear_flag2(b, r, 0x6 & !prev_flinch_flash);
    }
}

/// `sub_802CE10`: the carry record adds last tick's damage to its target,
/// and otherwise records the side's largest damage this tick.
fn damage_carry(b: &mut Battle, r: ObjectRef, sum: u32) -> u32 {
    let rec = &mut b.damage_carry[b.objects.get(r).alliance as usize];
    if rec.target == Some(r) {
        return sum + rec.previous as u32;
    }
    if sum > rec.this_tick as u32 {
        rec.this_tick = sum as u16;
    }
    sum
}

/// `sub_801A420`: the counter window closes.
fn tick_counter_window(b: &mut Battle, r: ObjectRef) {
    let c = coll_mut(b, r);
    c.counter_timer = c.counter_timer.saturating_sub(1);
}

/// `sub_80143FC`: count the ticks spent flinching or paralyzed.
fn count_stun_ticks(b: &mut Battle, r: ObjectRef) {
    if !b.game_rules().emotion.enabled || b.is_dimmed() || b.paused {
        return;
    }
    let stunned = flag1(b, r) & (f1::FLINCHING | f1::PARALYZED) != 0;
    let a = ai_mut(b, r);
    a.stun_ticks = if stunned { a.stun_ticks.wrapping_add(1) } else { 0 };
}

/// `sub_80142DC`: anger after 120 stunned ticks or, where the rules say
/// (`emotion.anger_damage`: EXE6's and EXE5's 300; EXE4's 0x0800C540 none),
/// a tick's hits of that much damage (base MegaMan only).
fn anger_trigger(b: &mut Battle, r: ObjectRef) {
    if !b.game_rules().emotion.enabled
        || battle_mode(b) == 1
        || !super::is_megaman(b, r)
        || !super::in_base_form(b, r)
        || flag1(b, r) & f1::ANGER != 0
    {
        return;
    }
    let damage = b.game_rules().emotion.anger_damage;
    let hurt = damage.is_some_and(|d| coll(b, r).acc.final_damage >> 1 >= d >> 1);
    if ai(b, r).stun_ticks as i32 >= 0x78 || hurt {
        set_flag2(b, r, 0x200);
    }
}

/// `sub_8010198`: any hit ends the timed submerged state.
fn hit_ends_submerged(b: &mut Battle, r: ObjectRef) {
    if !b.game_rules().intake.hit_ends_submerged {
        return;
    }
    let c = coll_mut(b, r);
    if c.status_timers[timer::SUBMERGED] != 0 && c.acc.hit_flags != 0 {
        c.status_timers[timer::SUBMERGED] = 0;
    }
}

/// `sub_801A648`: a piercing hit (self bit 4, without 0x1000) ends the
/// flash.
fn pierce_ends_flash(b: &mut Battle, r: ObjectRef) {
    if b.paused || !b.game_rules().intake.pierce_ends_flash {
        return;
    }
    let c = coll_mut(b, r);
    let ffc = c.acc.hit_flags;
    if c.status_timers[timer::FLASH] != 0 && ffc & 4 != 0 && ffc & 0x1000 == 0 {
        c.status_timers[timer::FLASH] = 0;
    }
}

/// `object_spawnHiteffect`: a blocked hit shows a guard spark (one RNG
/// draw).
fn guard_spark(b: &mut Battle, r: ObjectRef) {
    if b.paused || coll(b, r).acc.hit_flags & 0x2_0000 == 0 {
        return;
    }
    b.sound(crate::content::SoundRole::Guard);
    let p = b.objects.get(r).pos;
    let pos = crate::kinds::spark::jitter(b, 0xF, Vec3 { z: p.z.wrapping_add(0x10_0000), ..p });
    let spark = b.roles().spark(SparkRole::Guard);
    crate::kinds::spark::spawn(b, r, pos, spark);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{Content, testing};
    use std::sync::Arc;

    /// A fight on the test content: the battle and side 1's navi (at (5,
    /// 2)), standing on ice at a move's end, the move's direction
    /// `direction`.
    fn on_ice(direction: u8) -> (Battle, ObjectRef) {
        let c = testing::content();
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        crate::content::testing::on(&mut setup, &c);
        let mut b = Battle::new(setup, c);
        b.spawn_actors();
        b.run_objects();
        b.round.flags |= battle_flags::FIGHTING;
        let r = b.player(1).unwrap();
        b.set_panel_type(5, 2, crate::content::testing::panel("ice"));
        super::super::set_flag1(&mut b, r, f1::AFFECTED_BY_ICE | f1::MOVE_COMPLETE);
        let c = coll_mut(&mut b, r);
        c.direction = direction;
        c.hit_mod_final = 0;
        (b, r)
    }

    /// The test content's ice (EXE6's: its `move_end`, exelib's
    /// `panel_types.ice_slides`): a move's end on it requests a slide by
    /// the rows (slide type 2), the move's end taken; an aqua body stays.
    /// (EXE4's ice pushes: saito-match's games tests.)
    #[test]
    fn ice_slides_by_its_rules() {
        let (mut b, r) = on_ice(3);
        slide_triggers(&mut b, r);
        assert_eq!((coll(&b, r).hit_mod_final, flag2(&b, r) & 0x10, b.objects.get(r).slide_type), (0, 0x10, 2));
        assert_eq!(flag1(&b, r) & f1::MOVE_COMPLETE, 0, "the move's end is taken");
        let (mut b, r) = on_ice(1);
        coll_mut(&mut b, r).element = 2;
        slide_triggers(&mut b, r);
        assert_eq!((flag2(&b, r) & 0x10, b.objects.get(r).slide_type), (0, 0), "an aqua body");
    }

    /// docs/design/exe4-map.md §18 item 7: the HP bug drains by the rule:
    /// EXE6's by level and held while paused, EXE4's every stat ticks
    /// through a pause.
    #[test]
    fn the_hp_bug_drains_by_the_rule() {
        use crate::content::{DrainPeriods, HpDrainRule, StatIsPeriod};
        let lost = |rule: Option<HpDrainRule>, paused: bool| {
            let (mut b, r) = on_ice(0);
            if let Some(rule) = rule {
                let mut c = (*b.content).clone();
                c.rules_mut().hp_drain = rule;
                b.content = Arc::new(c);
            }
            b.paused = paused;
            let side = b.objects.get(r).alliance as usize;
            b.stats[side].bugs.hp_drain = 3;
            b.objects.get_mut(r).hp = 100;
            let hp = b.objects.get(r).hp;
            for _ in 0..60 {
                hp_bug_drain(&mut b, r);
            }
            hp - b.objects.get(r).hp
        };
        let exe4 = HpDrainRule { periods: DrainPeriods::Stat(StatIsPeriod::Stat), stops_while_paused: false };
        assert_eq!(lost(Some(exe4), true), 20, "every third tick, paused or not");
        assert_eq!(lost(None, false), 60 / 40, "the test content's level 3: 40 ticks");
        assert_eq!(lost(None, true), 0, "held while paused");
    }

    /// docs/design/exe4-map.md §18 items 2 and 3: a push is a drag with the
    /// rules' drag bit: EXE6's 0x40 (its push bits 0x04 to 0x20), EXE4's the
    /// flinch bit (its push bits 0x04 to 0x80, 0x40 a push up). The requests
    /// of modifier `hm`: (flinch, slide, drag), and the slide type.
    #[test]
    fn a_push_drags_by_the_rules_bit() {
        let requests = |exe4: bool, hm: u8| {
            let (mut b, r) = on_ice(0);
            if exe4 {
                let mut c: Content = testing::build();
                c.define().unwrap_or_else(|e| panic!("{e}"));
                let rules = c.rules_mut();
                rules.push_reading.bits = 6;
                rules.push_reading.drag_bit = 0x01;
                rules.push_reading.shift = None;
                b.content = Arc::new(c);
            }
            coll_mut(&mut b, r).hit_mod_final = hm;
            hit_modifier_requests(&mut b, r);
            let f = flag2(&b, r);
            ((f & 0x4 != 0, f & 0x10 != 0, f & 0x100 != 0), b.objects.get(r).slide_type)
        };
        assert_eq!(requests(false, 0x44), ((false, false, true), 1));
        assert_eq!(requests(false, 0x05), ((true, true, false), 1));
        assert_eq!(requests(false, 0x41), ((true, false, false), 0), "0x40 alone is no push");
        assert_eq!(requests(true, 0x41), ((false, false, true), 1), "EXE4's push up with the flinch bit drags");
        assert_eq!(requests(true, 0x40), ((false, true, false), 1), "EXE4's push up alone slides");
        assert_eq!(requests(true, 0x01), ((true, false, false), 0));
    }

    /// A fight on the test content, its rules changed by `change`: the
    /// battle and side 1's navi, fighting, its body's region anchored.
    fn fight_with(change: impl FnOnce(&mut crate::content::Rules)) -> (Battle, ObjectRef) {
        let mut c: Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        change(c.rules_mut());
        let c = Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        crate::content::testing::on(&mut setup, &c);
        let mut b = Battle::new(setup, c);
        b.spawn_actors();
        b.run_objects();
        b.round.flags |= battle_flags::FIGHTING;
        let r = b.player(1).unwrap();
        (b, r)
    }

    /// The test content's lava (exelib's `panel_types.burn`, as EXE5's)
    /// burns no one while the battle is dimmed, spares a bubbled body, and
    /// burns another for 50 in fire, wearing no mood, the panel turning
    /// normal. (EXE4's burns a player dimmed too: saito-match's games
    /// tests.)
    #[test]
    fn lava_burns_by_its_rules() {
        let run = |dimmed: bool, status: u32| {
            let (mut b, r) = fight_with(|_| {});
            let p = coll(&b, r).panel;
            let lava = crate::content::testing::panel("lava");
            b.set_panel_type(p.x, p.y, lava);
            if dimmed {
                b.round.flags |= battle_flags::DIMMED;
            }
            super::super::set_flag1(&mut b, r, status);
            crate::kinds::common::panel_burn(&mut b, r, true);
            let c = coll(&b, r);
            (c.acc.element_damage[1], c.acc.mood_damage, b.field.panels[p.y as usize][p.x as usize].kind == lava)
        };
        assert_eq!(run(true, 0), (0, 0, true), "none while dimmed");
        assert_eq!(run(false, 0x8000_0000), (0, 0, true), "a bubbled body spared");
        assert_eq!(run(false, 0), (50, 0, false));
    }

    /// The test content's grass (`panel_types.grass(9)`, EXE6's) heals a
    /// wood body at 9 HP or less on the 180-tick count, a stronger one on
    /// the 20-tick count; poison drains a point every seventh tick.
    #[test]
    fn grass_heals_and_poison_drains_by_their_rules() {
        let stand = |kind: &str, hp: u16| {
            let (mut b, r) = fight_with(|_| {});
            let p = coll(&b, r).panel;
            b.set_panel_type(p.x, p.y, crate::content::testing::panel(kind));
            let o = b.objects.get_mut(r);
            o.element = 4;
            (o.hp, o.max_hp) = (hp, 100);
            b.round.cycles = [0, 1];
            let mut drained = Vec::new();
            for _ in 0..8 {
                standing_effects(&mut b, r);
                drained.push(coll(&b, r).acc.element_damage[5]);
            }
            (b.objects.get(r).hp, drained, coll(&b, r).standing_count)
        };
        assert_eq!(stand("grass", 5).0, 5, "at 5 HP: the 180-tick count");
        assert_eq!(stand("grass", 50).0, 58, "at 50: the 20-tick count, which stays 0 here");
        let (_, drained, count) = stand("poison", 50);
        assert_eq!((drained, count), (vec![1, 1, 1, 1, 1, 1, 1, 2], 6));
    }

    /// A chip-destroying hit (hit flag 0x10) takes what the rule says of a
    /// player's hand: EXE6's the next chip (the test content's), EXE5's and
    /// EXE4's the hand; and a chip request with no chip left to use ends.
    /// The hand's cursor and chips after it, and the requests left.
    #[test]
    fn a_chip_destroying_hit_takes_the_next_chip_or_the_hand() {
        use crate::actor::request;
        use crate::content::ChipDestruction;
        let hit = |rule: Option<ChipDestruction>, cursor: u8| {
            let (mut b, r) = on_ice(0);
            if let Some(rule) = rule {
                let mut c = (*b.content).clone();
                c.rules_mut().intake.chip_destruction = rule;
                b.content = Arc::new(c);
            }
            let chip = testing::chip_handle(testing::SUN_GUN_3);
            let side = b.objects.get(r).alliance as usize;
            b.hands[side].ids = [Some(chip), Some(chip), Some(chip), None, None, None];
            b.hands[side].cursor = cursor;
            b.objects.get_mut(r).chip = Some(chip);
            ai_mut(&mut b, r).requests |= request::CHIP | request::BUSTER;
            lose_chip(&mut b, r);
            assert_eq!(b.hands[side].cursor, cursor, "no hit flag 0x10: nothing lost");
            coll_mut(&mut b, r).acc.hit_flags |= 0x10;
            lose_chip(&mut b, r);
            assert_eq!(b.objects.get(r).chip, None);
            let left = b.hands[side].ids.iter().filter(|id| id.is_some()).count();
            (b.hands[side].cursor, left, ai(&b, r).requests & (request::CHIP | request::BUSTER))
        };
        let both = request::CHIP | request::BUSTER;
        assert_eq!(hit(None, 0), (1, 3, both), "the next chip: the cursor past it, the request for the one after");
        assert_eq!(hit(None, 2), (3, 3, request::BUSTER), "the last chip: no chip left, the chip request ends");
        assert_eq!(hit(None, 3), (3, 3, request::BUSTER), "no chip at the cursor: it stays");
        let hand = Some(ChipDestruction::Hand);
        assert_eq!(hit(hand, 1), (0, 0, request::BUSTER), "the hand, the cursor back at its first chip");
    }

    #[test]
    fn max_index_table_decodes_flinch_flash_and_skips_bitfield_pushes() {
        use crate::content::{HitModifierEntry, HitModifierMode, SlideVector};
        let table = vec![
            HitModifierEntry::default(),
            HitModifierEntry { flinch: true, flash: true, ignores_super_armor: false, knockback: false, requests: 0 },
            HitModifierEntry { flinch: true, flash: true, ignores_super_armor: true, knockback: false, requests: 0 },
            HitModifierEntry { flinch: false, flash: false, ignores_super_armor: false, knockback: false, requests: 0x100 },
        ];
        let run = |hm: u8, super_armor: bool| {
            let (mut b, r) = fight_with(|rules| {
                rules.hit_modifier = HitModifierMode::MaxIndexTable { table: table.clone(), read_pushes: false, flinch_min_damage: 0, dimmed_reactions: false, damage_breaks_freeze: false };
            });
            if super_armor {
                super::super::set_flag1(&mut b, r, f1::SUPERARMOR);
            }
            coll_mut(&mut b, r).hit_mod_final = hm;
            hit_modifier_requests(&mut b, r);
            let f2 = flag2(&b, r);
            b.objects.get_mut(r).slide_type = 1;
            let slide = super::super::reactions::slide_vector(&b, r);
            (f2 & 0x4 != 0, f2 & 0x2 != 0, f2 & 0x100 != 0, slide)
        };
        assert_eq!(run(0, false), (false, false, false, SlideVector::NONE));
        assert_eq!(run(1, false), (true, true, false, SlideVector::NONE));
        assert_eq!(run(1, true), (false, true, false, SlideVector::NONE), "entry 1 respects SuperArmor");
        assert_eq!(run(2, true), (true, true, false, SlideVector::NONE), "entry 2 pierces SuperArmor");
        assert_eq!(run(3, false), (false, false, true, SlideVector::NONE), "entry 3 raises custom request");
        assert_eq!(run(99, false), (false, false, false, SlideVector::NONE), "out-of-range index is a no-op");
    }

    #[test]
    fn dual_status_applies_both_statuses_and_clears_on_absorb() {
        use crate::content::{StatusDef, StatusEffect, StatusTimer};
        let (mut b, r) = on_ice(0);
        let mut c = (*b.content).clone();
        let h1 = saito_content_api::StatusHandle(c.defs.statuses.len() as u16);
        c.defs.statuses.push(StatusDef {
            key: "test/paralyze".into(),
            effect: StatusEffect { timer: StatusTimer::Paralyze, duration: 90, requests: 0x4000, cancels_flinch: false, survives_counter: false },
        });
        let h2 = saito_content_api::StatusHandle(c.defs.statuses.len() as u16);
        c.defs.statuses.push(StatusDef {
            key: "test/confuse".into(),
            effect: StatusEffect { timer: StatusTimer::Confuse, duration: 180, requests: 0x0040, cancels_flinch: false, survives_counter: false },
        });
        b.content = Arc::new(c);

        let t1 = StatusTimer::Paralyze.timer().unwrap();
        let t2 = StatusTimer::Confuse.timer().unwrap();
        coll_mut(&mut b, r).status_final = Some(h1);
        coll_mut(&mut b, r).status_final2 = Some(h2);
        apply_status(&mut b, r);
        assert_eq!(coll(&b, r).status_timers[t1], 90, "primary status timer applied");
        assert_eq!(coll(&b, r).status_timers[t2], 180, "secondary status timer applied simultaneously");
        assert_eq!(flag2(&b, r) & 0x4040, 0x4040, "both statuses' requests raised");

        // absorb_hit clears both status_final and status_final2.
        coll_mut(&mut b, r).status_final = Some(h1);
        coll_mut(&mut b, r).status_final2 = Some(h2);
        absorb_hit(coll_mut(&mut b, r));
        assert_eq!(coll(&b, r).status_final, None);
        assert_eq!(coll(&b, r).status_final2, None);
    }

    #[test]
    fn data_driven_barrier_table_allows_id_8_without_bubblewrap_collision() {
        use crate::content::BarrierTypeRule;
        use saito_content_api::api::BarrierSpec;
        use saito_content_api::{CollisionField, CoreApi, Value};

        // Custom barrier table: ID 8 is a plain 100-HP FirstBarrier (NOT BubbleWrap).
        let (mut b, r) = fight_with(|rules| {
            rules.intake.barrier.types = vec![
                BarrierTypeRule {
                    id: 8,
                    popped: false,
                    bubble: false,
                    wind_pops: true,
                    elec_pops: false,
                    regrow: false,
                    regrow_ticks: 0,
                    regrow_hp: 0,
                    regrow_blocked_by_status: false,
                    regen_interval: 0,
                    threshold_aura: false,
                    heals_owner: false,
                },
                BarrierTypeRule { id: 0x10, popped: true, ..BarrierTypeRule::plain(0x10) },
            ];
        });
        b.raise_barrier(r, BarrierSpec { id: Some(8), behavior: 0, hp: 100, threshold: 50, timer: 0xFFFF, weak_element: 0 }).unwrap();
        assert_eq!(b.collision_get(r, CollisionField::Barrier).unwrap(), Value::Int(1));
        assert_eq!(b.collision_get(r, CollisionField::Bubble).unwrap(), Value::Int(0), "ID 8 is NOT BubbleWrap in custom table");

        // 30 elec damage: does NOT pop/double via BubbleWrap elec rule; wears HP 100 -> 70 (threshold ignored).
        coll_mut(&mut b, r).acc.raw_element_damage[3] = 30;
        coll_mut(&mut b, r).acc.element_damage[3] = 30;
        barrier(&mut b, r);
        assert_eq!(coll(&b, r).barrier, 8);
        assert_eq!(coll(&b, r).barrier_hp, 70);
        assert_eq!(coll(&b, r).acc.element_damage[3], 0, "absorbed by barrier");

        // 80 damage depletes barrier completely to 0 (no regrow).
        coll_mut(&mut b, r).acc.raw_element_damage[0] = 80;
        coll_mut(&mut b, r).acc.element_damage[0] = 80;
        barrier(&mut b, r);
        assert_eq!(coll(&b, r).barrier, 0, "depleted plain barrier clears to 0");
        assert_eq!(coll(&b, r).barrier_hp, 0);

        // Contrast with default empty barrier table: ID 8 IS BubbleWrap.
        let (mut b_classic, r_classic) = on_ice(0);
        b_classic
            .raise_barrier(r_classic, BarrierSpec { id: Some(8), behavior: 1, hp: 1, threshold: 0, timer: 0xFFFF, weak_element: 0 })
            .unwrap();
        assert_eq!(b_classic.collision_get(r_classic, CollisionField::Bubble).unwrap(), Value::Int(1));
        // Non-elec hit pops BubbleWrap into regrow state (stays barrier == 8, hp == 0, regrows after 240 ticks).
        coll_mut(&mut b_classic, r_classic).acc.raw_element_damage[0] = 30;
        coll_mut(&mut b_classic, r_classic).acc.element_damage[0] = 30;
        barrier(&mut b_classic, r_classic);
        assert_eq!(coll(&b_classic, r_classic).barrier, 8, "classic BubbleWrap stays active to regrow");
        assert_eq!(coll(&b_classic, r_classic).barrier_hp, 0);
        assert_eq!(coll(&b_classic, r_classic).acc.element_damage[0], 0);
        for _ in 0..240 {
            barrier(&mut b_classic, r_classic);
        }
        assert_eq!(coll(&b_classic, r_classic).barrier_hp, 1, "classic BubbleWrap regrows after 240 ticks");

        // Elec hit destroys classic BubbleWrap permanently and doubles elec damage.
        coll_mut(&mut b_classic, r_classic).acc.raw_element_damage[3] = 30;
        coll_mut(&mut b_classic, r_classic).acc.element_damage[3] = 30;
        coll_mut(&mut b_classic, r_classic).acc.elec_damage = 30;
        barrier(&mut b_classic, r_classic);
        assert_eq!(coll(&b_classic, r_classic).barrier, 0, "elec permanently breaks classic BubbleWrap");
        assert_eq!(coll(&b_classic, r_classic).acc.element_damage[3], 60, "classic BubbleWrap doubles elec damage");
    }

    #[test]
    fn disabled_emotions_and_counter_hits_skip_counter_paralysis_and_anger() {
        let (mut b, r) = fight_with(|rules| {
            rules.counter_hits = false;
            rules.emotion = crate::content::EmotionRules::disabled();
        });
        assert!(b.game_rules().emotion.holdable().is_empty());

        // Counter paralysis is a no-op when counter_hits = false.
        coll_mut(&mut b, r).acc.hit_flags |= 0x40;
        counter_paralysis(&mut b, r);
        assert_eq!(coll(&b, r).status_final, None);
        assert_eq!(flag2(&b, r) & 0x4000, 0);

        // Mood/anger/stun ticks are all no-ops when emotion.enabled = false.
        let side = b.objects.get(r).alliance;
        let before_mood = b.stats[side as usize].mood;
        super::super::set_mood(&mut b, side, 0xFF);
        super::super::gain_mood(&mut b, side, 50);
        assert_eq!(b.stats[side as usize].mood, before_mood);

        ai_mut(&mut b, r).stun_ticks = 119;
        super::super::set_navi_action(&mut b, r, super::super::NaviAction::Flinch);
        count_stun_ticks(&mut b, r);
        anger_trigger(&mut b, r);
        assert_eq!(ai(&b, r).stun_ticks, 119);
        assert_eq!(ai(&b, r).anger, 0);
    }

    #[test]
    fn takes_away_passes_and_collision_pushes_work_with_barrier_and_traps() {
        use saito_content_api::{CoreApi, api::BarrierSpec};
        let (mut b, r) = fight_with(|rules| {
            rules.intake.barrier.wind = crate::content::BarrierWind::TakesAwayPasses;
            rules.hit_modifier = crate::content::HitModifierMode::MaxIndexTable {
                table: vec![Default::default(); 6],
                read_pushes: false,
                flinch_min_damage: 0,
                dimmed_reactions: false,
                damage_breaks_freeze: false,
            };
            rules.push_reading.collision_pushes = Some(crate::content::CollisionPushBits { right: 0x0400, left: 0x0800, actor_right: 0, actor_left: 0, obstacles_only: false });
        });
        b.raise_barrier(r, BarrierSpec { id: Some(1), behavior: 0, hp: 100, threshold: 0, timer: 0xFFFF, weak_element: 0 }).unwrap();

        // Non-wind push hit absorbed by barrier must also clear collision_pushes bits.
        {
            let acc = &mut coll_mut(&mut b, r).acc;
            acc.raw_element_damage[0] = 30;
            acc.element_damage[0] = 30;
            acc.hit_flags = 0x8000_0400;
            acc.raw_hit_flags = 0x8000_0400;
        }
        barrier(&mut b, r);
        assert_eq!(coll(&b, r).barrier, 1);
        assert_eq!(coll(&b, r).acc.element_damage[0], 0);
        assert_eq!(coll(&b, r).acc.hit_flags & 0x0C00, 0, "absorbed hit clears push bits");

        // Wind hit with TakesAwayPasses strips barrier AND lets damage & push pass through.
        {
            let acc = &mut coll_mut(&mut b, r).acc;
            acc.raw_element_damage[0] = 40;
            acc.element_damage[0] = 40;
            acc.hit_flags = 0x8000_0420;
            acc.raw_hit_flags = 0x8000_0420;
        }
        barrier(&mut b, r);
        assert_eq!(coll(&b, r).barrier, 0, "wind strips barrier");
        assert_eq!(coll(&b, r).acc.element_damage[0], 40, "TakesAwayPasses lets wind damage pass");
        assert_eq!(coll(&b, r).acc.hit_flags & 0x0400, 0x0400, "TakesAwayPasses keeps push bits");

        hit_modifier_requests(&mut b, r);
        assert_ne!(flag2(&b, r) & 0x10, 0, "collision_pushes sets slide request");
        assert_eq!(
            crate::kinds::player::reactions::slide_vector(&b, r),
            crate::content::SlideVector { dx: 1, dy: 0, tiles: 1 }
        );

        // zero_trapped_hit also clears collision_pushes bits.
        coll_mut(&mut b, r).acc.hit_flags = 0x8000_0840;
        zero_trapped_hit(&mut b, r);
        assert_eq!(coll(&b, r).acc.hit_flags & 0x0C00, 0, "trap clears push bits");
    }

    #[test]
    fn heals_owner_leaf_shield_heals_absorbed_sum_except_piercing_weakness() {
        use crate::content::BarrierTypeRule;
        use saito_content_api::CoreApi;
        use saito_content_api::api::BarrierSpec;

        let (mut b, r) = fight_with(|rules| {
            rules.intake.barrier.types = vec![BarrierTypeRule {
                id: 9,
                wind_pops: true,
                heals_owner: true,
                ..BarrierTypeRule::plain(9)
            }];
        });
        b.objects.get_mut(r).hp = 500;
        b.objects.get_mut(r).max_hp = 1000;
        b.raise_barrier(r, BarrierSpec { id: Some(9), behavior: 0, hp: 1, threshold: 0, timer: 1800, weak_element: 1 })
            .unwrap();

        // 80 Aqua damage (element 2 != weak_element 1): absorbed, barrier breaks, owner heals +80 HP (500 -> 580).
        coll_mut(&mut b, r).acc.raw_element_damage[2] = 80;
        coll_mut(&mut b, r).acc.element_damage[2] = 80;
        barrier(&mut b, r);
        assert_eq!(coll(&b, r).barrier, 0);
        assert_eq!(coll(&b, r).acc.element_damage[2], 0);
        assert_eq!(b.objects.get(r).hp, 580);

        // Re-raise LeafShld; 80 Fire damage (element 1 == weak_element 1): pierces straight to HP, NO heal!
        b.raise_barrier(r, BarrierSpec { id: Some(9), behavior: 0, hp: 1, threshold: 0, timer: 1800, weak_element: 1 })
            .unwrap();
        coll_mut(&mut b, r).acc.raw_element_damage[1] = 80;
        coll_mut(&mut b, r).acc.element_damage[1] = 80;
        barrier(&mut b, r);
        assert_eq!(coll(&b, r).barrier, 0);
        assert_eq!(coll(&b, r).acc.element_damage[1], 80, "Fire pierces LeafShld");
        assert_eq!(b.objects.get(r).hp, 580, "Fire hit does not heal owner");
    }

    #[test]
    fn armor_halve_non_weak_halves_non_weakness_including_null_and_leaves_weakness_at_1x() {
        let (mut b, r) = fight_with(|rules| {
            rules.element_weakness = [
                [0, 0, 0, 0, 0, 0],
                [0, 0, 0, 0, 1, 0], // Elec weak to Wood
                [0, 0, 0, 1, 0, 0], // Fire (Heat) weak to Aqua
                [0, 1, 0, 0, 0, 0], // Aqua weak to Elec
                [0, 0, 1, 0, 0, 0], // Wood weak to Fire
                [0, 0, 0, 0, 0, 0],
            ];
        });
        let mut c = (*b.content).clone();
        c.defs.forms[0].record.traits.0 |= crate::content::FormTraits::ARMOR_HALVE_NON_WEAK;
        b.content = Arc::new(c);
        b.objects.get_mut(r).hp = 500;
        b.objects.get_mut(r).max_hp = 500;

        // element 0 (Normal Armor): no halving at all.
        coll_mut(&mut b, r).element = 0;
        coll_mut(&mut b, r).acc.element_damage[0] = 35;
        armor_halve_non_weak(&mut b, r);
        assert_eq!(coll(&b, r).acc.element_damage[0], 35);

        // element 2 (HeatArmor, weak to Aqua = 3): Null(35)->18, Fire(21)->11, Aqua(50)->50 (1x weakness).
        coll_mut(&mut b, r).element = 2;
        coll_mut(&mut b, r).acc.element_damage[0] = 35;
        coll_mut(&mut b, r).acc.element_damage[2] = 21;
        coll_mut(&mut b, r).acc.element_damage[3] = 50;
        armor_halve_non_weak(&mut b, r);
        assert_eq!(coll(&b, r).acc.element_damage[0], 18);
        assert_eq!(coll(&b, r).acc.element_damage[2], 11);
        assert_eq!(coll(&b, r).acc.element_damage[3], 50);
    }
}
