--!strict
-- EXE3 rules internal API: exposes controlled access to per-side rules state and setup
-- for chips and weapons (AntiDmg stance, traps, supports, Shadow immunity, DarkHole/DarkLicense,
-- FoldrBak, single-global NavRcycl, and 300-tick free-move Zeta PA state).

local api = {}

export type FolderEntry = { chip: Chip, code: string }
export type TrapKind = "none" | "anti_damage" | "anti_sword" | "anti_navi" | "anti_recovery"

export type RulesState = {
    bug_counts: { [string]: number },
    bug_stopped: boolean,
    bug_base_atk: number,
    bug_base_rapid: number,
    bug_base_charge: number,
    bug_base_blanks: number,
    bug_base_move: number,
    bug_base_hp_drain: number,
    bug_base_custom_drain: number,
    bug_base_panel_trail: number,
    bug_hand_delta: number,
    rush_armed: boolean,
    beat_armed: boolean,
    tango_armed: boolean,
    rush_used: boolean,
    beat_used: boolean,
    tango_used: boolean,
    anti_dmg_stance: number,
    trap_kind: TrapKind,
    trap_damage: number,
    shadow_ticks: number,
    dark_hole_ticks: number,
    last_navi_chip: Chip?,
    last_navi_bonus: number,
    navrcycl_active: boolean,
    navrcycl_bonus: number,
    zeta_ticks: number,
    zeta_chip: Chip?,
    zeta_canon_tier: number,
    zeta_extra: number,
    evercrse_ticks: number,
    evercrse_damage: number,
}

function api.state(side: number): RulesState
    return rules.state_of(side) :: RulesState
end

function api.arm_anti_dmg_stance(side: number, ticks: number)
    local s = api.state(side)
    s.anti_dmg_stance = ticks
end

function api.clear_anti_dmg_stance(side: number)
    local s = api.state(side)
    s.anti_dmg_stance = 0
end

function api.arm_trap(side: number, kind: TrapKind, damage: number)
    local s = api.state(side)
    s.trap_kind = kind
    s.trap_damage = math.clamp(damage, 0, 0xFFFF)
end

function api.clear_trap(side: number)
    local s = api.state(side)
    s.trap_kind = "none"
    s.trap_damage = 0
end

function api.set_shadow_ticks(side: number, ticks: number)
    local s = api.state(side)
    s.shadow_ticks = ticks
end

function api.set_dark_hole(side: number, ticks: number)
    local s = api.state(side)
    s.dark_hole_ticks = math.clamp(ticks, 0, 0xFFFF)
end

function api.has_dark_hole(side: number): boolean
    return api.state(side).dark_hole_ticks > 0
end

-- ROM 0x080B595C: DarkAura, Bass, Bass+, Serenade require either DarkLicense NCP or active DarkHole!
function api.has_dark_access(side: number): boolean
    if api.state(side).dark_hole_ticks > 0 then
        return true
    end
    local stats = battle.navi(side)
    return stats.dark_license == true
end

-- Single global NavRcycl slot across both sides (ROM 0x020380C0 stored on side 0 state).
function api.last_navi_chip(): (Chip?, number)
    local g = api.state(0)
    return g.last_navi_chip, g.last_navi_bonus
end

function api.set_last_navi_chip(chip: Chip, bonus: number)
    local g = api.state(0)
    g.last_navi_chip = chip
    g.last_navi_bonus = math.clamp(bonus, 0, 0xFFFF)
end

-- Arm 300-tick free-move Zeta PA state (ROM 0x080B23FC).
function api.arm_zeta(side: number, ticks: number, chip: Chip?, canon_tier: number, extra: number)
    local s = api.state(side)
    s.zeta_ticks = math.clamp(ticks, 0, 0xFFFF)
    s.zeta_chip = chip
    s.zeta_canon_tier = canon_tier
    s.zeta_extra = math.clamp(extra, 0, 0xFFFF)
end

-- Arm 600-tick EverCrse persistent counter aura (ROM AttackObj[0x71] 0x080E4D68).
function api.arm_evercrse(side: number, ticks: number, damage: number)
    local s = api.state(side)
    s.evercrse_ticks = math.clamp(ticks, 0, 0xFFFF)
    s.evercrse_damage = math.clamp(damage, 0, 0xFFFF)
end

function api.style_type(side: number): string
    local setup = rules.setup_of(side)
    return (setup.style_type :: string?) or "normal"
end

function api.style_element(side: number): string
    local setup = rules.setup_of(side)
    return (setup.style_element :: string?) or "null"
end

-- Restores every chip from side's setup folder back into the battle folder (FoldrBak Giga chip).
function api.restore_folder(side: number)
    local setup = rules.setup_of(side)
    local folder = setup.folder :: { FolderEntry }
    local count = math.min(#folder, 30)
    for i = 1, count do
        local entry = folder[i]
        if entry and entry.chip then
            custom.set_folder(side, i, entry.chip, entry.code)
        end
    end
end

return api
