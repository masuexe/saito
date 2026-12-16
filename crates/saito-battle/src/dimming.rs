//! The dimming service of dimming chips: the per-side dimming records
//! (`byte_203CF00`, one 0x50-byte record per side) and the phases every
//! dimming controller object goes through: start the dimming (battle
//! flag 4: everything but the allowed objects stands still), dim the
//! screen, show the telop, run the chip's effect (the controller's own),
//! brighten the screen, and end the dimming. A cut-in (the other
//! side's dimming chip used during the telop) makes the controllers wait
//! on each other. See docs/engine/chips.md §3.6.

use crate::battle::{Battle, FadeMode, battle_flags};
use crate::content::{BannerId, BannerRole, ChipTraits, SoundRole, Telops, Trap};
use saito_content_api::ChipHandle;
use crate::hud::{BannerStatus, Telop, TelopChip, TelopHidden};
use crate::kinds::common::{self, Progress};
use crate::object::{ObjectRef, state};

/// Where a side's dimming is (record +1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DimmingState {
    #[default]
    Idle = 0,
    /// A controller was registered.
    Registered = 1,
    /// Its name is (about to be) shown.
    ShowingName = 2,
    /// The telop was shown, but the other side's cut-in runs first.
    Waiting = 3,
    /// The chip's effect runs.
    Running = 4,
    /// Done; the dimming ends once the other side is done too.
    Ending = 5,
}

/// A side's dimming record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DimmingRecord {
    /// +0: the side whose dimming is current (both records are written
    /// together; a cut-in takes it over).
    pub owner: u8,
    pub state: DimmingState,
    /// +2: the chip can't be cut in on (chips 0x170 and up).
    pub no_cut_in: bool,
    /// +3: the side that started the dimming (both records).
    pub initiator: u8,
    /// +8: the side's controller object.
    pub controller: Option<ObjectRef>,
    /// +0xC: the navi that used the chip.
    pub user: Option<ObjectRef>,
}

/// How many times content has read each side's keys as they are while the
/// battle is dimmed (`dimmed_held`, `dimmed_pressed`, `dimmed_released`),
/// by key (its bit in `input::keys`): for what plays a side, to tell
/// whether a press now would be read (an AI aiming a chip that waits for
/// A). No part of the simulation: nothing in the battle reads it, and the
/// digest leaves it out. (Counted through a shared reference, as content
/// reads keys: atomics, so a battle stays `Sync`.)
#[derive(Debug, Default)]
pub struct KeyReads([[std::sync::atomic::AtomicU32; 16]; 2]);

impl KeyReads {
    /// The reads of `side`'s keys `keys` (a mask of `input::keys`) so far
    /// (wrapping).
    pub fn get(&self, side: u8, keys: u16) -> u32 {
        let reads = &self.0[side as usize & 1];
        (0..16).filter(|bit| keys & (1 << bit) != 0).fold(0u32, |n, bit| n.wrapping_add(reads[bit].load(std::sync::atomic::Ordering::Relaxed)))
    }

    /// A read of `side`'s key `key` (one bit of `input::keys`).
    pub(crate) fn note(&self, side: u8, key: u16) {
        self.0[side as usize & 1][key.trailing_zeros() as usize & 15].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Clone for KeyReads {
    fn clone(&self) -> KeyReads {
        let side = |s: usize| std::array::from_fn(|bit| std::sync::atomic::AtomicU32::new(self.0[s][bit].load(std::sync::atomic::Ordering::Relaxed)));
        KeyReads([side(0), side(1)])
    }
}

/// The controllers' screen fades step by 4: from a clear screen the dim
/// takes 16 ticks (from an already dimmed one, after a cut-in, 1), and the
/// undim 17.
const FADE_SPEED: u8 = 4;

/// The telops' banners: the local player's, and the other player's; none
/// where the game's telop has no banner of its own (the roles leave them
/// unfilled: EXE4's 0x0801650C lays the chip's name on the banner block,
/// or the other player's on the second block, in the banners' steps).
pub(crate) fn telop_banner(b: &Battle, remote: bool) -> Option<BannerId> {
    b.roles().try_banner(if remote { BannerRole::TelopRemote } else { BannerRole::Telop })
}

/// Show `telop` (EXE6's `sub_801E792` with banner 0x4C or 0x50; EXE4's
/// 0x08016454 and 0x080164B4), as the rules' `telops` say.
pub(crate) fn show(b: &mut Battle, telop: Telop) {
    let side = telop.side & 1;
    let remote = b.is_remote(side);
    match b.game_rules().effects.telops {
        Telops::Banners => {
            let banner = telop_banner(b, remote);
            if b.start_telop_banner(banner) {
                b.banner.telop = Some(telop);
            }
        }
        Telops::Apart => {
            let mut steps = b.game_rules().effects.banner;
            if b.game_rules().delayed_cut_in() {
                // B6XJ OV0 0x0206A7FC, 0x0206A9F8: allocate on the
                // first update, then count 60 ticks including the zoom.
                // The HUD ticks once on the frame the name is laid.
                steps.slide_in = 4;
                steps.hold = 60 - (steps.slide_in - 1);
                steps.slide_out = 3;
            }
            // (The other player's console lays it where it names the side's
            // used chip, in the name's place.)
            b.used_chips[side as usize] = None;
            if remote {
                // 0x080164B4: whatever the second block shows goes.
                b.remote_telop.lay_telop(telop, steps);
            } else if !b.banner.active || b.banner.telop.is_some() {
                // 0x08016454: not under a banner (0x0801627C); a telop that
                // shows goes.
                b.banner.lay_telop(telop, steps);
            }
        }
    }
}

/// `side`'s telop still shows, for the controller that waits on it: the
/// banner block, whatever shows there (`sub_801E754`), or where telops run
/// apart the side's own piece (EXE4's 0x08016440: the local player's telop;
/// 0x080164A4: the second block, the other player's telop or the name of
/// its used chip).
pub(crate) fn shows(b: &Battle, side: u8) -> bool {
    let side = side & 1;
    match b.game_rules().effects.telops {
        Telops::Banners => b.banner.status() != BannerStatus::Done,
        Telops::Apart if b.is_remote(side) => b.remote_telop.active || b.used_chips[side as usize].is_some(),
        Telops::Apart => b.banner.shows_telop(),
    }
}

/// What every controller knows about its chip (object +0x30 / +0x32): for
/// the name the HUD shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DimmingChip {
    /// None: the attack's chip field held none (the game's 0).
    pub chip: Option<ChipHandle>,
    /// The Atk+ / cross bonus, shown with the name for damaging chips.
    pub bonus: u16,
}

impl Battle {
    /// The trap `side`'s defensive-chip record holds, if its chip is one
    /// (`sub_802CE78` and the chip's trap).
    pub(crate) fn linked_trap(&self, side: u8) -> Option<Trap> {
        self.linked[side as usize & 1].chip.and_then(|h| self.content.chip(h).trap)
    }

    fn dimming(&mut self, side: u8) -> &mut DimmingRecord {
        &mut self.dimming[side as usize]
    }

    /// The HUD follows the controller still in play. Both records retain
    /// the last cut-in owner even after the waiting controller resumes.
    pub(crate) fn active_dimming_side(&self) -> Option<u8> {
        let owner = self.dimming[0].owner;
        [owner, owner ^ 1].into_iter().find(|&side| !out_of_the_way(self.dimming[side as usize].state))
    }

    /// `side` starts a dimming for `chip` with `controller`, used by `user`
    /// (action 0x15's and 0x1B's registration: `sub_800BF16` with the
    /// chip's cut-in rule).
    pub(crate) fn register_dimming(&mut self, side: u8, chip: Option<ChipHandle>, controller: ObjectRef, user: ObjectRef) {
        // (The original's test is the chip's place in its table: the chips
        // past the Program Advances.)
        let is_anti_recv = self
            .roles()
            .try_kind(crate::content::KindRole::AntiRecovery)
            .is_some_and(|k| self.objects.get(controller).kind == k);
        let no_cut_in = is_anti_recv || chip.is_some_and(|h| self.content.chip(h).traits.has(ChipTraits::NO_CUT_IN));
        self.start_dimming(side, no_cut_in, Some(controller), user);
    }

    /// `sub_800BF16`: `side` starts a dimming with `controller` (none if
    /// its spawn failed: the record waits for nothing), used by `user`;
    /// `no_cut_in`: the other side can't cut in on it. Its previous
    /// controller, if any, is told to end.
    pub(crate) fn start_dimming(&mut self, side: u8, no_cut_in: bool, controller: Option<ObjectRef>, user: ObjectRef) {
        for r in &mut self.dimming {
            r.initiator = side;
        }
        self.take_over_dimming(side, no_cut_in, controller, user);
    }

    /// `loc_800BF30(side, 0, controller)`: `side` cuts in on the other
    /// side's dimming (`sub_8017AB4`) with `controller` (none if its spawn
    /// failed), used by `user`: like `start_dimming`, but the initiator
    /// stays the other side, so the dimming ends when theirs does, and
    /// the cut-in chip can itself be cut in on.
    pub(crate) fn cut_in_dimming(&mut self, side: u8, controller: Option<ObjectRef>, user: ObjectRef) {
        let is_anti_recv = controller.is_some_and(|c| {
            self.roles()
                .try_kind(crate::content::KindRole::AntiRecovery)
                .is_some_and(|k| self.objects.get(c).kind == k)
        });
        self.take_over_dimming(side, is_anti_recv, controller, user);
    }

    /// `loc_800BF32`: `side` owns the dimming now; its record takes the
    /// controller.
    fn take_over_dimming(&mut self, side: u8, no_cut_in: bool, controller: Option<ObjectRef>, user: ObjectRef) {
        // sub_800B8AC
        for r in &mut self.dimming {
            r.owner = side;
        }
        if let Some(old) = self.dimming(side).controller {
            end_controller_now(self, old);
        }
        let rec = self.dimming(side);
        rec.no_cut_in = no_cut_in;
        rec.controller = controller;
        rec.user = Some(user);
        rec.state = DimmingState::Registered;
    }

    /// `sub_800B89C`: a side's dimming is over.
    fn clear_dimming(&mut self, side: u8) {
        let rec = self.dimming(side);
        rec.state = DimmingState::Idle;
        rec.controller = None;
    }
}

/// The cut-in flash (the role `effects.cut_in_flash`): 120 pixels up, below
/// the middle of the other side's area.
const CUT_IN_FLASH_Z: i32 = 0x78 << 16;

/// `sub_800B8EE(side)`: `side` cut in: a flash at panel (2 + 3 · the other
/// side, 4) and its sound, where the game has one (EXE4's 0x08008BB6 plays
/// none).
pub(crate) fn cut_in_flash(b: &mut Battle, side: u8) {
    let (x, y) = crate::kinds::player::panel_coordinates((side ^ 1) * 3 + 2, 4);
    let look = b.roles().effect(crate::content::EffectRole::CutInFlash);
    crate::kinds::effect::spawn(b, crate::object::Vec3 { x, y, z: CUT_IN_FLASH_Z }, look, 0, 0, 0);
    if b.roles().try_sound(SoundRole::CutIn).is_some() {
        b.sound(SoundRole::CutIn);
    } else {
        b.silent_cut_in = true;
    }
}

/// Kill a controller: it frees itself at its next update without its end
/// logic (state 8 with the phase initialized).
fn end_controller_now(b: &mut Battle, r: ObjectRef) {
    common::set_progress(b, r, Progress { phase_init: 4, ..Progress::DESTROY });
}

/// Idle, or already done: the other side lets a controller go on.
fn out_of_the_way(state: DimmingState) -> bool {
    matches!(state, DimmingState::Idle | DimmingState::Ending)
}

/// `object_timefreezeBegin` (the controller's init) starts the dimming if
/// its side started it.
pub fn begin(b: &mut Battle, r: ObjectRef) {
    let side = b.objects.get(r).alliance;
    // Its side's console hides the chip window (sub_801DACC(0x40)), or
    // every console, where the game's rules say (EXE4's).
    crate::kinds::player::idle::hide_chip_window(b, side as usize);
    if b.dimming[side as usize].initiator == side {
        b.set_flags(battle_flags::DIMMED);
    }
    // (dword_200F3B8[side] = 0: written, never read.)
    b.objects.get_mut(r).state = state::UPDATE;
    if b.game_rules().delayed_cut_in() && b.dimming[(side ^ 1) as usize].state == DimmingState::Waiting {
        // The field stayed dim throughout the flash. Start the new
        // chip's name on its next update, without another fade.
        advance(b, r, 1);
    }
}

/// Step to the controller's next action (actions are 4 apart).
fn advance(b: &mut Battle, r: ObjectRef, actions: u8) {
    let a = b.objects.get(r).action;
    common::set_action(b, r, a + 4 * actions);
}

/// `object_dimScreen`: dim the screen; on to the next action when done.
/// The timer counts the ticks.
pub fn dim_screen(b: &mut Battle, r: ObjectRef) {
    if b.objects.get(r).phase_init == 0 {
        b.fade.start(FadeMode::Dim, FADE_SPEED);
        let o = b.objects.get_mut(r);
        o.timer = 0;
        o.phase_init = 4;
    }
    let o = b.objects.get_mut(r);
    o.timer = o.timer.wrapping_add(1);
    if !b.fade.active() {
        advance(b, r, 1);
    }
}

/// `object_drawChipName`: once the other side isn't mid-dimming, show the
/// telop; after it, wait for a cut-in to finish, then run the
/// effect (the next action), or skip it if the user was deleted.
pub fn show_telop(b: &mut Battle, r: ObjectRef) {
    telop(b, r, true);
}

/// `sub_800BBA8`: a hidden chip's telop (the trap chips: the other player
/// sees "???", and the user too for some); unlike `show_telop`, the
/// effect is skipped whenever the user was deleted.
pub fn show_hidden_telop(b: &mut Battle, r: ObjectRef) {
    telop(b, r, false);
}

/// B6XJ OV0 0x0206B0D8..0x0206B19E. The current controller owns the
/// countdown, so both consoles sample the same press even if their
/// players run on opposite sides of this controller in the object list.
/// Return true while the name or the accepted response holds the effect.
fn delayed_cut_in(b: &mut Battle, r: ObjectRef, side: u8) -> bool {
    use crate::content::ChipFlags;
    use crate::setup::effects;

    const FLASH: u8 = 4;
    const HAND_OVER: u8 = 8;
    let other = side ^ 1;
    match b.objects.get(r).phase {
        FLASH => {
            b.sound(SoundRole::CutIn);
            if let Some(user) = b.player(side) {
                let mut pos = b.objects.get(user).pos;
                pos.x += if side == 0 { 16 << 16 } else { -16 << 16 };
                pos.z += 48 << 16;
                let look = b.roles().effect(crate::content::EffectRole::CutInFlash);
                crate::kinds::effect::spawn(b, pos, look, 0, 0, 0);
            }
            let o = b.objects.get_mut(r);
            o.timer = 30;
            o.phase = HAND_OVER;
            true
        }
        HAND_OVER => {
            let o = b.objects.get_mut(r);
            o.timer -= 1;
            if o.timer == 0 {
                o.phase = 0;
                if let Some(user) = b.player(other) && b.hands[other as usize].next_chip().is_some() {
                    crate::kinds::player::cut_in(b, user);
                }
                return false;
            }
            true
        }
        _ => {
            if !shows(b, side) {
                return false;
            }
            let o = b.objects.get_mut(r);
            o.timer = o.timer.saturating_sub(1);
            if o.timer != 0 || b.dimming[side as usize].no_cut_in
                || b.setup.settings.effects & (effects::LINK | effects::NO_CUT_IN) != effects::LINK
            {
                return true;
            }
            // 0x0206B1C8 and 0x0206B1E0 check ChipTable[+0x0B] bit 0
            // for BOTH chips. A PA or Escape can neither interrupt nor
            // be interrupted, even with unrestricted folder rules.
            if let Some(a) = b.player_actor(other)
                && b.actors.get(a).dimmed_pad.pressed & crate::input::keys::A != 0
                && let Some(chip) = b.hands[other as usize].next_chip()
                && b.content.chip(chip).flags.has(ChipFlags::DIMMING)
                && !b.content.chip(chip).traits.has(ChipTraits::NO_CUT_IN)
            {
                let block = if b.is_remote(side) { &mut b.remote_telop } else { &mut b.banner };
                block.active = false;
                b.objects.get_mut(r).phase = FLASH;
            }
            true
        }
    }
}

fn telop(b: &mut Battle, r: ObjectRef, no_cut_in_runs: bool) {
    let side = b.objects.get(r).alliance;
    let other = side ^ 1;
    if b.objects.get(r).phase_init == 0 {
        b.dimming(side).state = DimmingState::ShowingName;
        if !matches!(b.dimming[other as usize].state, DimmingState::Waiting | DimmingState::Idle) {
            return;
        }
        // (The HUD's other parts hide.) The telop: the chip's name, with its
        // damage and bonus for damaging chips. A hidden chip's shows the
        // other player "????", and its user too if its fourth parameter
        // says so.
        let hidden = match (no_cut_in_runs, b.objects.get(r).params[3]) {
            (true, _) => TelopHidden::No,
            (false, 1) => TelopHidden::FromBoth,
            (false, _) => TelopHidden::FromOpponent,
        };
        start_telop(b, r, side, hidden);
        b.sound(SoundRole::Telop);
        if b.game_rules().delayed_cut_in() {
            b.objects.get_mut(r).timer = 8;
        }
        b.objects.get_mut(r).phase_init = 4;
        return;
    }
    if b.game_rules().delayed_cut_in() {
        if delayed_cut_in(b, r, side) {
            return;
        }
    } else if shows(b, side) {
        return;
    }
    // sub_800B8C2: a cut-in took the dimming over.
    if b.dimming[side as usize].owner != side && !out_of_the_way(b.dimming[other as usize].state) {
        b.dimming(side).state = DimmingState::Waiting;
        return;
    }
    b.dimming(side).state = DimmingState::Running;
    let rec = b.dimming[side as usize];
    let user_alive = rec.user.is_some_and(|u| b.objects.get(u).hp != 0);
    advance(b, r, if (no_cut_in_runs && rec.no_cut_in) || user_alive { 1 } else { 2 });
}

/// The telop of controller `r`, `side`'s (`sub_801E792` with banner 0x4C
/// or 0x50, the controller's chip, and for a chip whose damage shows the
/// controller's damage and the chip's bonus): what it says is
/// presentation, kept with the banner.
fn start_telop(b: &mut Battle, r: ObjectRef, side: u8, hidden: TelopHidden) {
    let o = b.objects.get(r);
    let named = o.telop_chip;
    // A controller's zeroed chip field names the zeroed chip.
    let chip = named.and_then(|c| c.chip.or_else(|| b.zeroed_chip()));
    let shows_damage = b.game_rules().effects.telop_shows_damage
        && chip.is_some_and(|c| b.content.chip(c).flags.0 & crate::content::ChipFlags::HAS_DAMAGE != 0);
    let (damage, bonus) = match named {
        Some(c) if shows_damage => (c.damage.unwrap_or(o.damage), c.bonus),
        _ => (0, 0),
    };
    let centered = named.is_some_and(|c| c.centered);
    show(b, Telop { side, chip, damage: damage & 0x7FF, doubled: damage & 0x8000 != 0, bonus: bonus & !0x7800, hidden, centered, escape: false });
    // sub_801BED6(0x10000): a used chip's name makes way, where the game's
    // does.
    if b.game_rules().effects.used_chips_end_early {
        b.used_chips = [None; 2];
    }
}

/// A telop for a controller whose effect may already run (`sub_800BA8A`,
/// the controller's name after the chip's own check): on its first tick,
/// once the other side isn't mid-dimming (a record already running stays
/// so), the telop, naming `chip` unless the controller's names one, and its
/// sound; then, once the banner is done and no cut-in holds the side, the
/// side's dimming runs: true. What follows is the caller's (unlike
/// `show_telop`, the chip's cut-in rule doesn't decide it).
pub fn telop_running(b: &mut Battle, r: ObjectRef, chip: Option<ChipHandle>) -> bool {
    let side = b.objects.get(r).alliance;
    let other = side ^ 1;
    if b.objects.get(r).phase_init == 0 {
        if b.dimming[side as usize].state != DimmingState::Running {
            b.dimming(side).state = DimmingState::ShowingName;
            if !matches!(b.dimming[other as usize].state, DimmingState::Waiting | DimmingState::Idle) {
                return false;
            }
        }
        if b.objects.get(r).telop_chip.is_none() {
            b.objects.get_mut(r).telop_chip = Some(TelopChip { chip, bonus: 0, damage: None, centered: false });
        }
        start_telop(b, r, side, TelopHidden::No);
        b.sound(SoundRole::Telop);
        b.objects.get_mut(r).phase_init = 4;
        return false;
    }
    if shows(b, side) {
        return false;
    }
    if b.dimming[side as usize].owner != side && !out_of_the_way(b.dimming[other as usize].state) {
        b.dimming(side).state = DimmingState::Waiting;
        return false;
    }
    b.dimming(side).state = DimmingState::Running;
    true
}

/// The navi that used `side`'s dimming chip (the record's +0xC; none once
/// the dimming changed sides, `turn`).
pub fn user(b: &Battle, side: u8) -> Option<ObjectRef> {
    b.dimming[side as usize & 1].user
}

/// `side`'s dimming runs its effect from now (the record's state 4).
pub fn run(b: &mut Battle, side: u8) {
    b.dimming(side & 1).state = DimmingState::Running;
}

/// A telop for `side` naming `chip`, without damage (`sub_801E792` with
/// the side's banner), and its sound: AntiNavi's (`sub_800BE2C`; EXE5's
/// 0x0800A44C, EXE4's 0x08008FD4), which ends no used chip's name: unlike
/// a dimming chip's own telop it has no `sub_801BED6(0x10000)`, so the
/// other player's chip stays named beside it, or over it.
pub fn chip_telop(b: &mut Battle, side: u8, chip: Option<ChipHandle>) {
    let side = side & 1;
    show(b, Telop { side, chip, damage: 0, doubled: false, bonus: 0, hidden: TelopHidden::No, centered: false, escape: false });
    b.sound(SoundRole::Telop);
}

/// `side`'s telop is done (`shows`).
pub fn telop_done(b: &Battle, side: u8) -> bool {
    !shows(b, side)
}

/// The dimming changes sides (`sub_800BE2C`'s): controller `r`'s side's
/// dimming is over (its user stays recorded), and `r` takes the other side,
/// which now owns, runs and started the dimming (its own controller, if
/// any, is told to end).
pub fn turn(b: &mut Battle, r: ObjectRef) {
    let side = b.objects.get(r).alliance & 1;
    // sub_800B89C
    b.clear_dimming(side);
    let taker = side ^ 1;
    b.objects.get_mut(r).alliance = taker;
    // sub_800B8AC
    for rec in &mut b.dimming {
        rec.owner = taker;
    }
    b.dimming(taker).state = DimmingState::Running;
    if let Some(c) = b.dimming[taker as usize].controller {
        end_controller_now(b, c);
    }
    for rec in &mut b.dimming {
        rec.initiator = taker;
    }
}

/// `sub_80E1352(user, 0)`: the user vanishes while what its chip brought
/// acts (its barrier visual, status visuals, charge glow, Full Synchro
/// aura and the HUD with it).
pub fn hide_user(b: &mut Battle, user: ObjectRef) {
    b.objects.get_mut(user).set_visible(false);
    set_vanished(b, user, true);
    // Its console's chip icons go (sub_801DACC(2)).
    let side = b.objects.get(user).alliance as usize & 1;
    b.chip_hud[side].icons = false;
    set_barrier_visual_shown(b, user, false);
    set_links_visible(b, user, false);
    set_charge_glow(b, user, false);
    if let Some(aura) = b.objects.get(user).actor.and_then(|a| b.actors.get(a).full_synchro_aura) {
        crate::kinds::full_synchro_aura::hide(b, aura);
    }
}

/// `sub_80E1352(user, 0xF)`: the user vanishes, but its barrier visual,
/// its confusion and blindness visuals and the HUD stay (BugFix's glow).
pub fn hide_user_sparing(b: &mut Battle, user: ObjectRef) {
    b.objects.get_mut(user).set_visible(false);
    set_vanished(b, user, true);
    set_charge_glow(b, user, false);
    if let Some(aura) = b.objects.get(user).actor.and_then(|a| b.actors.get(a).full_synchro_aura) {
        crate::kinds::full_synchro_aura::hide(b, aura);
    }
}

/// `sub_80E13DC`: the user is back: visible unless submerged or
/// hidden by the viewer's blindness.
pub fn show_user(b: &mut Battle, user: ObjectRef) {
    let o = b.objects.get(user);
    let f1 = o.collision.map(|c| b.collision.get(c).f1).unwrap_or(0);
    // sub_800EB6C: the other side's navi stays hidden from a blind viewer
    // (each console's rule, decided for both viewers).
    let alliance = o.alliance;
    let submerged = f1 & crate::collision::f1::SUBMERGED != 0;
    let shown = [0u8, 1].map(|v| (!submerged && b.sees(v, alliance)) || b.visible_to(user, v));
    b.set_visible_by_viewer(user, shown);
    set_vanished(b, user, false);
    // Its console's chip icons are back (sub_801DA48(2)).
    let side = b.objects.get(user).alliance as usize & 1;
    b.chip_hud[side].icons = true;
    set_barrier_visual_shown(b, user, true);
    set_links_visible(b, user, true);
    set_charge_glow(b, user, true);
    if let Some(aura) = b.objects.get(user).actor.and_then(|a| b.actors.get(a).full_synchro_aura) {
        crate::kinds::full_synchro_aura::show(b, aura);
    }
}

/// `sub_80E146C` (`sub_80E14EC` for an actor that isn't a player: EXE5's
/// Django shutting a navi in his coffin): the actor vanishes, its barrier
/// visual and its confusion and blindness visuals with it. (Its HUD's draw
/// task 0, `sub_801DACC(1)`, presentation the engine doesn't keep, goes
/// too.)
pub fn hide_actor(b: &mut Battle, o: ObjectRef) {
    b.objects.get_mut(o).set_visible(false);
    set_barrier_visual_shown(b, o, false);
    set_links_visible(b, o, false);
}

/// `sub_80E14AC` (`sub_80E1502` for an actor that isn't a player): it is
/// back, its barrier visual and its confusion and blindness visuals with
/// it.
pub fn show_actor(b: &mut Battle, o: ObjectRef) {
    b.objects.get_mut(o).set_visible(true);
    set_barrier_visual_shown(b, o, true);
    set_links_visible(b, o, true);
}

/// `sub_8010312` / `sub_801031C` with state bit 0x100000: the user is
/// marked gone (what a Reflector's shield, for one, hides by).
fn set_vanished(b: &mut Battle, user: ObjectRef, on: bool) {
    let Some(a) = b.objects.get(user).actor else { return };
    let status = &mut b.actors.get_mut(a).status;
    if on {
        *status |= crate::actor::status::VANISHED;
    } else {
        *status &= !crate::actor::status::VANISHED;
    }
}

/// The barrier's visual (AIData+0x60, a content kind) is hidden and shown
/// with its navi (`sub_80E0DCA`, `sub_80E0DD0`: its `shown` byte).
fn set_barrier_visual_shown(b: &mut Battle, user: ObjectRef, on: bool) {
    let Some(v) = b.objects.get(user).actor.and_then(|a| b.actors.get(a).barrier_visual) else { return };
    // (The game writes the byte of whatever object the link names; a link
    // names a visual while the visual lives.)
    if crate::behavior::has_state_field(b, v, "shown") {
        crate::behavior::set_state_field(b, v, "shown", saito_content_api::Value::Bool(on));
    }
}

/// The charge glow (AIData+0x58) is hidden and shown with its navi
/// (`sub_80E0F22`, `sub_80E0F28`).
fn set_charge_glow(b: &mut Battle, user: ObjectRef, on: bool) {
    let Some(glow) = b.objects.get(user).actor.and_then(|a| b.actors.get(a).charge_glow) else { return };
    // (A glow the rules' charge brings is a content kind, shown by its
    // `shown`: EXE4's, 0x080E22AC and 0x080E22B2.)
    if matches!(b.objects.get(glow).vars, crate::kinds::Vars::ChargeGlow(_)) {
        crate::kinds::charge_glow::set_enabled(b, glow, on);
    } else if crate::behavior::has_state_field(b, glow, "shown") {
        crate::behavior::set_state_field(b, glow, "shown", saito_content_api::Value::Bool(on));
    }
}

/// The confusion and blindness visuals (CollisionData+0x48, +0x4C) follow
/// their navi's visibility.
fn set_links_visible(b: &mut Battle, user: ObjectRef, visible: bool) {
    let Some(c) = b.objects.get(user).collision else { return };
    let links = b.collision.get(c).links;
    for o in [links[crate::collision::link::CONFUSE], links[crate::collision::link::BLIND]].into_iter().flatten() {
        b.objects.get_mut(o).set_visible(visible);
    }
}

/// `object_undimScreen`: brighten the screen unless the other side's
/// dimming still runs, then end.
pub fn undim_screen(b: &mut Battle, r: ObjectRef) {
    if b.objects.get(r).phase_init == 0 {
        let side = b.objects.get(r).alliance;
        if !out_of_the_way(b.dimming[(side ^ 1) as usize].state) {
            return common::set_progress(b, r, Progress::DESTROY);
        }
        b.fade.start(FadeMode::Undim, FADE_SPEED);
        b.objects.get_mut(r).phase_init = 4;
    }
    if !b.fade.active() {
        common::set_progress(b, r, Progress::DESTROY);
    }
}

/// The black-out's speed: a sixteenth of the way a tick.
const BLACK_OUT_SPEED: u8 = 0x10;
/// `sub_800BCF6`'s way back to the dim, at once (its speed 0x100, which
/// `SetScreenFade` keeps as it is, as it makes 0xFF).
const AT_ONCE: u8 = 0xFF;

/// The Gregar and Falzar chips' controllers' first action (the Japanese
/// ROMs' 0x080EDD0C and 0x080EDED0, one routine twice): the field darkens
/// to black (`SetScreenFade(0x88, 0x10)`: from a clear screen 16 ticks),
/// then the next action. (Their controllers have no dim.)
pub fn fade_to_black(b: &mut Battle, r: ObjectRef) {
    if b.objects.get(r).phase_init == 0 {
        b.objects.get_mut(r).phase_init = 4;
        b.fade.start(FadeMode::BlackOut, BLACK_OUT_SPEED);
    }
    if !b.fade.active() {
        advance(b, r, 1);
    }
}

/// `sub_800BCF6`: the end of a controller that faded the field to black:
/// back to clear (`SetScreenFade(0x84, 0x10)`), unless the other side's
/// dimming still runs, when the field goes to the dim at once
/// (`SetScreenFade(0x3C, 0x100)`); once the fade is done, the controller
/// ends.
pub fn fade_from_black(b: &mut Battle, r: ObjectRef) {
    if b.objects.get(r).phase_init == 0 {
        let side = b.objects.get(r).alliance;
        if out_of_the_way(b.dimming[(side ^ 1) as usize].state) {
            b.fade.start(FadeMode::BlackOutBack, BLACK_OUT_SPEED);
        } else {
            b.fade.start(FadeMode::Dim, AT_ONCE);
        }
        b.objects.get_mut(r).phase_init = 4;
    }
    if !b.fade.active() {
        common::set_progress(b, r, Progress::DESTROY);
    }
}

/// `object_timefreezeEnd` (the controller's state 8): once the other side
/// is done too, the side that started the dimming ends it (ending the
/// other side's controller), and the controller is freed.
pub fn end(b: &mut Battle, r: ObjectRef) {
    if b.objects.get(r).phase_init != 0 {
        return b.objects.free(r);
    }
    let side = b.objects.get(r).alliance;
    let other = side ^ 1;
    b.dimming(side).state = DimmingState::Ending;
    if !out_of_the_way(b.dimming[other as usize].state) {
        return;
    }
    if b.dimming[side as usize].initiator == side {
        if let Some(c) = b.dimming[other as usize].controller {
            end_controller_now(b, c);
        }
        b.dimming(other).user = None;
        b.clear_dimming(other);
        b.clear_flags(battle_flags::DIMMED);
    }
    b.clear_dimming(side);
    b.dimming(side).user = None;
    b.objects.free(r);
}

#[cfg(test)]
mod tests {
    use crate::battle::{Battle, LinkedRecord};
    use crate::content::testing;
    use crate::scenario;

    /// The test navi chip's controller, and its navi.
    const CONTROLLER: &str = "test/heat/controller";
    const HEAT_NAVI: &str = "heatman/navi";

    /// Play a duel with the test navi chip; once a side uses it, the other
    /// side gets AntiNavi (with `bounce`, the user's side too, so the chip
    /// comes back). Returns the side that used it first, the sides its navi
    /// came for in order (later uses included), and the battle.
    fn anti_navi_duel(bounce: bool) -> (u8, Vec<u8>, Battle) {
        let setup = || scenario::setup_with(&[testing::HEAT]);
        let tape = scenario::record_on(setup(), 1500, 11);
        let mut b = Battle::new(setup(), scenario::content());
        let mut user = None;
        let mut came_for = Vec::new();
        let arm = |b: &mut Battle, s: u8| {
            let owner = b.player(s);
            let chip = Some(testing::chip_handle(testing::ANTI_NAVI));
            b.linked[s as usize] = LinkedRecord { chip, owner, ..LinkedRecord::default() };
        };
        for t in &tape {
            b.tick(&t.input, t.events.clone());
            let seen: Vec<_> = b.objects.in_order().map(|r| (b.local_kind_key(r).to_string(), b.objects.get(r).alliance)).collect();
            for (key, alliance) in seen {
                if key == CONTROLLER && user.is_none() {
                    user = Some(alliance);
                    arm(&mut b, alliance ^ 1);
                    if bounce {
                        arm(&mut b, alliance);
                    }
                }
                if key == HEAT_NAVI && !came_for.contains(&alliance) {
                    came_for.push(alliance);
                }
            }
        }
        (user.expect("a side used the navi chip"), came_for, b)
    }

    #[test]
    fn anti_navi_turns_a_navi_chip_around() {
        let (user, came_for, b) = anti_navi_duel(false);
        assert_eq!(came_for.first(), Some(&(user ^ 1)), "the navi comes for AntiNavi's side");
        assert_eq!(b.linked[(user ^ 1) as usize].chip, None, "AntiNavi is spent");
    }

    #[test]
    fn two_anti_navis_send_the_chip_back() {
        let (user, came_for, b) = anti_navi_duel(true);
        assert_eq!(came_for.first(), Some(&user), "the navi comes for its own side after all");
        assert!(b.linked.iter().all(|l| l.chip.is_none()), "both AntiNavis are spent");
    }

    /// Every telop of a duel as the two players are shown it: the name
    /// each sees, and whether it is the other player's chip.
    fn telops(setup: crate::setup::RoundSetup, ticks: usize, seed: u32) -> Vec<[crate::perspective::ShownTelop; 2]> {
        let tape = scenario::record_on(setup.clone(), ticks, seed);
        let mut b = Battle::new(setup, scenario::content());
        let mut seen = Vec::new();
        for t in &tape {
            b.tick(&t.input, t.events.clone());
            if let (Some(a), Some(other)) = (b.telop_for(0), b.telop_for(1))
                && !seen.contains(&[a, other])
            {
                seen.push([a, other]);
            }
        }
        seen
    }

    #[test]
    fn a_telop_names_its_chip_and_a_trap_only_to_its_user() {
        use crate::perspective::TelopName;
        // Side 0 has the veil and the trap; side 1 has no dimming chip.
        let mut setup = scenario::setup_with(&[testing::VEIL, testing::TRAP]);
        setup.players[1] = scenario::setup().players[1].clone();
        let seen = telops(setup, 2400, 5);
        let names: Vec<_> = seen.iter().map(|[a, b]| (a.name, a.remote, b.name, b.remote)).collect();
        let chip = |id| TelopName::Chip(testing::chip_handle(id));
        assert!(names.contains(&(chip(testing::VEIL), false, chip(testing::VEIL), true)), "{names:?}");
        assert!(names.contains(&(chip(testing::TRAP), false, TelopName::Hidden, true)), "{names:?}");
    }

    #[test]
    fn a_navi_chips_telop_shows_its_damage() {
        use crate::perspective::TelopName;
        let seen = telops(scenario::setup_with(&[testing::HEAT]), 1500, 11);
        let heat = testing::chip_handle(testing::HEAT);
        let damage = scenario::content().chip(heat).damage;
        let shown: Vec<_> = seen.iter().filter(|[a, _]| a.name == TelopName::Chip(heat)).collect();
        assert!(!shown.is_empty(), "{seen:?}");
        for [a, b] in shown {
            assert_eq!((a.damage, a.bonus, a.doubled), (b.damage, b.bonus, b.doubled), "both players see the numbers");
            assert_ne!(a.remote, b.remote);
            assert!(a.damage >= damage && damage > 0, "{a:?}");
        }
    }

    /// A battle of the test content with its telops apart from the banners
    /// (the rules' `telops`: EXE4's), simulated from side 0's console.
    fn apart() -> Battle {
        let mut c: crate::content::Content = testing::build();
        c.define().unwrap_or_else(|e| panic!("{e}"));
        c.rules_mut().effects.telops = super::Telops::Apart;
        c.rules_mut().effects.used_chips_end_early = false;
        let c = std::sync::Arc::new(c);
        let mut setup = testing::round_setup(testing::LINK_BATTLE, testing::megaman_on(&c));
        testing::on(&mut setup, &c);
        Battle::new(setup, c)
    }

    /// A telop of `side`'s, told apart by its `damage`.
    fn telop(side: u8, damage: u16) -> super::Telop {
        super::Telop { side, chip: None, damage, doubled: false, bonus: 0, hidden: super::TelopHidden::No, centered: false, escape: false }
    }

    #[test]
    fn apart_the_local_telop_gives_way_to_a_banner_and_takes_a_telops_place() {
        use crate::hud::BannerStatus;
        let mut b = apart();
        let draw = b.roles().banner(super::BannerRole::Draw);
        // Under a banner it doesn't start, and its controller doesn't wait
        // for the banner.
        assert!(b.start_banner(draw));
        super::show(&mut b, telop(0, 1));
        assert!(!b.banner.shows_telop() && super::telop_done(&b, 0));
        assert_eq!(b.banner.id, Some(draw));
        // On a free block it lays; no banner starts while it shows, and the
        // flow's wait for a banner doesn't see it.
        b.banner = Default::default();
        super::show(&mut b, telop(0, 1));
        assert!(b.banner.shows_telop() && !super::telop_done(&b, 0));
        assert!(!b.start_banner(draw));
        assert_eq!(b.banner_status(), BannerStatus::Done);
        // A telop that starts while it shows takes its place, from its
        // first step.
        for _ in 0..12 {
            b.banner.tick();
        }
        assert_ne!(b.banner.step, 0);
        super::show(&mut b, telop(0, 2));
        assert_eq!((b.banner.step, b.banner.timer, b.banner.telop.map(|t| t.damage)), (0, 0, Some(2)));
        // The other player's block is none of it.
        assert!(!b.remote_telop.active && super::telop_done(&b, 1));
    }

    #[test]
    fn apart_the_other_players_telop_shares_its_block_with_the_used_chips_name() {
        use crate::hud::BannerStatus;
        let mut b = apart();
        let draw = b.roles().banner(super::BannerRole::Draw);
        let chip = testing::chip_handle(testing::VEIL);
        // It lays beside a banner, in the place of the name of the chip its
        // player used, which its controller would wait for too.
        assert!(b.start_banner(draw));
        b.show_used_chip(1, chip, 0, 0);
        assert!(!super::telop_done(&b, 1), "the controller waits for the block, whatever it shows");
        super::show(&mut b, telop(1, 1));
        assert!(b.remote_telop.shows_telop() && b.used_chips[1].is_none());
        assert_eq!((b.banner.id, b.banner_status()), (Some(draw), BannerStatus::Showing), "the banner block keeps its banner");
        // A banner starts beside it, and a telop of its player's takes its
        // place.
        b.banner = Default::default();
        assert!(b.start_banner(draw));
        for _ in 0..12 {
            b.remote_telop.tick();
        }
        super::show(&mut b, telop(1, 2));
        assert_eq!((b.remote_telop.step, b.remote_telop.telop.map(|t| t.damage)), (0, Some(2)));
        // The name of a chip its player uses takes the telop's place the
        // same way, and the controller waits the name out.
        b.show_used_chip(1, chip, 0, 0);
        assert!(!b.remote_telop.active && !super::telop_done(&b, 1));
        b.used_chips[1] = None;
        assert!(super::telop_done(&b, 1));
        // The local player's used chip is named on the other console: none
        // of this console's blocks'.
        super::show(&mut b, telop(1, 3));
        b.banner = Default::default();
        super::show(&mut b, telop(0, 4));
        b.show_used_chip(0, chip, 0, 0);
        assert!(b.remote_telop.shows_telop() && b.banner.shows_telop());
    }

    #[test]
    fn apart_each_console_lays_its_own_players_telop_on_the_banner_block() {
        let mut b = apart();
        super::show(&mut b, telop(0, 10));
        super::show(&mut b, telop(1, 20));
        let seen = |viewer: u8| b.telops_for(viewer).map(|t| t.map(|(t, _)| (t.remote, t.damage)));
        assert_eq!(seen(0), [Some((false, 10)), Some((true, 20))]);
        assert_eq!(seen(1), [Some((false, 20)), Some((true, 10))]);
        assert_eq!(b.telop_for(1).map(|t| t.damage), Some(20));
    }

    /// AntiNavi's telop (`chip_telop`) ends no used chip's name, in a game
    /// whose dimming chips' own telops end them (the test content's rule,
    /// EXE6's `sub_800BE2C`) as in one whose telops don't.
    #[test]
    fn anti_navis_telop_leaves_the_used_chips_names() {
        let chip = testing::chip_handle(testing::VEIL);
        let mut b = Battle::new(scenario::setup(), scenario::content());
        assert!(b.game_rules().effects.used_chips_end_early);
        b.show_used_chip(1, chip, 0, 0);
        super::chip_telop(&mut b, 0, None);
        assert!(b.banner.shows_telop() && b.used_chips[1].is_some());
        let mut b = apart();
        b.show_used_chip(1, chip, 0, 0);
        super::chip_telop(&mut b, 0, None);
        assert!(b.banner.shows_telop() && b.used_chips[1].is_some(), "the name beside the console's own telop");
        // (Apart, the other player's telop lays where its used chip is named.)
        super::chip_telop(&mut b, 1, None);
        assert!(b.remote_telop.shows_telop() && b.used_chips[1].is_none());
    }

    /// Where a telop is a banner (the test content's rule, EXE6's), a telop
    /// doesn't start while one shows, either player's lays on the banner
    /// block, and its controller waits for whatever shows there.
    #[test]
    fn a_telop_that_is_a_banner_waits_for_the_banner_block() {
        let mut b = Battle::new(scenario::setup(), scenario::content());
        super::show(&mut b, telop(1, 1));
        super::show(&mut b, telop(0, 2));
        assert_eq!(b.banner.telop.map(|t| t.damage), Some(1), "the second doesn't start");
        assert!(!b.remote_telop.active);
        assert!(!super::telop_done(&b, 0) && !super::telop_done(&b, 1));
        assert_eq!(b.telops_for(0).map(|t| t.map(|(t, _)| t.remote)), [Some(true), None]);
        assert_eq!(b.telops_for(1).map(|t| t.map(|(t, _)| t.remote)), [Some(false), None]);
    }

    #[test]
    fn cut_in_flash_marks_silent_cut_in_when_role_unfilled_without_affecting_digest() {
        use crate::content::SoundRole;
        let mut with_sound = Battle::new(scenario::setup(), scenario::content());
        let cut_in_id = with_sound.roles().sound(SoundRole::CutIn);
        super::cut_in_flash(&mut with_sound, 0);
        assert!(!with_sound.silent_cut_in());
        assert_eq!(with_sound.sound_cues_for(0), &[crate::sound::SoundCue::Effect(cut_in_id)]);
        assert_eq!(with_sound.sound_cues_for(1), &[crate::sound::SoundCue::Effect(cut_in_id)]);

        let mut content = (*scenario::content()).clone();
        content.defs.roles.sounds.remove(&SoundRole::CutIn);
        let mut silent_setup = scenario::setup();
        testing::on(&mut silent_setup, &content);
        let mut silent = Battle::new(silent_setup, std::sync::Arc::new(content));
        super::cut_in_flash(&mut silent, 0);
        assert!(silent.silent_cut_in());
        assert!(silent.sound_cues_for(0).is_empty());
        assert!(silent.sound_cues_for(1).is_empty());
        let mut silent_before = silent.clone();
        silent_before.silent_cut_in = false;
        assert_eq!(silent.digest(), silent_before.digest(), "silent_cut_in is output-only and must not affect digest");

        silent.tick(&[crate::input::PlayerTick::default(); 2], crate::battle::TickEvents::default());
        assert!(!silent.silent_cut_in(), "silent_cut_in clears on the next tick");
    }

    #[test]
    fn start_telop_uses_explicit_damage_and_respects_telop_shows_damage() {
        let chip = testing::chip_handle(testing::HEAT);
        // 1. When telop_shows_damage is true and the controller already folded bonus into o.damage,
        //    TelopChip.damage keeps the telop at base + bonus instead of (base + bonus) + bonus.
        let mut b = Battle::new(scenario::setup(), scenario::content());
        b.tick(&Default::default(), Default::default());
        let r = b.player(0).unwrap();
        {
            let o = b.objects.get_mut(r);
            o.damage = 110; // pre-folded 30 + 80
            o.telop_chip = Some(crate::hud::TelopChip { chip: Some(chip), bonus: 80, damage: Some(30), centered: false });
        }
        super::start_telop(&mut b, r, 0, super::TelopHidden::No);
        let t = b.banner.telop.expect("telop shown");
        assert_eq!((t.damage, t.bonus), (30, 80), "telop must not double-count bonus into damage");

        // 2. When telop_shows_damage is false (EXE2/EXE3), dimming telops show no attack numbers.
        let mut content = (*scenario::content()).clone();
        content.rules_mut().effects.telop_shows_damage = false;
        let mut setup = scenario::setup();
        testing::on(&mut setup, &content);
        let mut b2 = Battle::new(setup, std::sync::Arc::new(content));
        b2.tick(&Default::default(), Default::default());
        let r2 = b2.player(0).unwrap();
        {
            let o = b2.objects.get_mut(r2);
            o.damage = 110;
            o.telop_chip = Some(crate::hud::TelopChip { chip: Some(chip), bonus: 80, damage: Some(30), centered: false });
        }
        super::start_telop(&mut b2, r2, 0, super::TelopHidden::No);
        let t2 = b2.banner.telop.expect("telop shown");
        assert_eq!((t2.damage, t2.bonus, t2.doubled), (0, 0, false), "EXE2/EXE3 dimming telops omit attack numbers");
    }
}
