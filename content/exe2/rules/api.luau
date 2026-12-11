--!strict
-- EXE2 battle rules API (`content/exe2/rules/api.luau`):
-- Safe accessors and body-state / trap / Zeta PA mutators shared across `rules/`, `lib/`, `navis/`, and `chips/`.

local chip_hand = require("@exelib/chip_hand")

local api = {}

local FIZZLE_PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 0, palette = 0, steps = 16 }
local FIZZLE_SOUND = asset.sound("areagrab-blocked") -- AE2E `ChipAct12_Fizzle` (`0x08086EE4`): SFX `0xB6`

local GAIA_SKIP: { [string]: boolean } = {
    muramasa = true,
    custswrd = true,
    ["chip-266"] = true,
}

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
    shock_ticks: number,
    shock_last_x: number,
    shock_last_y: number,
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
    air_shoes_state: number,
    cloud_col_mask: number,
    poltrgst_active: boolean,
    poltrgst_side: number,
    poltrgst_lifted: number,
    poltrgst_busy: boolean,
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
    local navi = battle.player(side)
    if navi then
        navi:set_status("shadow", t > 0)
    end
    if t > 0 and s.stone_ticks > 0 then
        s.stone_ticks = 0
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
            navi:set_status("shadow", false)
            navi:set_status("immobilized", true)
            navi:set_status_timer("immobilize", math.max(navi:status_timer("immobilize"), 2))
        end
    elseif had_stone and navi and navi:status_timer("immobilize") <= 2 then
        navi:set_status_timer("immobilize", 0)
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
    s.zeta_canon_tier = math.clamp(tier or 0, 0, 7)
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

function api.arm_air_shoes(side: number)
    local s = api.state(side)
    s.air_shoes_state = 1
    local navi = battle.player(side)
    if navi then
        navi:set_status("air_shoe", true)
    end
    battle.navi(side).air_shoes = true
end

function api.cloud_col_busy(col: number): boolean
    if col < 1 or col > 6 then
        return false
    end
    return bit32.btest(api.state(0).cloud_col_mask, bit32.lshift(1, col))
end

function api.cloud_col_set(col: number, busy: boolean)
    if col < 1 or col > 6 then
        return
    end
    local s0 = api.state(0)
    local bit = bit32.lshift(1, col)
    if busy then
        s0.cloud_col_mask = bit32.bor(s0.cloud_col_mask, bit)
    else
        s0.cloud_col_mask = bit32.band(s0.cloud_col_mask, bit32.bnot(bit))
    end
end

function api.poltrgst_start(side: number)
    local s0 = api.state(0)
    s0.poltrgst_active = true
    s0.poltrgst_side = side
end

function api.poltrgst_stop()
    local s0 = api.state(0)
    s0.poltrgst_active = false
end

function api.poltrgst_active(): boolean
    return api.state(0).poltrgst_active
end

function api.poltrgst_side(): number
    return api.state(0).poltrgst_side
end

function api.poltrgst_lifted(): number
    return api.state(0).poltrgst_lifted
end

function api.poltrgst_inc_lifted()
    local s0 = api.state(0)
    s0.poltrgst_lifted = math.min(255, s0.poltrgst_lifted + 1)
end

function api.poltrgst_dec_lifted()
    local s0 = api.state(0)
    if s0.poltrgst_lifted > 0 then
        s0.poltrgst_lifted -= 1
    end
end

function api.poltrgst_busy(): boolean
    return api.state(0).poltrgst_busy
end

function api.poltrgst_set_busy(busy: boolean)
    api.state(0).poltrgst_busy = busy
end

function api.arm_zeta(side: number, ticks: number, chip: Chip?, tier: number, extra: number)
    api.start_zeta(side, chip, ticks, tier, extra)
end

-- AE2E `ChipAct12_Fizzle` (`0x08086EE4`): Secret Link chips used in the wrong Style
-- spawn a small puff at `(x + 4*facing px, y, z = 48 px)`, play SFX `0xB6`, wait `10`f, and exit.
function api.start_fizzle(me: Object)
    me:open_counter_window()
    me:set_status("using_action", true)
    local p = me.pos
    battle.effect(Vec3.new(int.i32(p.x + me.facing * 0x04_0000), p.y, int.i32(p.z + 0x30_0000)), FIZZLE_PUFF_FX)
    battle.play_sound(FIZZLE_SOUND)
end

-- AE2E `CustomConfirmApplyGaiaSwrdSteal` (`0x0800C20C..0x0800C2C8`):
-- Scans `side`'s hand from `start_slot` (default `0`) for the first `gaiaswrd` (`0xFE`).
-- Consumes all subsequent non-PA (`class ~= "program_advance"`) entries, adding `damage + attack_bonus + charge_bonus`
-- of eligible damaging chips (`has_damage`, excluding `muramasa` and `custswrd`) to `gaiaswrd`'s `damage`,
-- while preserving formed PAs (`class == "program_advance"`) with `attack_bonus = 0`, compacting slots,
-- and syncing `navi.chips_held`. Returns the bonus damage absorbed on this call.
function api.apply_gaia_hand_steal(side: number, start_slot: number?): number
    local first = start_slot or 0
    local gaia_slot = -1
    for i = first, 9 do
        local c = chip_hand.chip(side, i)
        if c == nil then
            break
        end
        if c.id == "gaiaswrd" then
            gaia_slot = i
            break
        end
    end
    if gaia_slot < 0 then
        return 0
    end

    local absorbed = 0
    local kept: { { chip: Chip, damage: number, ab: number, cb: number, turn: number, marks: number } } = {}
    local slot = gaia_slot + 1
    local total_slots = slot
    while slot < 10 do
        local c = chip_hand.chip(side, slot)
        if c == nil then
            break
        end
        total_slots = slot + 1
        local d = (battle.hand_entry(side, slot, "damage") :: number) or 0
        local ab = (battle.hand_entry(side, slot, "attack_bonus") :: number) or 0
        local cb = (battle.hand_entry(side, slot, "charge_bonus") :: number) or 0
        local trn = (battle.hand_entry(side, slot, "turn") :: number) or 0
        local mrk = (battle.hand_entry(side, slot, "marks") :: number) or 0
        if c.class == "program_advance" then
            kept[#kept + 1] = { chip = c, damage = d, ab = 0, cb = cb, turn = trn, marks = mrk }
        else
            local cid = c.id or ""
            if chip_hand.damages(side, slot) and not GAIA_SKIP[cid] and d < 9999 then
                absorbed += d + ab + cb
            end
        end
        slot += 1
    end

    if absorbed > 0 then
        local gd = (battle.hand_entry(side, gaia_slot, "damage") :: number) or 200
        battle.set_hand_entry(side, gaia_slot, "damage", math.min(9999, gd + absorbed))
    end

    for i = gaia_slot + 1, total_slots - 1 do
        local k = kept[i - gaia_slot]
        if k ~= nil then
            battle.set_hand_entry(side, i, "chip", k.chip)
            battle.set_hand_entry(side, i, "damage", k.damage)
            battle.set_hand_entry(side, i, "attack_bonus", k.ab)
            battle.set_hand_entry(side, i, "charge_bonus", k.cb)
            battle.set_hand_entry(side, i, "turn", k.turn)
            battle.set_hand_entry(side, i, "marks", k.marks)
        else
            battle.set_hand_entry(side, i, "chip", nil)
            battle.set_hand_entry(side, i, "damage", 0)
            battle.set_hand_entry(side, i, "attack_bonus", 0)
            battle.set_hand_entry(side, i, "charge_bonus", 0)
        end
    end

    local cur = battle.hand_cursor(side)
    local held_left = 0
    for i = cur, 9 do
        if chip_hand.chip(side, i) == nil then
            break
        end
        held_left += 1
    end
    local navi = battle.player(side)
    if navi then
        navi.chips_held = held_left
    end
    return absorbed
end

return api
