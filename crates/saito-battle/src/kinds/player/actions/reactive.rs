//! Reactive defensive chips: when a trap caught a hit (AntiDmg 0xBB,
//! AntiSwrd 0xBC, BodyGrd 0x157, or the AntiDmg program's stance), the
//! navi drops what it was doing and counterattacks: the rules'
//! `sub_801056A` (from idle and after each phase of some attacks) and
//! `sub_80105F2` (from the stance) set up the counter's attack and start
//! its action, AntiDmg's, AntiSwrd's or BodyGrd's (the original's 0x47,
//! 0x48 and 0x4B), which are the chips' content: the roles
//! `actions.anti_damage_counter`, `anti_sword_counter` and
//! `body_guard_counter` (the rules' roles). See docs/engine/chips.md §3.6.10.

use crate::actor::{request, status};
use crate::battle::Battle;
use crate::collision::f1;
use crate::content::ActionRole;
use crate::kinds::player::{
    EngineAction, NaviAction, ai, ai_mut, clear_flag1, clear_flag2, coll_mut, navi_action,
    reset_charge, set_attack, set_coordinates_from_panel, snap_to_future_panel,
};
use crate::object::ObjectRef;

/// The counter action a trap's request starts: AntiDmg's, AntiSwrd's, the
/// rules' guard (EXE5 DS's KnightMan's, 0x020989E6), or (none of them)
/// BodyGrd's.
fn counter_action(b: &Battle, requests: u32, body_guard: bool) -> NaviAction {
    let roles = b.roles();
    let h = if requests & request::ANTI_DAMAGE_TRIGGERED != 0 {
        roles.action(ActionRole::AntiDamageCounter)
    } else if requests & request::ANTI_SWORD_TRIGGERED != 0 {
        roles.action(ActionRole::AntiSwordCounter)
    } else if requests & request::GUARD != 0 {
        roles.action(ActionRole::Guard)
    } else if !body_guard {
        roles.action(ActionRole::AntiSwordCounter)
    } else {
        roles.action(ActionRole::BodyGuardCounter)
    };
    NaviAction::Content(h)
}

/// The trap requests that start a counter from idle or mid-attack.
pub(crate) const TRIGGERS: u32 =
    request::ANTI_DAMAGE_TRIGGERED | request::ANTI_SWORD_TRIGGERED | request::BODY_GUARD_TRIGGERED;

/// What both set-ups share: the attack's links cut, no longer controllable
/// or trap-armed (`sub_801031C(0x810)`), the hit that set the trap off
/// dropped (`sub_800E9FA`), the chip telop the other player sees (HUD).
fn drop_everything(b: &mut Battle, r: ObjectRef) {
    // sub_801DACC(0x40): the console's chip window goes, whichever navi
    // this is.
    crate::kinds::player::idle::hide_every_chip_window(b);
    b.objects.get_mut(r).related[0] = None;
    let a = ai_mut(b, r);
    a.overlay = None;
    a.status &= !(status::CONTROLLABLE | status::TRAP_ARMED);
    // sub_800E9FA
    clear_flag2(b, r, 0x3_01FE);
    let acc = &mut coll_mut(b, r).acc;
    acc.final_damage = 0;
    acc.element_damage = [0; 6];
}

/// `sub_801056A(requests, 0, 0)`: a trap chip caught a hit: the counter
/// takes the side's defensive-chip record's chip, damage and bonus
/// (`sub_802CE78`) and variant 0, and its action starts and runs its first
/// step now, or from the next tick by the navi's rules (EXE4's 0x0800C780).
pub(crate) fn counter(b: &mut Battle, r: ObjectRef) {
    let requests = ai(b, r).requests;
    drop_everything(b, r);
    let side = b.objects.get(r).alliance as usize & 1;
    let rec = if requests & request::GUARD != 0 {
        b.linked[side]
    } else {
        b.triggered_linked[side].take().unwrap_or(b.linked[side])
    };
    let anti_dmg_variant = b.game_rules().intake.anti_traps.anti_damage_chip_variant;
    let a = &mut ai_mut(b, r).attack;
    a.damage = rec.damage as u16;
    a.hit_param = (rec.damage >> 16) as u16;
    a.extra = rec.bonus;
    a.chip = rec.chip;
    a.element = 0;
    a.lockout = 0;
    a.variant = if requests & request::ANTI_DAMAGE_TRIGGERED != 0 && rec.chip.is_some() {
        anti_dmg_variant
    } else {
        0
    };
    let action = counter_action(b, requests, true);
    set_attack(b, r, action, 0);
    // The other player's console shows the trap chip's name (sub_801EB18;
    // not for the rules' guard, EXE5 DS's 0x020989AC).
    if let Some(chip) = rec.chip
        && requests & request::GUARD == 0
    {
        b.show_used_chip(side as u8, chip, rec.damage as u16, rec.bonus);
    }
    if b.game_rules().trap_counter == crate::content::StanceCounter::AtOnce {
        super::dispatch(b, r, action);
    }
}

/// Gen-1 (EXE2 `AE2E 0x08085D76..0x08085DC4` / `0x08085E46..0x08085E94`, EXE3
/// `A6BE 0x080B503E..0x080B508C` / `0x080B510C..0x080B515C`): an armed trap
/// immediately interrupts the navi's current non-dimming action or move,
/// runs `PlayerInterruptCleanup` (`0x080B572A`/`0x080B5750`, `0x080861D2`/
/// `0x080861F8`), clears the trap slot, and installs the counter action so
/// Stage B's `dispatch` executes step 0 on the same tick.
pub(crate) fn interrupt_counter(b: &mut Battle, r: ObjectRef) {
    let requests = ai(b, r).requests;
    if navi_action(b, r) == NaviAction::Engine(EngineAction::Move) {
        let (panel, fp) = {
            let o = b.objects.get(r);
            (o.panel, o.future_panel)
        };
        b.unreserve_panel(r, fp.x, fp.y);
        b.objects.get_mut(r).future_panel = panel;
        set_coordinates_from_panel(b, r);
        b.update_collision_panels(r);
    } else {
        snap_to_future_panel(b, r);
    }
    b.objects.get_mut(r).pos.z = 0;
    clear_flag1(b, r, f1::GUARD | f1::USING_ACTION | f1::MOVING | f1::UNTOUCHABLE);
    reset_charge(b, r);
    ai_mut(b, r).status &= !(status::MOVE_DIRECTIONS | status::CHIP_IN_PROGRESS);
    drop_everything(b, r);
    let side = b.objects.get(r).alliance as usize & 1;
    let rec = if requests & request::GUARD != 0 {
        b.linked[side]
    } else {
        let rec = b.triggered_linked[side].take().unwrap_or(b.linked[side]);
        b.clear_linked(side as u8);
        rec
    };
    let anti_dmg_variant = b.game_rules().intake.anti_traps.anti_damage_chip_variant;
    let a = &mut ai_mut(b, r).attack;
    a.damage = rec.damage as u16;
    a.hit_param = (rec.damage >> 16) as u16;
    a.extra = rec.bonus;
    a.chip = rec.chip;
    a.element = 0;
    a.lockout = 0;
    a.variant = if requests & request::ANTI_DAMAGE_TRIGGERED != 0 && rec.chip.is_some() {
        anti_dmg_variant
    } else {
        0
    };
    let action = counter_action(b, requests, true);
    set_attack(b, r, action, 0);
    if let Some(chip) = rec.chip
        && requests & request::GUARD == 0
    {
        b.show_used_chip(side as u8, chip, rec.damage as u16, rec.bonus);
    }
}

/// `sub_80105F2(requests, lockout, variant, damage)`: the AntiDmg
/// program's stance (action 0x5A) caught a hit: the counter keeps the
/// stance's damage word, lockout and variant (which the counters read:
/// EXE6's AntiDmg program sets 0, EXE5's ShadowSoul 1; no chip), and its
/// action starts: AntiDmg's, or AntiSwrd's for a sword hit. It runs from
/// the next tick, or at once by the navi's rules (EXE5's 0x0800E340).
pub(crate) fn stance_counter(b: &mut Battle, r: ObjectRef) {
    let requests = ai(b, r).requests;
    let (lockout, damage) = {
        let a = &ai(b, r).attack;
        (a.lockout, a.damage as u32 | (a.hit_param as u32) << 16)
    };
    drop_everything(b, r);
    let a = &mut ai_mut(b, r).attack;
    a.damage = damage as u16;
    a.hit_param = (damage >> 16) as u16;
    a.extra = 0;
    a.chip = None;
    a.element = 0;
    a.lockout = lockout;
    let action = counter_action(b, requests, false);
    set_attack(b, r, action, 0);
    if b.game_rules().stance_counter == crate::content::StanceCounter::AtOnce {
        super::dispatch(b, r, action);
    }
}
