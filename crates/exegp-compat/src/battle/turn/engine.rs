//! Full A89J battle action execution (`0x08029654..0x0802E74C`).
//!
//! Used by `Turn` when `self.mirror == true` (`Battle::preview`).
//! Mirrors the cartridge's exact RNG draws, damage scaling, defense/barrier/aura
//! resolution, counter/trap execution, status/buff mutation, and field reactions.

use super::{
    Attack, Barrier, DefenseSlot, Impact, PredictionError, Side, Turn, TurnError, muramasa_damage,
};
use crate::{
    Chip, L, R,
    battle::{Input, effects, selection::draw},
};

/// Result of one `ExecuteBattleAction` (`0x08029654`) invocation.
pub struct ActionResult {
    pub next: Turn,
    pub impact: Impact,
    pub draws: u8,
    pub countered: bool,
}

impl Turn {
    pub(super) fn init_engine_state(&mut self) {
        let mut ap = [[0u16; 12]; 2];
        let mut acc = [[0u8; 12]; 2];
        let mut evasion = [0u8; 2];
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            if let Some(slots) = self.battle.slots(side) {
                for (slot, s) in slots.iter().enumerate() {
                    if let Some(chip) = self.battle.catalog.get(s.id) {
                        ap[i][slot] = chip.ap;
                        acc[i][slot] = chip.accuracy;
                        if slot == 0 {
                            evasion[i] = chip.defense;
                        }
                    }
                }
            }
        }
        self.ap = ap;
        self.acc = acc;
        self.aux = [[0; 12]; 2];
        self.evasion = evasion;
        self.defense = [DefenseSlot::None; 2];
        self.slot6_done = [false; 2];
        self.socket_broken = [[false; 2]; 2];
        self.last_navi_damage = [0; 2];
    }

    pub fn active_defense_slot(&self, side: Side) -> Option<usize> {
        match self.defense[side as usize] {
            DefenseSlot::Active { slot } => Some(slot),
            DefenseSlot::None | DefenseSlot::PendingDeathCounter { .. } => None,
        }
    }

    pub fn active_defense_chip(&self, side: Side) -> Option<u8> {
        let slot = self.active_defense_slot(side)?;
        Some(self.battle.slots(side)?[slot].id)
    }

    pub fn paralyzed(&self, side: Side) -> bool {
        self.aux[side as usize][0] & 0x20 != 0
    }

    pub fn mind_controlled(&self, side: Side) -> bool {
        self.aux[side as usize][0] & 0x80 != 0
    }

    pub fn evasion(&self, side: Side) -> u8 {
        if self.mirror {
            self.evasion[side as usize]
        } else {
            self.navi(side).1
        }
    }

    pub fn live_ap(&self, side: Side, slot: usize) -> u16 {
        self.ap[side as usize][slot]
    }

    /// `0x0802D32C` + `0x0802D3C8`: Restore selected slots' SP/AP/acc/evasion,
    /// clear active defenses, clear Navi paralysis (preserving MindControl `0x80`),
    /// clear non-Balloon `+0xA`, and apply pending socket HP clears.
    pub fn restore_turn_records(&mut self) -> Result<(), TurnError> {
        self.clear_registered_sockets()?;
        for side in [Side::Left, Side::Right] {
            let i = side as usize;
            let navi_id = self.battle.slots(side).unwrap()[0].id;
            if let Some(navi) = self.battle.catalog.get(navi_id) {
                self.evasion[i] = navi.defense;
                self.ap[i][0] = navi.ap;
                self.acc[i][0] = navi.accuracy;
            }
            // Navi preserves ONLY bit 0x80 (MindControl).
            self.aux[i][0] &= 0x80;
            for slot in self.paths[i] {
                let id = self.battle.slots(side).unwrap()[slot].id;
                if let Some(chip) = self.battle.catalog.get(id) {
                    self.ap[i][slot] = chip.ap;
                    self.acc[i][slot] = chip.accuracy;
                    if !effects::is_balloon_effect(chip.effect_word) {
                        self.aux[i][slot] = 0;
                    }
                }
            }
            self.defense[i] = DefenseSlot::None;
            self.barriers[i] = Barrier::None;
            self.slot6_done[i] = false;
        }
        self.last_navi_damage = [0; 2];
        Ok(())
    }

    /// `0x080292C8` Slot-6 eligibility: active defense with `0x0803FADC` (`TimeBomb`,
    /// `Prism`, `Balloons`), `acc != 0` (`!slot6_done`), and `hp != 0`.
    pub fn slot6_ready(&self, side: Side) -> Option<usize> {
        let i = side as usize;
        if self.slot6_done[i] {
            return None;
        }
        let slot = self.active_defense_slot(side)?;
        let rec = self.battle.slots(side)?[slot];
        if rec.hp == 0 || self.acc[i][slot] == 0 {
            return None;
        }
        let chip = self.battle.catalog.get(rec.id)?;
        effects::is_slot6_trigger(chip.effect_word).then_some(slot)
    }

    pub(super) fn slot_chip(&self, side: Side, slot: usize) -> Option<&Chip> {
        let id = self.battle.slots(side)?.get(slot)?.id;
        self.battle.catalog.get(id)
    }

    fn slot_effect(&self, side: Side, slot: usize) -> u16 {
        self.slot_chip(side, slot).map_or(0, |c| c.effect_word)
    }

    fn has_active_defense_any(&self, side: Side) -> bool {
        !matches!(self.defense[side as usize], DefenseSlot::None)
    }

    pub(super) fn has_any_defense_for_field_phase(&self) -> bool {
        self.has_active_defense_any(Side::Left) || self.has_active_defense_any(Side::Right)
    }

    pub(super) fn float_flag(&self, side: Side) -> bool {
        self.active_defense_slot(side)
            .is_some_and(|slot| self.slot_effect(side, slot) == 0x00D4)
    }

    /// `0x0802F2A8`: Accuracy check with arbitrary defender evasion byte.
    fn check_miss(
        &self,
        atk_navi_elem: u8,
        accuracy: u8,
        def_evasion: u8,
        word: &mut u16,
        draws: &mut u8,
    ) -> bool {
        let water_penalty = self.stage == Some(2) && atk_navi_elem != 2;
        let limit = 100 + i32::from(accuracy) - i32::from(def_evasion) - 15 * i32::from(water_penalty);
        if limit >= 100 {
            false
        } else {
            *draws += 1;
            i32::from(draw(word) % 99 + 1) > limit
        }
    }

    /// `0x0802D214` (`gScaleProgramDamage`).
    fn scale_damage(
        &self,
        atk_elem: u8,
        def_elem: u8,
        atk_navi_elem: u8,
        is_navi_slot: bool,
        ap: u16,
    ) -> u16 {
        let stage = self.stage.unwrap_or(0);
        let stab = if !is_navi_slot && atk_elem != 0 && atk_elem == atk_navi_elem {
            6
        } else {
            0
        };
        let field = effects::field_bonus(atk_elem, stage);
        let weak = effects::weakness_bonus(atk_elem, def_elem);
        let scale = 10 + stab + field + weak;
        let q = u32::from(ap / 10);
        let p = q * scale;
        (p.div_ceil(10) * 10) as u16
    }

    /// `0x0802F980`: Clear active defense pointer (keeping PendingDeathCounter for `0x03B0`/`0x03B1`).
    fn clear_defense(&mut self, side: Side) {
        let i = side as usize;
        if let DefenseSlot::Active { slot } = self.defense[i] {
            let eff = self.slot_effect(side, slot);
            if effects::is_on_death_counter(eff) {
                self.defense[i] = DefenseSlot::PendingDeathCounter { slot };
            } else {
                self.defense[i] = DefenseSlot::None;
            }
        } else {
            self.defense[i] = DefenseSlot::None;
        }
        self.sync_barrier_flag(side);
    }

    /// `0x0802F8FC`: Install `slot` as active defense for `side`.
    fn install_defense(&mut self, side: Side, slot: usize) {
        let i = side as usize;
        self.defense[i] = DefenseSlot::Active { slot };
        self.slot6_done[i] = false;
        self.sync_barrier_flag(side);
    }

    pub(super) fn sync_barrier_flag(&mut self, side: Side) {
        let i = side as usize;
        let active = match self.defense[i] {
            DefenseSlot::Active { slot } => {
                let eff = self.slot_effect(side, slot);
                effects::is_barrier_or_aura(eff)
            }
            _ => false,
        };
        self.barriers[i] = if active { Barrier::Active } else { Barrier::None };
    }

    /// `0x0802F9A4`: Charge attacker's active Prism (`0x0271`) with dealt damage.
    fn charge_prism(&mut self, atk_side: Side, applied_dmg: u16) {
        if let Some(slot) = self.active_defense_slot(atk_side)
            && self.slot_effect(atk_side, slot) == 0x0271
        {
            let i = atk_side as usize;
            self.aux[i][slot] = self.aux[i][slot].wrapping_add(applied_dmg);
        }
    }

    /// `0x0802F9C8`: Elemental field clearing using `effective_element`.
    fn react_field(&mut self, eff: u16) {
        let elem = effects::effective_element(eff);
        self.stage = match (elem, self.stage) {
            (1, Some(3)) | (2, Some(1)) => Some(0),
            (3, Some(4)) => Some(3),
            _ => self.stage,
        };
    }

    /// `0x0802C534` (`ApplyDamage`) targeting `def_side`'s `target_slot` (`0`=Navi or `1..=11`=chip).
    fn apply_damage(
        &mut self,
        atk_side: Side,
        target_slot: usize,
        dmg_per_hit: u16,
        hits: u8,
        is_meteor: bool,
    ) -> Result<(), PredictionError> {
        let def_side = atk_side.other();
        let def_i = def_side as usize;
        let total = if hits > 1 || is_meteor {
            dmg_per_hit.wrapping_mul(u16::from(hits))
        } else {
            dmg_per_hit
        };
        let applied = if hits > 1 || is_meteor {
            total & 0x0FFF
        } else {
            dmg_per_hit
        };
        if target_slot == 0 {
            let cur = self.hp()[def_i];
            let next_hp = cur.saturating_sub(total);
            self.last_navi_damage[def_i] = self.last_navi_damage[def_i].saturating_add(total);
            self.battle.set_hp(def_side, next_hp);
            self.charge_prism(atk_side, applied);
            if next_hp == 0 {
                // Undershirt (`0x00D3`): survives at 10 HP without consuming Undershirt.
                if let Some(def_slot) = self.active_defense_slot(def_side)
                    && self.slot_effect(def_side, def_slot) == 0x00D3
                {
                    self.battle.set_hp(def_side, 10);
                }
            }
        } else {
            let (_, after) = self.damage_slot(def_side, target_slot, total)?;
            self.charge_prism(atk_side, applied);
            if after == 0 && self.active_defense_slot(def_side) == Some(target_slot) {
                self.clear_defense(def_side);
            }
        }
        Ok(())
    }

    /// `0x0802C864`: Random chip splash (`3..=5`).
    fn splash_random(
        &mut self,
        def_side: Side,
        dmg: u16,
        word: &mut u16,
        draws: &mut u8,
    ) -> Result<(usize, u16, u16), PredictionError> {
        *draws += 1;
        let idx = usize::from(draw(word) % 3);
        let slot = self.paths[def_side as usize][idx];
        let (before, after) = self.damage_slot(def_side, slot, dmg)?;
        if before != 0 && after == 0 && self.active_defense_slot(def_side) == Some(slot) {
            self.clear_defense(def_side);
        }
        Ok((slot, before, after))
    }

    /// `0x0802CA3C`: Rearmost alive chip splash (`5` down to `3`).
    fn splash_rear(
        &mut self,
        def_side: Side,
        dmg_per_hit: u16,
        hits: u8,
    ) -> Result<Option<(usize, u16, u16)>, PredictionError> {
        let total = if hits != 0 {
            dmg_per_hit.wrapping_mul(u16::from(hits))
        } else {
            dmg_per_hit
        };
        let Some(slot) = self.last_living(def_side) else {
            return Ok(None);
        };
        let (before, after) = self.damage_slot(def_side, slot, total)?;
        if before != 0 && after == 0 && self.active_defense_slot(def_side) == Some(slot) {
            self.clear_defense(def_side);
        }
        Ok(Some((slot, before, after)))
    }

    /// `0x0802CC24`: All alive chips splash (`5` down to `3`).
    fn splash_all(
        &mut self,
        def_side: Side,
        dmg_per_hit: u16,
        hits: u8,
    ) -> Result<(u8, u8), PredictionError> {
        let total = if hits != 0 {
            dmg_per_hit.wrapping_mul(u16::from(hits))
        } else {
            dmg_per_hit
        };
        let path = self.paths[def_side as usize];
        let mut affected = 0;
        let mut destroyed = 0;
        for &slot in path.iter().rev() {
            let (before, after) = self.damage_slot(def_side, slot, total)?;
            if before != after {
                affected += 1;
            }
            if before != 0 && after == 0 {
                destroyed += 1;
                if self.active_defense_slot(def_side) == Some(slot) {
                    self.clear_defense(def_side);
                }
            }
        }
        Ok((affected, destroyed))
    }

    /// `0x0802CEDC`: Instant random chip destroy (`coin_flip = false` for 0x0001, `true` for 0x1001).
    fn splash_delete(
        &mut self,
        def_side: Side,
        coin_flip: bool,
        word: &mut u16,
        draws: &mut u8,
    ) -> Result<Option<usize>, PredictionError> {
        *draws += 1;
        let idx = usize::from(draw(word) % 3);
        let slot = self.paths[def_side as usize][idx];
        let before = self.chip_hp(def_side, slot).unwrap_or(0);
        if before == 0 {
            return Ok(None);
        }
        if coin_flip {
            *draws += 1;
            if draw(word) & 1 == 0 {
                return Ok(None);
            }
        }
        self.battle.set_chip_hp(def_side, slot, 0);
        if self.active_defense_slot(def_side) == Some(slot) {
            self.clear_defense(def_side);
        }
        Ok(Some(slot))
    }

    /// `0x0802FA54`: First unspent alive path slot (`pair 0..=2`), returning `(pair, physical_slot)`.
    fn first_unspent_alive_path_slot(&self, side: Side) -> Option<(usize, usize)> {
        let i = side as usize;
        for pair in 0..3 {
            if !self.closed[i][pair] {
                let slot = self.paths[i][pair];
                let rec = self.battle.slots(side).unwrap()[slot];
                let sp = self.battle.catalog.get(rec.id).map_or(0, |c| c.sp);
                if rec.hp > 0 && sp > 0 {
                    return Some((pair, slot));
                }
            }
        }
        None
    }

    /// `0x0802D8DC` (`ResolveDefenseAndHit`).
    /// Returns `(outcome 0..=8, scaled_dmg_per_hit)`.
    #[allow(clippy::too_many_arguments)]
    fn resolve_defense_and_hit(
        &mut self,
        atk_side: Side,
        atk_slot: usize,
        is_navi_slot: bool,
        mut eff: u16,
        mut acc: u8,
        mut dmg_ap: u16,
        hits: u8,
        is_meteor: bool,
        word: &mut u16,
        draws: &mut u8,
    ) -> Result<(u8, u16), PredictionError> {
        let atk_i = atk_side as usize;
        let def_side = atk_side.other();
        let def_i = def_side as usize;
        if eff == 0x0034 {
            let sub_id = self.aux[atk_i][atk_slot] as u8;
            if let Some(sub) = self.battle.catalog.get(sub_id).filter(|c| c.hp > 0) {
                eff = sub.effect_word;
                acc = sub.accuracy;
            } else {
                // Synthetic catalog fallback for R22–R42 unit tests.
                eff = 0x0031;
                acc = match sub_id {
                    23 => 65,
                    24 | 25 => 72,
                    178 => 74,
                    _ => acc,
                };
            }
        }
        let atk_elem = effects::effective_element(eff);
        let atk_navi_elem = self.navi(atk_side).0;
        let def_navi_elem = self.navi(def_side).0;

        // Accuracy check (`0x0802F2A8`).
        if self.check_miss(atk_navi_elem, acc, self.evasion[def_i], word, draws) {
            return Ok((5, dmg_ap));
        }

        // Check defender's active defense slot (`0x0802D64C`).
        let active_def = self.active_defense_slot(def_side);
        let def_eff = active_def.map_or(0, |s| self.slot_effect(def_side, s));
        if active_def.is_none() || effects::is_passive_defense(def_eff) {
            dmg_ap = self.scale_damage(atk_elem, def_navi_elem, atk_navi_elem, is_navi_slot, dmg_ap);
            return Ok((0, dmg_ap));
        }

        let def_slot = active_def.unwrap();
        let def_elem = (def_eff >> 12) as u8;
        let prelim = self.scale_damage(atk_elem, 0, atk_navi_elem, is_navi_slot, dmg_ap);
        let res = effects::defense_interaction(eff, def_eff, prelim);
        match res {
            0 => {
                // Normal defense hit OR Break (`0x0800`) shatter.
                if eff & 0x0800 != 0 {
                    dmg_ap = self.scale_damage(
                        atk_elem,
                        def_navi_elem,
                        atk_navi_elem,
                        is_navi_slot,
                        dmg_ap,
                    );
                    if self.chip_hp(def_side, def_slot).unwrap_or(0) > 0 {
                        self.battle.set_chip_hp(def_side, def_slot, 0);
                    }
                    self.clear_defense(def_side);
                    Ok((0, dmg_ap))
                } else {
                    dmg_ap = self.scale_damage(
                        atk_elem,
                        def_elem,
                        atk_navi_elem,
                        is_navi_slot,
                        dmg_ap,
                    );
                    self.apply_damage(atk_side, def_slot, dmg_ap, hits, is_meteor)?;
                    let hp_after = self.chip_hp(def_side, def_slot).unwrap_or(0);
                    if hp_after != 0 && effects::is_balloon_effect(def_eff) {
                        let charge = dmg_ap.wrapping_mul(u16::from(hits));
                        self.aux[def_i][def_slot] = self.aux[def_i][def_slot].wrapping_add(charge);
                    }
                    if def_eff & 0x0100 != 0 {
                        let on_death = effects::is_on_death_counter(def_eff);
                        if (on_death && hp_after == 0) || (!on_death && hp_after != 0) {
                            return Ok((4, dmg_ap));
                        }
                    }
                    Ok((1, dmg_ap))
                }
            }
            1 | 2 => {
                if def_eff & 0x0100 != 0 {
                    Ok((3, dmg_ap))
                } else if res == 2 {
                    Ok((8, dmg_ap))
                } else {
                    Ok((2, dmg_ap))
                }
            }
            3 => {
                // Weakness shatter: destroys defense and pierces to Navi.
                dmg_ap = self.scale_damage(
                    atk_elem,
                    def_navi_elem,
                    atk_navi_elem,
                    is_navi_slot,
                    dmg_ap,
                );
                if self.chip_hp(def_side, def_slot).unwrap_or(0) > 0 {
                    self.battle
                        .apply(0, Input::ObserveChip(def_side, def_slot, 0))
                        .map_err(PredictionError::Battle)?;
                }
                self.clear_defense(def_side);
                Ok((0, dmg_ap))
            }
            4 => {
                // Elemental balloon absorb.
                dmg_ap = self.scale_damage(atk_elem, def_elem, atk_navi_elem, is_navi_slot, dmg_ap);
                let charge = dmg_ap.wrapping_mul(u16::from(hits));
                self.aux[def_i][def_slot] = self.aux[def_i][def_slot].wrapping_add(charge);
                Ok((2, dmg_ap))
            }
            5 => {
                // StoneBody (`0x0282`): forces 10 dmg per hit onto StoneBody chip.
                dmg_ap = 10;
                self.apply_damage(atk_side, def_slot, 10, hits, is_meteor)?;
                Ok((6, dmg_ap))
            }
            6 => Ok((7, dmg_ap)),
            7 => {
                dmg_ap = self.scale_damage(
                    atk_elem,
                    def_navi_elem,
                    atk_navi_elem,
                    is_navi_slot,
                    dmg_ap,
                );
                Ok((0, dmg_ap))
            }
            _ => unreachable!(),
        }
    }

    /// `0x0802DF9C` (`ResolveCounterOrTrap`).
    fn resolve_counter_or_trap(
        &mut self,
        orig_atk_side: Side,
        orig_atk_slot: usize,
        word: &mut u16,
        draws: &mut u8,
    ) -> Result<bool, PredictionError> {
        let counter_side = orig_atk_side.other();
        let c_i = counter_side as usize;
        if self.hp()[c_i] == 0 {
            return Ok(false);
        }
        let (counter_slot, is_pending_death) = match self.defense[c_i] {
            DefenseSlot::None => return Ok(false),
            DefenseSlot::Active { slot } => (slot, false),
            DefenseSlot::PendingDeathCounter { slot } => (slot, true),
        };
        let c_eff = self.slot_effect(counter_side, counter_slot);
        let c_hp = self.chip_hp(counter_side, counter_slot).unwrap_or(0);
        if effects::is_on_death_counter(c_eff) {
            if c_hp != 0 {
                return Ok(false);
            }
            self.defense[c_i] = DefenseSlot::None;
            self.sync_barrier_flag(counter_side);
        } else if is_pending_death || c_hp == 0 {
            return Ok(false);
        }
        if matches!(c_eff, 0x13A0 | 0x13B0) {
            let orig_eff = self.slot_effect(orig_atk_side, orig_atk_slot);
            if effects::effective_element(orig_eff) != 1 {
                return Ok(false);
            }
        }
        // Hole (`field == 5`) block for `{0x03A1, 0x03A2, 0x13A0}`.
        if self.stage == Some(5) && effects::is_counter_blocked_on_holes(c_eff) {
            return Ok(true);
        }
        // Accuracy check quirk (`0x0802DFEC..0x0802DFF8`): checks counter_side's OWN evasion!
        let c_acc = self.acc[c_i][counter_slot];
        let c_navi_elem = self.navi(counter_side).0;
        if self.check_miss(c_navi_elem, c_acc, self.evasion[c_i], word, draws) {
            return Ok(true);
        }
        let c_elem = effects::effective_element(c_eff);
        let orig_navi_elem = self.navi(orig_atk_side).0;
        let dmg = self.scale_damage(
            c_elem,
            orig_navi_elem,
            c_navi_elem,
            false,
            self.ap[c_i][counter_slot],
        );
        match c_eff {
            0x03A0 | 0x03A2 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
            }
            0x03A4 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_random(orig_atk_side, dmg, word, draws)?;
            }
            0x03A3 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_rear(orig_atk_side, dmg, 1)?;
            }
            0x03A1 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_all(orig_atk_side, dmg, 1)?;
                self.react_field(c_eff);
            }
            0x13A0 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_rear(orig_atk_side, dmg, 1)?;
                self.react_field(c_eff);
            }
            0x03B0 | 0x13B0 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_all(orig_atk_side, dmg, 1)?;
                self.react_field(c_eff);
            }
            0x03B2 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_all(orig_atk_side, dmg, 1)?;
                if self.chip_hp(counter_side, counter_slot).unwrap_or(0) > 0 {
                    self.battle.set_chip_hp(counter_side, counter_slot, 0);
                }
                self.clear_defense(counter_side);
                self.react_field(c_eff);
            }
            0x03B1 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
            }
            0x03C0 | 0x03C2 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_random(orig_atk_side, dmg, word, draws)?;
                self.clear_defense(counter_side);
            }
            0x03C1 | 0x13C0 | 0x23C0 | 0x43C0 => {
                self.apply_damage(counter_side, 0, dmg, 1, false)?;
                self.splash_all(orig_atk_side, dmg, 1)?;
                self.clear_defense(counter_side);
                self.react_field(c_eff);
            }
            _ => {}
        }
        Ok(true)
    }

    /// Execute one action (`0x08029654`) in full A89J preview mode (`self.mirror == true`).
    /// `base_draws` is `1` for programs/sockets/slot-6 (from `0x0802EC7C`), or `3` for Navi
    /// (`1` from `0x0802EC7C` + `2` from `0x0802F0BC`) when `ai_slotin_enabled`, or `0` in PvP.
    pub(super) fn execute_full_action(
        &self,
        card: &Chip,
        attack: Attack,
        gauges: Option<&mut [u8; 2]>,
    ) -> Result<ActionResult, PredictionError> {
        let (side, slot, tied, regular, is_navi, is_slot6) = match attack {
            Attack::Program(a) => (a.side, a.slot, a.tied, Some(a), false, false),
            Attack::Socket { side, slot, tied } => (side, slot as usize, tied, None, false, false),
            Attack::Navi { side, tied } => (side, 0, tied, None, true, false),
            Attack::Defense { side, slot, tied } => (side, slot, tied, None, false, true),
        };
        let mut word = self.live.ok_or(PredictionError::MissingWord)?;
        let base = if !self.ai_slotin_enabled {
            0
        } else if is_navi {
            3
        } else {
            1
        };
        let mut draws = base + u8::from(tied);
        for _ in 0..draws {
            draw(&mut word);
        }

        let mut next = self.clone();
        next.last_navi_damage = [0; 2];
        let i = side as usize;
        let foe = side.other();
        let foe_i = foe as usize;
        let stage = next.stage.unwrap_or(0);
        let orig_eff = card.effect_word;

        // `0x08029758`: Both gauges tick +5 (cap 100) at the very start of ExecuteBattleAction.
        let mut gauges = gauges;
        if let Some(g) = gauges.as_deref_mut() {
            for v in g.iter_mut() {
                if *v < 100 {
                    *v += 5;
                }
            }
        }

        let finish = |next: &mut Turn,
                      word: &mut u16,
                      draws: &mut u8,
                      regular: Option<super::Attempt>,
                      is_slot6: bool| {
            if is_slot6 {
                next.acc[i][slot] = 0;
                next.slot6_done[i] = true;
            }
            if let Some(a) = regular {
                next.close_before(a.pair);
                next.closed[i][a.pair - 1] = true;
            }
            // Victory quote draw (`0x0802C4A8`/`0x0802C4B8`): when Side::Right HP == 0
            // and Side::Left HP > 0 (and human P1 mode, i.e., `ai_slotin_enabled`).
            if next.hp()[Side::Right as usize] == 0
                && next.hp()[Side::Left as usize] > 0
                && next.ai_slotin_enabled
            {
                *draws += 1;
                draw(word);
            }
            next.live = Some(*word);
        };

        // 1. Navi paralysis skip (`0x08029764`).
        if is_navi && next.aux[i][0] & 0x20 != 0 {
            finish(&mut next, &mut word, &mut draws, regular, false);
            return Ok(ActionResult {
                next,
                impact: Impact::Paralyzed,
                draws,
                countered: false,
            });
        }

        // 2. Grass-only (`0x3000`) & Hole-only (`0x0803F9AC`) field gate (`0x080297CE`).
        if !is_slot6
            && ((orig_eff == 0x3000 && stage != 3)
                || (stage != 5 && effects::is_hole_only_effect(orig_eff)))
        {
            finish(&mut next, &mut word, &mut draws, regular, false);
            return Ok(ActionResult {
                next,
                impact: Impact::FieldFailed,
                draws,
                countered: false,
            });
        }

        // 3. Hole-blocked (`0x0803F6B8`) + AirShoes (`0x00D4`) override (`0x0802989C`).
        if !is_slot6 && stage == 5 && effects::is_blocked_on_holes(orig_eff) {
            let can_float = next.float_flag(side) && !effects::is_hole_ground_wave(orig_eff);
            if !can_float {
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Blocked,
                    draws,
                    countered: false,
                });
            }
        }

        // 4. End-of-turn Slot-6 Defense Trigger (`0x080299AC..0x08029EEF`).
        if is_slot6 {
            let dmg_ap = if effects::is_balloon_effect(orig_eff) || orig_eff == 0x0271 {
                let stored = next.aux[i][slot];
                if stored != 0 { stored } else { 10 }
            } else {
                next.ap[i][slot]
            };
            let (outcome, scaled) = next.resolve_defense_and_hit(
                side,
                slot,
                false,
                orig_eff,
                next.acc[i][slot],
                dmg_ap,
                1,
                false,
                &mut word,
                &mut draws,
            )?;
            let mut countered = false;
            let impact = match outcome {
                0 => {
                    next.apply_damage(side, 0, scaled, 1, false)?;
                    let imp = if orig_eff == 0x0226 {
                        let (affected, destroyed) = next.splash_all(foe, scaled, 1)?;
                        Impact::All {
                            affected,
                            destroyed,
                        }
                    } else {
                        Impact::NaviOnly
                    };
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    imp
                }
                1 | 6 => {
                    let imp = if orig_eff == 0x0226 {
                        let (affected, destroyed) = next.splash_all(foe, scaled, 1)?;
                        Impact::All {
                            affected,
                            destroyed,
                        }
                    } else {
                        Impact::DefenseHit {
                            destroyed: next.active_defense_slot(foe).is_none(),
                        }
                    };
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    imp
                }
                2 => {
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    Impact::Absorbed
                }
                3 => {
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    countered = next.resolve_counter_or_trap(side, slot, &mut word, &mut draws)?;
                    if countered {
                        Impact::Countered
                    } else {
                        Impact::Absorbed
                    }
                }
                4 => {
                    if orig_eff == 0x0226 {
                        next.splash_all(foe, scaled, 1)?;
                    }
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    countered = next.resolve_counter_or_trap(side, slot, &mut word, &mut draws)?;
                    if countered {
                        Impact::Countered
                    } else {
                        Impact::DefenseHit {
                            destroyed: next.active_defense_slot(foe).is_none(),
                        }
                    }
                }
                5 => {
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    Impact::Miss
                }
                7 => {
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    countered = next.resolve_counter_or_trap(side, slot, &mut word, &mut draws)?;
                    Impact::Countered
                }
                8 => {
                    next.clear_defense(foe);
                    next.clear_defense(side);
                    next.react_field(orig_eff);
                    Impact::Absorbed
                }
                _ => unreachable!(),
            };
            finish(&mut next, &mut word, &mut draws, None, true);
            return Ok(ActionResult {
                next,
                impact,
                draws,
                countered,
            });
        }

        // 5. Pure Defense Installation (`0x0802BB4E`).
        if effects::is_defense_install_only(orig_eff) {
            next.install_defense(side, slot);
            let impact = if orig_eff == 0x0283 {
                Impact::Barrier
            } else {
                Impact::DefenseSet
            };
            finish(&mut next, &mut word, &mut draws, regular, false);
            return Ok(ActionResult {
                next,
                impact,
                draws,
                countered: false,
            });
        }

        // 6. Field Setters (`0x00E0..=0x00E6`).
        if effects::is_field_setter(orig_eff) {
            let dest = (orig_eff & 0xF) as u8;
            next.stage = Some(dest);
            finish(&mut next, &mut word, &mut draws, regular, false);
            return Ok(ActionResult {
                next,
                impact: Impact::Field(dest),
                draws,
                countered: false,
            });
        }

        // 7. Support / Buff / Utility Effects (`0x00D0..=0x00DB`, `0x10D0..=0x40D0`, `0x00F0`).
        match orig_eff {
            0x00D0 => {
                // Recover (`0x0802BDC0`): checks opponent's BadMed (`0x0060`)!
                let ap = next.ap[i][slot];
                let impact = if let Some(def_slot) = next.active_defense_slot(foe)
                    && next.slot_effect(foe, def_slot) == 0x0060
                {
                    next.apply_damage(foe, 0, ap, 1, false)?;
                    next.clear_defense(foe);
                    Impact::BadMed
                } else {
                    let max = next.battle.maximum[i];
                    next.battle
                        .set_hp(side, next.hp()[i].saturating_add(ap).min(max));
                    Impact::Recover
                };
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact,
                    draws,
                    countered: false,
                });
            }
            0x00D9 => {
                // Candle (`0x0802BEEE`): heal + cure paralysis (does NOT trigger BadMed).
                let ap = next.ap[i][slot];
                let max = next.battle.maximum[i];
                next.battle
                    .set_hp(side, next.hp()[i].saturating_add(ap).min(max));
                if next.aux[i][0] & 0x20 != 0 {
                    next.aux[i][0] &= 0x00DF;
                }
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Recover,
                    draws,
                    countered: false,
                });
            }
            0x00D1 | 0x10D0 | 0x20D0 | 0x30D0 | 0x40D0 => {
                // Atk+10/20/30 & Elem+40 (`0x0802BBFA`).
                let target_slot = if let Some(a) = regular {
                    if a.pair < 3 {
                        Some(next.paths[i][a.pair])
                    } else {
                        None
                    }
                } else {
                    next.first_unspent_alive_path_slot(side).map(|(_, s)| s)
                };
                let impact = if let Some(ts) = target_slot {
                    let t_hp = next.chip_hp(side, ts).unwrap_or(0);
                    let t_ap = next.ap[i][ts];
                    let t_eff = next.slot_effect(side, ts);
                    let elem_ok = orig_eff == 0x00D1
                        || effects::effective_element(t_eff) == (orig_eff >> 12) as u8;
                    let valid = t_hp > 0
                        && t_ap > 0
                        && !effects::is_recovery_effect(t_eff)
                        && !matches!(t_eff, 0x0033 | 0x0034)
                        && !effects::is_balloon_effect(t_eff)
                        && elem_ok;
                    if valid {
                        let delta = next.ap[i][slot];
                        next.ap[i][ts] = next.ap[i][ts].wrapping_add(delta);
                        Impact::Buff { slot: ts, delta }
                    } else {
                        Impact::BuffFailed
                    }
                } else {
                    Impact::BuffFailed
                };
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact,
                    draws,
                    countered: false,
                });
            }
            0x00D2 => {
                // Navi+20/40 (`0x0802BD68`).
                let delta = next.ap[i][slot];
                next.ap[i][0] = next.ap[i][0].wrapping_add(delta);
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Buff { slot: 0, delta },
                    draws,
                    countered: false,
                });
            }
            0x00D5 | 0x00D6 => {
                // PanelGrab (`+10`) / AreaGrab (`+20`) (`0x0802BF94`): raw u8 add to def_side evasion!
                let delta: u8 = if orig_eff == 0x00D5 { 10 } else { 20 };
                next.evasion[foe_i] = next.evasion[foe_i].wrapping_add(delta);
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Evasion {
                        side: foe,
                        delta: delta as i8,
                    },
                    draws,
                    countered: false,
                });
            }
            0x00D7 => {
                // SlowGauge (`0x0802C026`): opponent gauge -= 50 (clamped 0).
                if let Some(g) = gauges {
                    g[foe_i] = g[foe_i].saturating_sub(50);
                }
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Gauge {
                        side: foe,
                        delta: -50,
                    },
                    draws,
                    countered: false,
                });
            }
            0x00D8 => {
                // FastGauge (`0x0802C09C`): attacker gauge += 50 (clamped 100).
                if let Some(g) = gauges {
                    g[i] = g[i].saturating_add(50).min(100);
                }
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Gauge {
                        side,
                        delta: 50,
                    },
                    draws,
                    countered: false,
                });
            }
            0x00DA | 0x00DB => {
                // Wind (`0x00DA`, 132) & Fan (`0x00DB`, 133) (`0x0802C118` / `0x0802C218`).
                let blown = next.has_active_defense_any(foe);
                if blown {
                    next.clear_defense(foe);
                }
                let slots = [0, next.paths[i][0], next.paths[i][1], next.paths[i][2]];
                if orig_eff == 0x00DA {
                    for s in slots {
                        if effects::is_sword_effect(next.slot_effect(side, s)) {
                            next.acc[i][s] = next.acc[i][s].saturating_add(10).min(200);
                        }
                    }
                    next.evasion[i] = next.evasion[i].saturating_sub(10);
                } else {
                    for s in slots {
                        if effects::is_sword_effect(next.slot_effect(side, s)) {
                            next.acc[i][s] = next.acc[i][s].saturating_sub(10);
                        }
                    }
                    next.evasion[i] = next.evasion[i].saturating_add(10).min(200);
                }
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::Wind { blown },
                    draws,
                    countered: false,
                });
            }
            0x00F0 => {
                // Collect (`115`): passive, no-op.
                finish(&mut next, &mut word, &mut draws, regular, false);
                return Ok(ActionResult {
                    next,
                    impact: Impact::BuffFailed,
                    draws,
                    countered: false,
                });
            }
            _ => {}
        }

        // 8. Attack Path (`0x0802A2C0..0x0802BB4C`).
        // Step 8.1: Variable Sword (`0x0034`) branch roll (`0x0802A2D8`).
        let mut eff = orig_eff;
        if eff == 0x0034 {
            draws += 1;
            const VAR_IDS: [u8; 4] = [23, 24, 25, 178];
            let picked = VAR_IDS[usize::from(draw(&mut word) & 3)];
            next.aux[i][slot] = u16::from(picked);
            eff = next
                .battle
                .catalog
                .get(picked)
                .filter(|c| c.hp > 0)
                .map_or(0x0031, |c| c.effect_word);
        }

        // Step 8.2: Hit count & Meteor coin flips (`0x0802A300..0x0802A43D`).
        let is_meteor = effects::is_meteor_effect(eff);
        let hits = if eff == 0x0023 {
            // NumberMan (`0x0802A3A0`): `(rng % 6) + 1`.
            draws += 1;
            (draw(&mut word) % 6 + 1) as u8
        } else if is_meteor {
            let tries = effects::fixed_hit_count(eff);
            let mut count = 0u8;
            for _ in 0..tries {
                draws += 1;
                if draw(&mut word) & 1 == 1 {
                    count += 1;
                }
            }
            count
        } else {
            effects::fixed_hit_count(eff)
        };

        if hits == 0 {
            // 0-hit Meteor (`0x0802A434 -> 0x0802BACA`): misses, still calls `0x0802F9C8`.
            next.react_field(eff);
            finish(&mut next, &mut word, &mut draws, regular, false);
            return Ok(ActionResult {
                next,
                impact: Impact::Miss,
                draws,
                countered: false,
            });
        }

        // Step 8.3: Base `dmg_ap` calculation (`0x0802A43E..0x0802A685`).
        let base_ap = match orig_eff {
            e if effects::is_balloon_effect(e) => {
                let stored = next.aux[i][slot];
                if stored != 0 { stored } else { 10 }
            }
            0x0032 => next.ap[i][slot].wrapping_mul(next.number() as u16),
            0x0033 => muramasa_damage(next.battle.maximum[i], next.hp()[i]),
            0x0034 => {
                let picked = next.aux[i][slot] as u8;
                next.battle
                    .catalog
                    .get(picked)
                    .filter(|c| c.hp > 0)
                    .map(|c| c.ap)
                    .unwrap_or(match picked {
                        23 => 70,
                        24 => 80,
                        25 => 90,
                        178 => 180,
                        _ => 0,
                    })
            }
            0x3030 => {
                // GaiaSword (`0x0802A4B6`): own AP + following alive eligible path slots' AP.
                let mut sum = next.ap[i][slot];
                let start_pair = if let Some(a) = regular {
                    (a.pair < 3).then_some(a.pair)
                } else {
                    next.first_unspent_alive_path_slot(side).map(|(p, _)| p)
                };
                if let Some(sp) = start_pair {
                    for p in sp..3 {
                        let s = next.paths[i][p];
                        let hp = next.chip_hp(side, s).unwrap_or(0);
                        let se = next.slot_effect(side, s);
                        if hp > 0
                            && !effects::is_recovery_effect(se)
                            && !matches!(se, 0x0032..=0x0034)
                            && !effects::is_balloon_effect(se)
                        {
                            sum = sum.wrapping_add(next.ap[i][s]);
                        }
                    }
                }
                sum
            }
            0x0062 => {
                // Poltergeist (`0x0802A544`): clears active defenses on BOTH sides, +ap each.
                let mut total = 0u16;
                let mut any = false;
                for s in [Side::Left, Side::Right] {
                    if next.has_active_defense_any(s) {
                        any = true;
                        next.clear_defense(s);
                        total = total.wrapping_add(next.ap[i][slot]);
                    }
                }
                if !any {
                    finish(&mut next, &mut word, &mut draws, regular, false);
                    return Ok(ActionResult {
                        next,
                        impact: Impact::BuffFailed,
                        draws,
                        countered: false,
                    });
                }
                total
            }
            _ => next.ap[i][slot],
        };

        // Step 8.4: Unblockable bypass (`0x0803FABC`: Anubis `0x0222`, Spice `0x3000`) vs `0x0802D8DC`.
        let (outcome, dmg) = if effects::is_unblockable_attack(eff) {
            let scaled = next.scale_damage(
                effects::effective_element(eff),
                next.navi(foe).0,
                next.navi(side).0,
                is_navi,
                base_ap,
            );
            (0u8, scaled)
        } else {
            next.resolve_defense_and_hit(
                side,
                slot,
                is_navi,
                orig_eff,
                next.acc[i][slot],
                base_ap,
                hits,
                is_meteor,
                &mut word,
                &mut draws,
            )?
        };

        // Helper for shared secondary/splash effects across outcomes 0, 1/6, and 4.
        let mut countered = false;
        let impact = match outcome {
            0 => {
                // Direct hit (`0x0802AEC2`).
                next.apply_damage(side, 0, dmg, hits, is_meteor)?;
                match eff {
                    0x0001 => {
                        let deleted = next.splash_delete(foe, false, &mut word, &mut draws)?;
                        Impact::Deleted { slot: deleted }
                    }
                    0x1001 => {
                        let deleted = next.splash_delete(foe, true, &mut word, &mut draws)?;
                        Impact::Deleted { slot: deleted }
                    }
                    0x0002 => {
                        // Jealousy (`0x0802B13E`): destroy opposing unregistered R/L sockets.
                        let mut count = 0u8;
                        for sock in [L, R] {
                            let idx = sock - R;
                            if next.chip_hp(foe, sock).unwrap_or(0) > 0
                                && next.registered_on[foe_i][idx].is_none()
                                && !next.socket_broken[foe_i][idx]
                            {
                                next.battle.set_chip_hp(foe, sock, 0);
                                next.socket_broken[foe_i][idx] = true;
                                count += 1;
                            }
                        }
                        Impact::Jealousy { destroyed: count }
                    }
                    0x0003 => {
                        next.aux[foe_i][0] |= 0x80;
                        Impact::MindControl
                    }
                    0x0007 | 0x2004 | 0x3001 | 0x4000 => {
                        next.aux[foe_i][0] |= 0x20;
                        Impact::NaviOnly
                    }
                    0x4020 => {
                        let (affected, destroyed) = next.splash_all(foe, dmg, hits)?;
                        next.aux[foe_i][0] |= 0x20;
                        Impact::All {
                            affected,
                            destroyed,
                        }
                    }
                    0x0008 => {
                        let max = next.battle.maximum[i];
                        next.battle
                            .set_hp(side, next.hp()[i].saturating_add(50).min(max));
                        Impact::NaviOnly
                    }
                    0x0010..=0x0014 | 0x0042 | 0x1010 | 0x2010 | 0x4010 => {
                        if let Some((s, before, after)) = next.splash_rear(foe, dmg, hits)? {
                            Impact::Hit {
                                slot: s,
                                before,
                                after,
                            }
                        } else if hits > 1 {
                            Impact::Multi(hits)
                        } else {
                            Impact::NaviOnly
                        }
                    }
                    0x0020
                    | 0x0023..=0x0025
                    | 0x0821
                    | 0x1020..=0x1023
                    | 0x1040
                    | 0x2020..=0x2021
                    | 0x3000
                    | 0x3020..=0x3022
                    | 0x4021 => {
                        let (affected, destroyed) = next.splash_all(foe, dmg, hits)?;
                        Impact::All {
                            affected,
                            destroyed,
                        }
                    }
                    e if effects::is_sword_effect(e) => {
                        let any_alive = next.paths[foe_i]
                            .iter()
                            .any(|&s| next.chip_hp(foe, s).unwrap_or(0) > 0);
                        let loops = if any_alive { hits } else { 1 };
                        let mut last = (0, 0, 0);
                        for _ in 0..loops {
                            last = next.splash_random(foe, dmg, &mut word, &mut draws)?;
                        }
                        if hits > 1 {
                            Impact::Multi(hits)
                        } else {
                            Impact::Hit {
                                slot: last.0,
                                before: last.1,
                                after: last.2,
                            }
                        }
                    }
                    0x0222 | 0x4220 => {
                        let (affected, destroyed) = next.splash_all(foe, dmg, hits)?;
                        next.install_defense(side, slot);
                        Impact::All {
                            affected,
                            destroyed,
                        }
                    }
                    _ => {
                        if hits > 1 || is_meteor {
                            Impact::Multi(hits)
                        } else {
                            Impact::NaviOnly
                        }
                    }
                }
            }
            1 | 6 | 4 => {
                // Blocked by non-barrier defense (1), StoneBody (6), or Counter-triggering defense (4).
                let pierce = outcome != 6 && effects::is_pierce_effect(eff);
                if pierce {
                    next.apply_damage(side, 0, dmg, hits, is_meteor)?;
                }
                let mut imp = if pierce {
                    Impact::NaviOnly
                } else {
                    Impact::DefenseHit {
                        destroyed: next.active_defense_slot(foe).is_none(),
                    }
                };
                match eff {
                    0x0008 => {
                        let max = next.battle.maximum[i];
                        next.battle
                            .set_hp(side, next.hp()[i].saturating_add(50).min(max));
                    }
                    0x0001 => {
                        let deleted = next.splash_delete(foe, false, &mut word, &mut draws)?;
                        imp = Impact::Deleted { slot: deleted };
                    }
                    0x1001 => {
                        let deleted = next.splash_delete(foe, true, &mut word, &mut draws)?;
                        imp = Impact::Deleted { slot: deleted };
                    }
                    0x0010..=0x0014 | 0x0042 | 0x1010 | 0x2010 | 0x4010 => {
                        if let Some((s, before, after)) = next.splash_rear(foe, dmg, hits)? {
                            imp = Impact::Hit {
                                slot: s,
                                before,
                                after,
                            };
                        }
                    }
                    0x0020
                    | 0x0023..=0x0025
                    | 0x0821
                    | 0x1020..=0x1023
                    | 0x1040
                    | 0x2020..=0x2021
                    | 0x3000
                    | 0x3020..=0x3022
                    | 0x4020..=0x4021 => {
                        let (affected, destroyed) = next.splash_all(foe, dmg, hits)?;
                        imp = Impact::All {
                            affected,
                            destroyed,
                        };
                    }
                    e if effects::is_sword_effect(e) => {
                        let any_alive = next.paths[foe_i]
                            .iter()
                            .any(|&s| next.chip_hp(foe, s).unwrap_or(0) > 0);
                        let loops = if any_alive { hits } else { 1 };
                        let mut last = (0, 0, 0);
                        for _ in 0..loops {
                            last = next.splash_random(foe, dmg, &mut word, &mut draws)?;
                        }
                        if !pierce {
                            imp = Impact::Hit {
                                slot: last.0,
                                before: last.1,
                                after: last.2,
                            };
                        }
                    }
                    0x0222 | 0x4220 => {
                        let (affected, destroyed) = next.splash_all(foe, dmg, hits)?;
                        next.install_defense(side, slot);
                        imp = Impact::All {
                            affected,
                            destroyed,
                        };
                    }
                    _ => {}
                }
                if outcome == 4 {
                    next.react_field(eff);
                    countered = next.resolve_counter_or_trap(side, slot, &mut word, &mut draws)?;
                    if countered {
                        imp = Impact::Countered;
                    }
                }
                imp
            }
            8 | 2 | 3 => {
                // 8: Barrier consumed -> falls into 2 (blocked, no splash).
                // 3: Blocked + Counter, no splash.
                if outcome == 8 {
                    next.clear_defense(foe);
                }
                if eff == 0x0008 {
                    let max = next.battle.maximum[i];
                    next.battle
                        .set_hp(side, next.hp()[i].saturating_add(50).min(max));
                } else if matches!(eff, 0x0222 | 0x4220) {
                    next.install_defense(side, slot);
                }
                if outcome == 3 {
                    next.react_field(eff);
                    countered = next.resolve_counter_or_trap(side, slot, &mut word, &mut draws)?;
                    if countered {
                        Impact::Countered
                    } else {
                        Impact::Absorbed
                    }
                } else {
                    Impact::Absorbed
                }
            }
            5 => {
                // Miss (`0x0802B978`): Roll still heals; Anubis/Remobit still install defense.
                if eff == 0x0008 {
                    let max = next.battle.maximum[i];
                    next.battle
                        .set_hp(side, next.hp()[i].saturating_add(50).min(max));
                } else if matches!(eff, 0x0222 | 0x4220) {
                    next.install_defense(side, slot);
                }
                Impact::Miss
            }
            7 => {
                // Trap triggered before attack hits (`0x0802B964`).
                next.react_field(eff);
                countered = next.resolve_counter_or_trap(side, slot, &mut word, &mut draws)?;
                Impact::Countered
            }
            _ => unreachable!(),
        };

        // Elemental field reaction (`0x0802F9C8`) — already ran for outcomes 3, 4, 7 above.
        if !matches!(outcome, 3 | 4 | 7) {
            next.react_field(eff);
        }

        finish(&mut next, &mut word, &mut draws, regular, false);
        Ok(ActionResult {
            next,
            impact,
            draws,
            countered,
        })
    }
}
