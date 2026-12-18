--!strict
-- EXE3 rules internal API: exposes controlled access to per-side rules state and setup
-- for chips and weapons (AntiDmg stance, traps, supports, Shadow immunity, DarkHole/DarkLicense,
-- FoldrBak, single-global NavRcycl, and 300-tick free-move Zeta PA state).

local api = {}

export type FolderEntry = { chip: Chip, code: string }
export type TrapKind = "none" | "anti_damage" | "anti_sword" | "anti_navi" | "anti_recovery"

export type RulesState = {
    bug_counts: { [string]: number },
    bug_custom_10: boolean,
    bug_invuln_pending: boolean,
    anti_dmg_stance: number,
    trap_kind: TrapKind,
    trap_damage: number,
    shadow_ticks: number,
    dark_hole_ticks: number,
    last_navi_chip: Chip?,
    last_navi_bonus: number,
    navrcycl_suppressed: boolean,
    navrcycl_active: boolean,
    navrcycl_bonus: number,
    foldrbak_used: boolean,
    zeta_chip: Chip?,
    zeta_canon_tier: number,
    evercrse_ticks: number,
    evercrse_damage: number,
    guts_mg_armor: number,
    b_full_charge: boolean,
    chip_b_full_charge: boolean,
    initial_folder: { FolderEntry },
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
    local navi = battle.player(side)
    if navi then
        navi:set_status("shadow", ticks > 0)
    end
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

-- Single global NavRcycl slot across both sides (ROM 0x020380C0 / suppression flag 0x02036A50 on side 0 state).
function api.last_navi_chip(): (Chip?, number)
    local g = api.state(0)
    if g.navrcycl_suppressed then
        return nil, 0
    end
    return g.last_navi_chip, g.last_navi_bonus
end

function api.set_last_navi_chip(chip: Chip, bonus: number)
    local g = api.state(0)
    g.last_navi_chip = chip
    g.last_navi_bonus = math.clamp(bonus, 0, 0xFFFF)
    g.navrcycl_suppressed = false
end

function api.suppress_navrcycl()
    api.state(0).navrcycl_suppressed = true
end

function api.mark_foldrbak_used(side: number)
    api.state(side).foldrbak_used = true
end

-- Arm 300-tick free-move Zeta PA state (ROM 0x080B23FC).
function api.arm_zeta(side: number, pa: Chip?, chip: Chip?, canon_tier: number)
    local s = api.state(side)
    local stats = battle.navi(side)
    stats.pa_ticks = 300
    stats.pa_countdown = pa
    s.zeta_chip = chip
    s.zeta_canon_tier = canon_tier
end

-- Arm 600-tick EverCrse persistent counter aura (ROM AttackObj[0x71] 0x080E4D68).
function api.arm_evercrse(side: number, ticks: number, damage: number)
    local s = api.state(side)
    s.evercrse_ticks = math.clamp(ticks, 0, 0xFFFF)
    s.evercrse_damage = math.clamp(damage, 0, 0xFFFF)
end

-- Track temporary action SuperArmor during Guts Machine Gun (A6BE 0x080B1EDE `0x80` flag)
-- so paralysis/freeze/bubble interruption cannot leak permanent SuperArmor.
function api.hold_guts_mg_armor(side: number)
    api.state(side).guts_mg_armor = 2
end

function api.clear_guts_mg_armor(side: number)
    api.state(side).guts_mg_armor = 0
end

function api.virus_feed(side: number): { number }
    return rules.setup_of(side).virus_feed
end

function api.version(side: number): string
    return rules.setup_of(side).version
end

function api.style_type(side: number): string
    local setup = rules.setup_of(side)
    return (setup.style_type :: string?) or "normal"
end

function api.style_element(side: number): string
    local setup = rules.setup_of(side)
    return (setup.style_element :: string?) or "null"
end

-- Snapshot the starting 30-chip folder at `round_setup` as a fallback when `setup.folder`
-- was omitted (e.g. synthetic unit-test `RoundSetup`s that populate `PlayerSetup.folder` directly).
function api.snapshot_folder(side: number)
    local setup = rules.setup_of(side)
    local setup_folder = setup.folder :: { FolderEntry }?
    if setup_folder and #setup_folder > 0 then
        return
    end
    local s = api.state(side)
    if #s.initial_folder > 0 then
        return
    end
    for _, entry in custom.folder(side) do
        if entry ~= false and entry.chip then
            s.initial_folder[#s.initial_folder + 1] = {
                chip = entry.chip,
                code = entry.code or "*",
            }
        end
    end
end

-- Restores every chip from `side`'s equipped folder (including FoldrBak itself) back into
-- the battle folder and reshuffles it per A3XE `0x08011454` (`0x080FC5B2`):
--   - Resets per-round Mega/Giga class counters (`custom.reset_class_uses`).
--   - Pins `regular_chip` at slot 1 (`order[1]`) if configured.
--   - Runs 30 swap rounds (`60` `console_rng_positive` draws) on `order[start..count]`,
--     rerolling once if a Giga chip lands within `order[1..hand_size]`.
function api.restore_folder(side: number)
    custom.reset_class_uses(side)
    local setup = rules.setup_of(side)
    local setup_folder = setup.folder :: { FolderEntry }?
    local has_setup_folder = setup_folder ~= nil and #(setup_folder :: { FolderEntry }) > 0
    local s = api.state(side)
    local source: { FolderEntry } = if has_setup_folder then (setup_folder :: { FolderEntry }) else s.initial_folder
    local count = math.min(#source, 30)
    if count == 0 then
        return
    end

    local stats = battle.navi(side)
    local base_hand = math.min(stats.custom_level, 10)
    local hand_size = if s.bug_custom_10 then 10 else math.clamp(base_hand + custom.add_bonus(side), 3, 10)
    local reg_zero = if has_setup_folder then (setup.regular_chip :: number?) else nil

    local order: { number } = {}
    for attempt = 1, 2 do
        table.clear(order)
        for i = 1, count do
            order[i] = i
        end
        local start = 1
        if reg_zero ~= nil then
            local reg = reg_zero + 1
            if reg >= 1 and reg <= count then
                order[1], order[reg] = order[reg], order[1]
                start = 2
            end
        end
        local span = count - start + 1
        if span > 1 then
            for _ = 1, 30 do
                local i = start + (battle.console_rng_positive(side) % span)
                local j = start + (battle.console_rng_positive(side) % span)
                order[i], order[j] = order[j], order[i]
            end
        end
        if attempt == 2 then
            break
        end
        local has_giga = false
        for k = 1, math.min(hand_size, count) do
            local entry = source[order[k]]
            if entry and entry.chip and entry.chip.class == "giga" then
                has_giga = true
                break
            end
        end
        if not has_giga then
            break
        end
    end

    for i = 1, count do
        local entry = source[order[i]]
        if entry and entry.chip then
            custom.set_folder(side, i, entry.chip, entry.code)
        end
    end
end

return api
