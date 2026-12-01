--!strict
-- EXE2 battle rules API (`content/exe2/rules/api.luau`):
-- Safe accessors and body-state / trap / Zeta PA mutators shared across `rules/`, `lib/`, `navis/`, and `chips/`.

local api = {}

export type TrapKind =
    "none"
    | "anti_fire"
    | "anti_elec"
    | "anti_water"
    | "anti_damage"
    | "anti_sword"
    | "anti_navi"
    | "anti_recovery"
    | "body_guard"

export type BattleSideState = {
    shadow_ticks: number,
    stone_ticks: number,
    drop_down_ticks: number,
    pop_up_ticks: number,
    pop_up_chip_active: boolean,
    magnet_cooldown: number,
    trap_kind: TrapKind,
    trap_damage: number,
    zeta_ticks: number,
    zeta_chip: Chip?,
    zeta_canon_tier: number,
    zeta_extra: number,
}

local TRAP_ALIASES: { [string]: TrapKind } = {
    none = "none",
    [""] = "none",
    fire = "anti_fire",
    heat = "anti_fire",
    anti_fire = "anti_fire",
    antifire = "anti_fire",
    elec = "anti_elec",
    anti_elec = "anti_elec",
    antielec = "anti_elec",
    aqua = "anti_water",
    water = "anti_water",
    watr = "anti_water",
    anti_water = "anti_water",
    anti_aqua = "anti_water",
    antiwatr = "anti_water",
    damage = "anti_damage",
    dmg = "anti_damage",
    anti_damage = "anti_damage",
    antidmg = "anti_damage",
    sword = "anti_sword",
    swrd = "anti_sword",
    anti_sword = "anti_sword",
    antiswrd = "anti_sword",
    navi = "anti_navi",
    anti_navi = "anti_navi",
    antinavi = "anti_navi",
    recovery = "anti_recovery",
    recv = "anti_recovery",
    anti_recovery = "anti_recovery",
    antirecv = "anti_recovery",
    body_guard = "body_guard",
    bodygrd = "body_guard",
}

function api.state(side: number): BattleSideState
    return rules.state_of(side) :: BattleSideState
end

function api.style_type(side: number): StyleType
    local setup = rules.setup_of(side)
    return (setup.style_type or "normal") :: StyleType
end

function api.style_element(side: number): StyleElement
    local setup = rules.setup_of(side)
    local st = (setup.style_type or "normal") :: StyleType
    if st == "normal" or st == "hub" then
        return "null"
    end
    return (setup.style_element or "null") :: StyleElement
end

function api.style_level(side: number): number
    local setup = rules.setup_of(side)
    return math.clamp(setup.style_level or 3, 1, 3)
end

local function sync_body_visual(side: number, s: BattleSideState)
    local stats = battle.navi(side)
    if s.stone_ticks > 0 then
        stats.body_visual = 1
    elseif s.shadow_ticks > 0 then
        stats.body_visual = 2
    else
        stats.body_visual = 0
    end
end

function api.set_shadow(side: number, ticks: number)
    local s = api.state(side)
    local t = math.clamp(ticks, 0, 0xFFFF)
    s.shadow_ticks = t
    if t > 0 and s.stone_ticks > 0 then
        s.stone_ticks = 0
        local navi = battle.player(side)
        if navi and navi:status_timer("immobilize") == 0 then
            navi:set_status("immobilized", false)
        end
    end
    sync_body_visual(side, s)
end

api.set_shadow_ticks = api.set_shadow

function api.set_stone_body(side: number, ticks: number)
    local s = api.state(side)
    local t = math.clamp(ticks, 0, 0xFFFF)
    local had_stone = s.stone_ticks > 0
    s.stone_ticks = t
    local navi = battle.player(side)
    if t > 0 then
        s.shadow_ticks = 0
        if navi then
            navi:set_status("immobilized", true)
        end
    elseif had_stone and navi and navi:status_timer("immobilize") == 0 then
        navi:set_status("immobilized", false)
    end
    sync_body_visual(side, s)
end

function api.set_drop_down(side: number, ticks: number)
    local s = api.state(side)
    local t = math.clamp(ticks, 0, 0xFFFF)
    s.drop_down_ticks = t
    if t > 0 then
        s.pop_up_ticks = 0
        s.pop_up_chip_active = false
        local navi = battle.player(side)
        if navi then
            navi:set_status_timer("flash", t)
            navi:set_status("invisible", true)
        end
    end
end

function api.set_pop_up(side: number, ticks: number)
    local s = api.state(side)
    local t = math.clamp(ticks, 0, 0xFFFF)
    s.pop_up_ticks = t
    if t > 0 then
        s.drop_down_ticks = 0
        s.pop_up_chip_active = false
        local navi = battle.player(side)
        if navi then
            navi:set_status_timer("flash", t)
            navi:set_status("invisible", true)
        end
    end
end

function api.set_anti_trap(side: number, kind: string, damage: number?)
    local s = api.state(side)
    local alias = TRAP_ALIASES[string.lower(kind)]
    s.trap_kind = if alias ~= nil then alias else "none"
    s.trap_damage = math.clamp(damage or 0, 0, 0xFFFF)
end

function api.clear_anti_trap(side: number)
    local s = api.state(side)
    s.trap_kind = "none"
    s.trap_damage = 0
end

function api.start_zeta(side: number, chip: Chip?, ticks: number?, tier: number?, extra: number?)
    local s = api.state(side)
    local dur = math.clamp(ticks or 300, 0, 0xFFFF)
    s.zeta_ticks = dur
    s.zeta_chip = chip
    s.zeta_canon_tier = math.clamp(tier or 0, 0, 3)
    s.zeta_extra = math.clamp(extra or 0, 0, 0xFFFF)
    if dur > 0 then
        s.drop_down_ticks = 0
        s.pop_up_ticks = 0
        s.pop_up_chip_active = false
        local navi = battle.player(side)
        if navi then
            navi:set_status_timer("flash", dur)
            navi:set_status("invisible", true)
        end
    end
end

function api.arm_zeta(side: number, ticks: number, chip: Chip?, tier: number, extra: number)
    api.start_zeta(side, chip, ticks, tier, extra)
end

return api
