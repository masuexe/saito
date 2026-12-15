--!strict
-- EXE4.5 Real Operation Controller-3 (no Battle Chip Gate) simulation and AI.
--
-- Mirrors BR4J `Controller3Idle` (0x080B87A4), `RealOpChipSelect` (0x08020036),
-- `RealOpShuffle` (0x08020704), `CheckProgramAdvance` (0x0801F7F8, list 2), and
-- RockMan's Controller-3 attack table (0x08023814, gCommandPause = 12 + (rng & 7)).

local buster = require("../navis/megaman/weapons/buster")
local charged_shot = require("../navis/megaman/weapons/charged_shot")
local guards = require("../navis/megaman/weapons/guards")
local pa = require("@self/pa")
local panels = require("@exelib/auto_battle/panels")
local place = require("./auto_battle/place")

local real_op = {}

-- GBA button masks (`crates/saito-battle/src/input.rs` `keys::*`).
local KEY_A = 0x0001
local KEY_B = 0x0002
local KEY_SELECT = 0x0004
local KEY_RIGHT = 0x0010
local KEY_LEFT = 0x0020
local KEY_R = 0x0100
local KEY_L = 0x0200

-- BR4J 3-tier operation gauge constants (0x0000..=0x4000).
local GAUGE_MAX = 0x4000
local GAUGE_STD = 0x1500
local GAUGE_MEGA = 0x2A00
local GAUGE_GIGA = 0x4000
local GAUGE_LOW_RATE = 0x19
local GAUGE_HIGH_RATE = 0x0C
local GAUGE_PA_RATE = 1

-- RockMan Controller-3 attack gauge deltas (BR4J 0x08023936 / 0x08023994 / 0x080239C4).
local GAUGE_BUSTER_GAIN = 0x0200
local GAUGE_CHARGE_GAIN = 0x0A00
local GAUGE_GUARD_COST = 0x0B00

-- Shuffle and Program Advance timers (BR4J 0x08020704 / 0x0801FA76).
local SHUFFLE_TICKS = 50
local SHUFFLE_INTERVAL = 10
local PA_TICKS = 180
local PA_MAX_SLOTS = 5
local HAND_MAX = 5
local MAX_PLACE_RETRIES = 6

-- Sound roles (matching `rules/roles.luau`).
local SOUND_CURSOR = asset.sound("custom-cursor")
local SOUND_PICK = asset.sound("custom-pick")
local SOUND_OK = asset.sound("custom-ok")
local SOUND_REFUSED = asset.sound("refused")
local SOUND_PA_PART = asset.sound("program-advance-part")
local SOUND_PA = asset.sound("program-advance")

export type State = {
    slot_1: Chip?,
    slot_2: Chip?,
    slot_3: Chip?,
    draw: { Chip },
    cursor: number,
    shuffling: boolean,
    shuffle_ticks: number,
    pa_mode: boolean,
    pa_ticks: number,
    pa_slots: { Chip },
    stance: number,
    ai_wait: number,
    shot_count: number,
    place_retries: number,
    -- Shared with `rules/auto_battle/place.luau`.
    place_step: number,
    place_busy: boolean,
    place_ready: boolean,
    place_chip: Chip?,
    place_target: Object?,
    next_target: number,
    sword_pick: number,
}

real_op.state = {
    slot_1 = "chip",
    slot_2 = "chip",
    slot_3 = "chip",
    draw = schema.list("chip", 30),
    cursor = "u8",
    shuffling = "bool",
    shuffle_ticks = "u8",
    pa_mode = "bool",
    pa_ticks = "u8",
    pa_slots = schema.list("chip", PA_MAX_SLOTS),
    stance = "u8",
    ai_wait = "u16",
    shot_count = "u8",
    place_retries = "u8",
    place_step = "u8",
    place_busy = "bool",
    place_ready = "bool",
    place_chip = "chip",
    place_target = "object",
    next_target = "u8",
    sword_pick = "u8",
} :: StateSchema

local function state(): State
    return rules.state() :: State
end

local function get_slot(s: State, idx: number): Chip?
    if idx == 0 then
        return s.slot_1
    elseif idx == 1 then
        return s.slot_2
    else
        return s.slot_3
    end
end

local function set_slot(s: State, idx: number, chip: Chip?)
    if idx == 0 then
        s.slot_1 = chip
    elseif idx == 1 then
        s.slot_2 = chip
    else
        s.slot_3 = chip
    end
end

local function total_remaining(s: State): number
    local n = #s.draw
    if s.slot_1 ~= nil then
        n += 1
    end
    if s.slot_2 ~= nil then
        n += 1
    end
    if s.slot_3 ~= nil then
        n += 1
    end
    return n
end

local function chip_cost(chip: Chip): number
    if chip.class == "giga" then
        return GAUGE_GIGA
    elseif chip.class == "mega" then
        return GAUGE_MEGA
    end
    return GAUGE_STD
end

local function chip_base_damage(side: number, chip: Chip): number
    local d: any = chip.damage
    if type(d) == "number" then
        return d :: number
    elseif type(d) == "function" then
        local fn: (number, Chip) -> number = d
        return fn(side, chip)
    end
    return 0
end

local function add_gauge(side: number, delta: number)
    local g = battle.side_gauge(side) + delta
    if g < 0 then
        g = 0
    elseif g > GAUGE_MAX then
        g = GAUGE_MAX
    end
    battle.set_side_gauge(side, g)
end

local function publish_hud(side: number, s: State)
    battle.set_real_op_hud(side, {
        slots = { s.slot_1, s.slot_2, s.slot_3 },
        cursor = s.cursor,
        deck_remaining = total_remaining(s),
        shuffling = s.shuffling,
        pa_mode = s.pa_mode,
        pa_count = #s.pa_slots,
        stance = s.stance,
    })
end

-- Advance cursor in `dir` (+1 right, -1 left) to the next occupied slot.
local function move_cursor(s: State, dir: number): boolean
    local cur = s.cursor
    for step = 1, 2 do
        local cand = (cur + dir * step + 3) % 3
        if get_slot(s, cand) ~= nil then
            s.cursor = cand
            return true
        end
    end
    return false
end

-- Ensure cursor sits on an occupied slot if any remain.
local function snap_cursor(s: State)
    if get_slot(s, s.cursor) ~= nil then
        return
    end
    move_cursor(s, 1)
end

-- Pull chip from visible slot `idx` (0..=2) and refill from the front of `s.draw`.
local function consume_slot(s: State, idx: number): Chip?
    local chip = get_slot(s, idx)
    if chip == nil then
        return nil
    end
    local draw_n = #s.draw
    if draw_n > 0 then
        set_slot(s, idx, s.draw[1])
        local rest: { Chip } = {}
        for i = 2, draw_n do
            table.insert(rest, s.draw[i])
        end
        s.draw = rest
    else
        set_slot(s, idx, nil)
        snap_cursor(s)
    end
    return chip
end

-- Collect all remaining chips (visible slots + draw pile), shuffle, and re-deal.
local function shuffle_deck(s: State)
    local all: { Chip } = {}
    for idx = 0, 2 do
        local c = get_slot(s, idx)
        if c ~= nil then
            table.insert(all, c)
        end
    end
    for i = 1, #s.draw do
        table.insert(all, s.draw[i])
    end
    local n = #all
    if n <= 1 then
        return
    end
    local order = battle.shuffle_order(n, n)
    local shuffled: { Chip } = {}
    for i = 1, n do
        shuffled[i] = all[order[i]]
    end
    s.slot_1 = shuffled[1]
    s.slot_2 = shuffled[2]
    s.slot_3 = shuffled[3]
    local rest: { Chip } = {}
    for i = 4, n do
        table.insert(rest, shuffled[i])
    end
    s.draw = rest
    snap_cursor(s)
end

local function clear_pa(s: State)
    s.pa_mode = false
    s.pa_ticks = 0
    s.pa_slots = {}
end

-- Initialize a side's shuffled 30-chip deck and initial HUD at round start.
function real_op.round_start(side: number)
    local s = state()
    local folder = battle.player_folder(side)
    local n = #folder
    s.slot_1 = nil
    s.slot_2 = nil
    s.slot_3 = nil
    s.draw = {}
    if n > 0 then
        local order = battle.shuffle_order(n, math.max(n, 1))
        local rest: { Chip } = {}
        for i = 1, n do
            local chip = folder[order[i]]
            if i == 1 then
                s.slot_1 = chip
            elseif i == 2 then
                s.slot_2 = chip
            elseif i == 3 then
                s.slot_3 = chip
            else
                table.insert(rest, chip)
            end
        end
        s.draw = rest
    end
    s.cursor = 0
    s.shuffling = false
    s.shuffle_ticks = 0
    clear_pa(s)
    s.stance = 0
    s.ai_wait = 12
    s.shot_count = 0
    s.place_retries = 0
    s.place_step = 0
    s.place_busy = false
    s.place_ready = false
    s.place_chip = nil
    s.place_target = nil
    s.next_target = 0
    s.sword_pick = 0
    battle.set_side_gauge(side, 0)
    publish_hud(side, s)
end

-- Per-tick Controller-3 HUD/gauge/input update (called from `hooks.fight_tick`).
function real_op.fight_tick(side: number)
    local s = state()
    if battle.dimmed() then
        publish_hud(side, s)
        return
    end

    -- 1. Advance this side's operation gauge (BR4J 0x0801F9FC), scaling by FstGauge/SloGauge.
    local g = battle.side_gauge(side)
    if g < GAUGE_MAX then
        local rate = if s.pa_mode
            then GAUGE_PA_RATE
            elseif g < GAUGE_STD then GAUGE_LOW_RATE
            else GAUGE_HIGH_RATE
        if not s.pa_mode then
            local speed = battle.gauge_rate()
            if speed > 0x20 then
                rate *= 2
            elseif speed < 0x20 then
                rate = (rate + 1) // 2
            end
        end
        g = math.min(GAUGE_MAX, g + rate)
        battle.set_side_gauge(side, g)
    end

    -- 2. Shuffle animation countdown (50 ticks, reshuffle every 10 ticks).
    if s.shuffling then
        if s.shuffle_ticks > 0 then
            s.shuffle_ticks -= 1
            if s.shuffle_ticks % SHUFFLE_INTERVAL == 9 then
                shuffle_deck(s)
                battle.play_sound_for(side, SOUND_CURSOR)
            end
        end
        if s.shuffle_ticks == 0 then
            s.shuffling = false
        end
        publish_hud(side, s)
        return
    end

    -- 3. Program Advance timeout countdown (180 ticks).
    if s.pa_mode then
        if s.pa_ticks > 0 then
            s.pa_ticks -= 1
        end
        if s.pa_ticks == 0 then
            if #s.pa_slots > 0 then
                battle.set_side_gauge(side, 0)
            end
            clear_pa(s)
        end
    end

    -- 4. Decode this side's edge-triggered button presses.
    local _held, pressed, _released = battle.side_input(side)
    if pressed ~= 0 then
        -- Cursor left / right.
        if bit32.band(pressed, KEY_LEFT) ~= 0 then
            if move_cursor(s, -1) then
                battle.play_sound_for(side, SOUND_CURSOR)
            end
        elseif bit32.band(pressed, KEY_RIGHT) ~= 0 then
            if move_cursor(s, 1) then
                battle.play_sound_for(side, SOUND_CURSOR)
            end
        end

        -- SELECT: enter PA input mode (requires gauge >= 0x1500 and at least one chip).
        if bit32.band(pressed, KEY_SELECT) ~= 0 and not s.pa_mode then
            if battle.side_gauge(side) >= GAUGE_STD and total_remaining(s) > 0 then
                s.pa_mode = true
                s.pa_ticks = PA_TICKS
                s.pa_slots = {}
                s.stance = 0
                battle.play_sound_for(side, SOUND_PICK)
            else
                battle.play_sound_for(side, SOUND_REFUSED)
            end
        end

        -- B: 50-frame shuffle (requires > 2 remaining chips and gauge >= 0x1500, not in PA mode).
        if bit32.band(pressed, KEY_B) ~= 0 and not s.pa_mode then
            if battle.side_gauge(side) >= GAUGE_STD and total_remaining(s) > 2 then
                add_gauge(side, -GAUGE_STD)
                s.shuffling = true
                s.shuffle_ticks = SHUFFLE_TICKS
                s.stance = 0
                battle.play_sound_for(side, SOUND_PICK)
                publish_hud(side, s)
                return
            else
                battle.play_sound_for(side, SOUND_REFUSED)
            end
        end

        -- A: confirm chip (normal mode or PA mode).
        if bit32.band(pressed, KEY_A) ~= 0 then
            local chip = get_slot(s, s.cursor)
            if chip == nil then
                battle.play_sound_for(side, SOUND_REFUSED)
            elseif s.pa_mode then
                if battle.side_gauge(side) >= GAUGE_STD and #s.pa_slots < PA_MAX_SLOTS and battle.hand_remaining(side) < HAND_MAX then
                    local picked = consume_slot(s, s.cursor)
                    if picked ~= nil then
                        local seq: { Chip } = {}
                        for i = 1, #s.pa_slots do
                            seq[i] = s.pa_slots[i]
                        end
                        seq[#seq + 1] = picked
                        s.pa_slots = seq
                        s.pa_ticks = PA_TICKS
                        local result = pa.match(s.pa_slots, #s.pa_slots)
                        if result ~= nil then
                            battle.push_hand_chip(side, result, chip_base_damage(side, result), 0, 0)
                            battle.set_side_gauge(side, 0)
                            clear_pa(s)
                            battle.play_sound_for(side, SOUND_PA)
                        elseif #s.pa_slots >= PA_MAX_SLOTS then
                            battle.set_side_gauge(side, 0)
                            clear_pa(s)
                            battle.play_sound_for(side, SOUND_REFUSED)
                        else
                            battle.play_sound_for(side, SOUND_PA_PART)
                        end
                    end
                else
                    battle.play_sound_for(side, SOUND_REFUSED)
                end
            else
                local cost = chip_cost(chip)
                if battle.side_gauge(side) >= cost and battle.hand_remaining(side) < HAND_MAX then
                    if battle.push_hand_chip(side, chip, chip_base_damage(side, chip), 0, 0) then
                        -- BR4J 0x08024DC0: chip record +0x16 bit 0 requires threshold but deducts 0 gauge.
                        if (chip :: any).real_op_free ~= true then
                            add_gauge(side, -cost)
                        end
                        consume_slot(s, s.cursor)
                        s.stance = 0
                        battle.play_sound_for(side, SOUND_OK)
                    else
                        battle.play_sound_for(side, SOUND_REFUSED)
                    end
                else
                    battle.play_sound_for(side, SOUND_REFUSED)
                end
            end
        end

        -- R / L command stances (ignored during PA input mode).
        if not s.pa_mode then
            if bit32.band(pressed, KEY_R) ~= 0 then
                s.stance = if s.stance == 1 then 0 else 1
                battle.play_sound_for(side, SOUND_CURSOR)
            elseif bit32.band(pressed, KEY_L) ~= 0 then
                s.stance = if s.stance == 2 then 0 else 2
                battle.play_sound_for(side, SOUND_CURSOR)
            end
        end
    end

    publish_hud(side, s)
end

-- ---- Controller-3 RockMan AI ------------------------------------------------

local function enemy_target(side: number, s: State): Object?
    local other = 1 - side
    if s.next_target == 0 then
        local obj = field.object_slot(other, 3)
        if obj ~= nil then
            return obj
        end
    end
    return battle.player(other)
end

local function fire_hand_chip(side: number, navi: Object, s: State): "chip" | "nothing"
    s.place_busy = false
    s.place_ready = false
    s.place_chip = nil
    s.place_retries = 0
    navi:set_request("chip", true)
    if navi:use_chip() then
        return "chip"
    end
    battle.advance_hand(side)
    return "nothing"
end

local function step_to_enemy_row(navi: Object): boolean
    local x, y = panels.row_of_nearest_enemy(navi)
    if x ~= nil and y ~= nil and (x ~= navi.panel_x or y ~= navi.panel_y) then
        navi:start_move_to(x :: number, y :: number, navi:move_lag())
        return true
    end
    return false
end

local function fire_rockman_attack(side: number, navi: Object, s: State, prefer_charged: boolean)
    if prefer_charged then
        add_gauge(side, GAUGE_CHARGE_GAIN)
        navi:start_weapon(charged_shot.weapon, 1)
    else
        add_gauge(side, GAUGE_BUSTER_GAIN)
        navi:start_weapon(buster.weapon, 1)
    end
end

local function panel_is_hazard(navi: Object): boolean
    local p = field.panel(navi.panel_x, navi.panel_y)
    if p == nil then
        return false
    end
    return p.kind == "cracked" or p.kind == "poison" or p.kind == "lava"
end

-- Idle controller hook (`hooks.controller`): drives RockMan automatically.
function real_op.controller(side: number, navi: Object): "nothing" | "chip" | "buster" | "moved"
    local s = state()

    -- 1. Execute queued Battle Chips in hand (highest priority).
    local chip = navi:next_chip()
    if chip ~= nil then
        s.stance = 0
        if not navi:chips_enabled() then
            return "nothing"
        end
        local ab = (chip :: any).auto_battle
        local target = enemy_target(side, s)
        if ab ~= nil and target ~= nil then
            if not s.place_busy or s.place_chip ~= chip then
                place.start(s :: any, chip, target)
            end
            if place.step(navi, s :: any) then
                return "nothing"
            end
            if s.place_ready then
                return fire_hand_chip(side, navi, s)
            end
            s.place_retries += 1
            if s.place_retries >= MAX_PLACE_RETRIES then
                return fire_hand_chip(side, navi, s)
            end
            return "nothing"
        end
        -- Program Advance or chip without auto_battle metadata: align row once, then fire.
        if target ~= nil and navi.panel_y ~= target.panel_y and s.place_retries < 2 then
            s.place_retries += 1
            if step_to_enemy_row(navi) then
                return "nothing"
            end
        end
        return fire_hand_chip(side, navi, s)
    end

    -- Clear any stale chip placement state once hand is empty.
    s.place_busy = false
    s.place_ready = false
    s.place_chip = nil
    s.place_retries = 0

    -- 2. L Guard stance: raise Shield (costs 0x0B00 gauge) and return to neutral.
    if s.stance == 2 then
        add_gauge(side, -GAUGE_GUARD_COST)
        s.stance = 0
        navi:start_weapon(guards.shield, 1)
        return "nothing"
    end

    -- 3. R Attack stance: align with opponent row and fire Buster / Charged Shot.
    if s.stance == 1 then
        if s.ai_wait > 0 then
            s.ai_wait -= 1
            return "nothing"
        end
        local enemy = battle.player(1 - side)
        if enemy ~= nil and navi.panel_y ~= enemy.panel_y then
            if step_to_enemy_row(navi) then
                return "nothing"
            end
        end
        local use_charged = s.shot_count >= 2
        if use_charged then
            s.shot_count = 0
        else
            s.shot_count += 1
        end
        s.ai_wait = 12 + bit32.band(battle.rng_positive(), 7)
        fire_rockman_attack(side, navi, s, use_charged)
        return "nothing"
    end

    -- 4. Neutral Controller-3 movement & opportunistic attacks.
    if s.ai_wait > 0 then
        s.ai_wait -= 1
        return "nothing"
    end
    s.ai_wait = 12 + bit32.band(battle.rng_positive(), 7)

    if panel_is_hazard(navi) then
        local x, y = panels.random_own(navi)
        navi:start_move_to(x, y, navi:move_lag())
        return "nothing"
    end

    local roll = bit32.band(battle.rng_positive(), 15)
    if roll < 10 then
        local x, y = panels.random_own(navi)
        if x ~= navi.panel_x or y ~= navi.panel_y then
            navi:start_move_to(x, y, navi:move_lag())
        end
        return "nothing"
    end

    local enemy = battle.player(1 - side)
    if enemy ~= nil and navi.panel_y ~= enemy.panel_y then
        if step_to_enemy_row(navi) then
            return "nothing"
        end
    end
    fire_rockman_attack(side, navi, s, roll >= 14)
    return "nothing"
end

return real_op
