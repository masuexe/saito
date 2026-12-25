//! Instruction-verified A89J battle effect predicates and tables
//! (`0x0802D198..0x0802D8DC` and `0x0803F640..0x0803FD7C`).

/// `0x0803FA88`: Effective attack element used for initiative, damage scaling,
/// defense checks, and elemental field clearing.
pub fn effective_element(effect_word: u16) -> u8 {
    match effect_word {
        0x0025 => 1,          // TurboMan, BassGS -> Fire
        0x0012 | 0x2004 => 4, // Ring, ToadMan -> Elec
        0x0043 => 5,          // Dual Fire/Wood bonus
        _ => (effect_word >> 12) as u8,
    }
}

/// `0x0802D2CC`: Element that deals weakness damage to `def_elem`.
pub fn weakness_of(def_elem: u8) -> u8 {
    match def_elem {
        1 => 2, // Fire <- Aqua
        2 => 4, // Aqua <- Elec
        3 => 1, // Wood <- Fire
        4 => 3, // Elec <- Wood
        _ => 0xFF,
    }
}

/// `0x0802D1E0`: Additive tenths weakness bonus (`+6`, or `+3` for element 5 vs Fire/Wood).
pub fn weakness_bonus(atk_elem: u8, def_elem: u8) -> u32 {
    if atk_elem == 5 {
        if matches!(def_elem, 1 | 3) { 3 } else { 0 }
    } else if atk_elem == weakness_of(def_elem) {
        6
    } else {
        0
    }
}

/// `0x0802D1B8`: Additive tenths field amplification bonus (`+6`).
pub fn field_bonus(atk_elem: u8, stage: u8) -> u32 {
    if matches!((atk_elem, stage), (1, 3) | (4, 2 | 4)) {
        6
    } else {
        0
    }
}

/// `0x0803F640`: Close-range/melee effects that trigger `0x03C0` (Slasher) / `0x03C1` (Mine)
/// and are NOT dodged by `0x03A4` (Shadow) in AI check `0x0803FCA0`.
pub fn is_melee_trigger(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x0030..=0x0034
            | 0x0805
            | 0x0821
            | 0x1022
            | 0x1030
            | 0x2030
            | 0x2800
            | 0x3030
            | 0x4030
    )
}

/// `0x0803F6B8`: Effects blocked on Hole (`stage == 5`) unless AirShoes (`0x00D4`) overrides.
pub fn is_blocked_on_holes(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x0011
            | 0x0031..=0x0034
            | 0x0040
            | 0x0805
            | 0x0821
            | 0x1022
            | 0x1030
            | 0x1040
            | 0x2030
            | 0x2800
            | 0x3030
            | 0x4030
    )
}

/// `0x0803F73C`: Ground-wave effects ALWAYS blocked on Hole (`stage == 5`), even with AirShoes.
pub fn is_hole_ground_wave(effect_word: u16) -> bool {
    matches!(effect_word, 0x0011 | 0x0040 | 0x1040 | 0x13A0)
}

/// `0x0803F768`: Counter effects blocked when triggered on Hole (`stage == 5`).
pub fn is_counter_blocked_on_holes(effect_word: u16) -> bool {
    matches!(effect_word, 0x03A1 | 0x03A2 | 0x13A0)
}

/// `0x0803F7EC`: Sword-class effects (for AntiSword `0x03C2`, Shadow `0x03A4`, Wind/Fan `0x00DA/0x00DB`).
pub fn is_sword_effect(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x0030..=0x0036 | 0x1030 | 0x2030 | 0x3030 | 0x4030
    )
}

/// `0x0803F8BC`: Elemental balloon defenses that absorb/charge damage into `+0xA`
/// and preserve `+0xA` across `RestoreTurnRecords`.
pub fn is_balloon_effect(effect_word: u16) -> bool {
    matches!(effect_word, 0x1200 | 0x2201 | 0x4201)
}

/// `0x0803F9AC`: Effects that ONLY execute on Hole (`stage == 5`).
pub fn is_hole_only_effect(effect_word: u16) -> bool {
    matches!(effect_word, 0x0050 | 0x1021 | 0x2021 | 0x3021)
}

/// `0x0803F9E4`: On-death counters (`0x03B0` / `0x03B1`) that fire when their HP hits 0.
pub fn is_on_death_counter(effect_word: u16) -> bool {
    matches!(effect_word, 0x03B0 | 0x03B1)
}

/// `0x0803FA00`: Barriers, Auras, Invis, Mole, StoneBody.
pub fn is_barrier_or_aura(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x0280..=0x0286 | 0x1280 | 0x2280 | 0x2281 | 0x3280 | 0x3281 | 0x4280
    )
}

/// `0x0803FABC`: Unblockable attacks (Anubis `0x0222` & Spice `0x3000`) that bypass `0x0802D8DC`.
pub fn is_unblockable_attack(effect_word: u16) -> bool {
    matches!(effect_word, 0x0222 | 0x3000)
}

/// `0x0803FADC`: End-of-turn Slot-6 defense triggers (TimeBomb, Prism, Balloons).
pub fn is_slot6_trigger(effect_word: u16) -> bool {
    matches!(effect_word, 0x0226 | 0x0271 | 0x1200 | 0x2201 | 0x4201)
}

/// `0x0803FB20`: Passive defense-slot effects bypassed by incoming attacks (BadMed, Undershirt, AirShoes).
pub fn is_passive_defense(effect_word: u16) -> bool {
    matches!(effect_word, 0x0060 | 0x00D3 | 0x00D4)
}

/// `0x0803FB3C`: Recovery chips checked by AI HP<=20% rule and excluded from Atk+/GaiaSword.
pub fn is_recovery_effect(effect_word: u16) -> bool {
    matches!(effect_word, 0x00D0 | 0x00D9)
}

/// `0x0803FB50`: Field setter effects (`0x00E0..=0x00E6`).
pub fn is_field_setter(effect_word: u16) -> bool {
    matches!(effect_word, 0x00E0..=0x00E6)
}

/// `0x0803FB64`: Defensive / setup effects eligible for Turn-Start (`0x0802E978`) and
/// Pre-Navi L-socket (`0x0802F0BC`) AI Slot-In, and excluded from regular AI Slot-In (`0x0802EC7C`).
pub fn is_defensive_slotin(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x00D5
            | 0x00D6
            | 0x0270
            | 0x0271
            | 0x0280..=0x0286
            | 0x03A0
            | 0x03A1
            | 0x03B0
            | 0x03B1
            | 0x1200
            | 0x13B0
            | 0x2201
            | 0x2280
            | 0x2281
            | 0x3280
            | 0x3281
            | 0x4201
            | 0x4220
            | 0x4280
    )
}

/// `0x0803FC18`: TimeBomb (`0x0226`) — eligible for Pre-Navi R-socket AI Slot-In (`0x0802F0BC`).
pub fn is_timebomb(effect_word: u16) -> bool {
    effect_word == 0x0226
}

/// Pure defense/barrier/trap installation effects routed to `0x0802BB4E`.
pub fn is_defense_install_only(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x0060
            | 0x00D3
            | 0x00D4
            | 0x0226
            | 0x0270
            | 0x0271
            | 0x1200
            | 0x2201
            | 0x4201
            | 0x0280..=0x0286
            | 0x1280
            | 0x2280..=0x2281
            | 0x3280..=0x3281
            | 0x4280
            | 0x03A0..=0x03A4
            | 0x03B0..=0x03B2
            | 0x03C0..=0x03C2
            | 0x13A0
            | 0x13B0
            | 0x13C0
            | 0x23C0
            | 0x43C0
    )
}

/// `0x0803FC2C`: AI Slot-In field gate.
/// Returns `0` = normal, `1` = suppress AI Slot-In, `2` = allow (subject to 50% gate).
pub fn ai_slotin_field_gate(effect_word: u16, field: u8, float_flag: bool) -> u8 {
    if is_hole_only_effect(effect_word) {
        return if field == 5 { 2 } else { 1 };
    }
    if effect_word == 0x3000 {
        return if field == 3 { 2 } else { 1 };
    }
    if is_blocked_on_holes(effect_word) {
        if field != 5 {
            return 2;
        }
        return if !is_hole_ground_wave(effect_word) && float_flag {
            2
        } else {
            1
        };
    }
    0
}

/// `0x0803FCA0`: Reactive counter/trap match for Turn-Start AI Slot-In (`0x0802E978`)
/// and exclusion from regular AI Slot-In (`0x0802EC7C`, called with `opp_eff = 0`).
/// Returns `0` = not a reactive counter/trap, `1` = reactive but no match, `2` = match.
pub fn ai_counter_trap_match(my_eff: u16, opp_eff: u16) -> u8 {
    let opp_elem = (opp_eff >> 12) as u8;
    match my_eff {
        0x0060 => {
            if matches!(opp_eff, 0x00D0 | 0x00D9) {
                2
            } else {
                1
            }
        }
        0x03A2 => {
            if opp_elem == 0 {
                2
            } else {
                1
            }
        }
        0x03A3 => {
            if opp_elem != 0 {
                2
            } else {
                1
            }
        }
        0x03A4 => {
            if !is_melee_trigger(opp_eff) {
                2
            } else {
                1
            }
        }
        0x03C0 | 0x03C1 => {
            if is_melee_trigger(opp_eff) {
                2
            } else {
                1
            }
        }
        0x03C2 => {
            if is_sword_effect(opp_eff) {
                2
            } else {
                1
            }
        }
        0x13A0 | 0x13C0 => {
            if opp_elem == 1 {
                2
            } else {
                1
            }
        }
        0x23C0 => {
            if opp_elem == 2 {
                2
            } else {
                1
            }
        }
        0x43C0 => {
            if opp_elem == 4 {
                2
            } else {
                1
            }
        }
        _ => 0,
    }
}

/// `0x0802D850`: Trap trigger check.
/// Returns `6` = trap triggered, `7` = trap bypassed, `0` = not a trap.
pub fn trap_check(atk_eff: u16, def_eff: u16) -> u8 {
    let atk_elem = effective_element(atk_eff);
    match def_eff {
        0x03C0 | 0x03C1 => {
            if is_melee_trigger(atk_eff) {
                6
            } else {
                7
            }
        }
        0x03C2 => {
            if is_sword_effect(atk_eff) {
                6
            } else {
                7
            }
        }
        0x13C0 => {
            if matches!(atk_elem, 1 | 5) {
                6
            } else {
                7
            }
        }
        0x23C0 => {
            if matches!(atk_elem, 2 | 5) {
                6
            } else {
                7
            }
        }
        0x43C0 => {
            if atk_elem == 4 {
                6
            } else {
                7
            }
        }
        _ => 0,
    }
}

/// `0x0802D680`: Defense interaction check against an incoming attack.
/// Returns:
/// - `0`: normal hit on defense object (or Aura pierced, or Break shatters)
/// - `1`: blocked (Invis, Aura <= threshold, conditional counter guard)
/// - `2`: blocked by Barrier-class defense (consumed on hit -> outcome 8)
/// - `3`: weakness shatter (pierces to Navi)
/// - `4`: elemental balloon absorb into `+0xA`
/// - `5`: StoneBody (forces 10 damage)
/// - `6`: trap triggered
/// - `7`: trap bypassed (hits Navi directly)
pub fn defense_interaction(atk_eff: u16, def_eff: u16, prelim_dmg: u16) -> u8 {
    let atk_elem = effective_element(atk_eff);
    let def_elem = (def_eff >> 12) as u8;
    let weak_break = (atk_elem == 5 && matches!(def_elem, 1 | 2)) || atk_elem == weakness_of(def_elem);

    match def_eff {
        0x0280 | 0x0281 => 1,
        0x0282 => 5,
        0x0283 | 0x2280 | 0x3280 => {
            if weak_break {
                3
            } else {
                2
            }
        }
        0x0284 | 0x0285 | 0x0286 | 0x1280 | 0x2281 | 0x3281 | 0x4280 => {
            if weak_break {
                return 3;
            }
            let threshold = match def_eff {
                0x0284 => 100,
                0x0285 => 120,
                0x0286 => 150,
                _ => 80,
            };
            if prelim_dmg > threshold { 0 } else { 1 }
        }
        0x03A2 => u8::from(atk_elem == 0),
        0x03A3 => u8::from(atk_elem != 0),
        0x03A4 => u8::from(!is_sword_effect(atk_eff)),
        0x13A0 | 0x13B0 => u8::from(matches!(atk_elem, 1 | 5)),
        0x1200 => {
            if matches!(atk_elem, 1 | 5) {
                4
            } else if atk_elem == 2 {
                3
            } else {
                0
            }
        }
        0x2201 => {
            if matches!(atk_elem, 2 | 5) {
                4
            } else if atk_elem == 4 {
                3
            } else {
                0
            }
        }
        0x4201 => {
            if atk_elem == 4 {
                4
            } else if atk_elem == 3 {
                3
            } else {
                0
            }
        }
        _ => trap_check(atk_eff, def_eff),
    }
}

/// Fixed hit counts for multi-hit & meteor effects (`0x0802A300..0x0802A43D`).
/// Note: `0x0023` (NumberMan) rolls `(rng % 6) + 1` dynamically.
pub fn fixed_hit_count(effect_word: u16) -> u8 {
    match effect_word {
        0x0009 | 0x0012 | 0x0014 => 2,
        0x000A | 0x0013 | 0x0024 | 0x0036 | 0x0050 | 0x1023 | 0x1050 | 0x2003 | 0x3022 => 3,
        0x000B | 0x1051 => 4,
        0x000C | 0x1052 => 5,
        0x1053 => 6,
        _ => 1,
    }
}

/// Meteor effects whose hit count is drawn as Binomial(`fixed_hit_count`, 0.5).
pub fn is_meteor_effect(effect_word: u16) -> bool {
    matches!(effect_word, 0x0050 | 0x1050..=0x1053)
}

/// Direct-pierce effects (`0x0040..0x4040`) that pierce non-StoneBody defenses (outcome 1 & 4).
pub fn is_pierce_effect(effect_word: u16) -> bool {
    matches!(
        effect_word,
        0x0040..=0x0043 | 0x1040 | 0x1041 | 0x2040 | 0x3040 | 0x4040
    )
}
