--!strict
-- EXE4.5 Real Operation Controller-3 (no Battle Chip Gate) simulation and AI.
--
-- Mirrors BR4J `Controller3Idle` (0x080B87A4), `RealOpChipSelect` (0x08020036),
-- `RealOpShuffle` (0x08020704), `CheckProgramAdvance` (0x0801F7F8, list 2), and
-- the three Controller-3 command tables (0x08023814).

local junk = require("../navis/junk")
local skills = require("../navis/skills")
local ai = require("@self/ai")
local pa = require("@self/pa")
local chips = require("../chips")
local operation = require("./operation")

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

-- Shuffle and Program Advance timers (BR4J 0x08020704 / 0x0801FA76).
local SHUFFLE_TICKS = 50
local SHUFFLE_INTERVAL = 10
local PA_TICKS = 180
local PA_MAX_SLOTS = 5
local HAND_MAX = 5
local AUTO_CHARGE_REARM_TICKS = 30 -- ~0.5 s when the action discards L/R input.
-- BR4J `0x08024A8A`: default formation distance (`op-state +0x0E = 3`).
local DEFAULT_DISTANCE = 3

-- Sound roles (matching `rules/roles.luau`).
local SOUND_CURSOR = asset.sound("custom-cursor")
local SOUND_PICK = asset.sound("custom-pick")
local SOUND_REAL_OP_CHIP = asset.sound("real-op-chip")
local SOUND_REAL_OP_SHUFFLE = asset.sound("real-op-shuffle")
local SOUND_REFUSED = asset.sound("refused")
local SOUND_PA_PART = asset.sound("program-advance-part")
local SOUND_PA = asset.sound("program-advance")

-- BR4J `AIData + 0x44` Controller-3 request bits (packed into `pending_req`):
--   0x01 <-> 0x00004000 (R activate)
--   0x02 <-> 0x00002000 (L activate)
--   0x04 <-> 0x00020000 (R cancel)
--   0x08 <-> 0x00010000 (L cancel)
--   0x10 <-> 0x00000100 (SELECT PA mode)
--   0x20 <-> 0x00008000 (initial CannonAim snap on R/L activation)
local REQ_R = 0x01
local REQ_L = 0x02
local REQ_CANCEL_R = 0x04
local REQ_CANCEL_L = 0x08
local REQ_PA = 0x10
local REQ_SNAP_AIM = 0x20
local REQ_LR_ACTIVATE = bit32.bor(REQ_R, REQ_L)
local REQ_LR_ALL = bit32.bor(REQ_R, REQ_L, REQ_CANCEL_R, REQ_CANCEL_L, REQ_SNAP_AIM)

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
    pending_req: number,
    charge_armed: boolean,
    auto_charge_cooldown: number,
    auto_charge_held: boolean,
    ai_wait: number,
    attack_stuck: number,
    burst_mode: number,
    attack_phase: number, sword_sub: number,
    impaired_sub: number, impaired_wait: number, impaired_chip_phase: number,
    normal_chip_active: boolean, prev_behaviour: number, prev_target: Object?,
    distance: number, place_retries: number,
    -- Shared with `rules/auto_battle/place.luau`.
    place_step: number, place_busy: boolean, place_ready: boolean,
    place_chip: Chip?, place_target: Object?,
    next_target: number, sword_pick: number,
    junk_delay: number, junk_last: number, junk_prev: number, junk_oldest: number,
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
    pending_req = "u8",
    charge_armed = "bool",
    auto_charge_cooldown = "u8",
    auto_charge_held = "bool",
    ai_wait = "u16",
    attack_stuck = "u8",
    burst_mode = "u8",
    attack_phase = "u8", sword_sub = "u8",
    impaired_sub = "u8", impaired_wait = "u16", impaired_chip_phase = "u8",
    normal_chip_active = "bool", prev_behaviour = "u8", prev_target = "object",
    distance = "u8", place_retries = "u8",
    place_step = "u8", place_busy = "bool", place_ready = "bool",
    place_chip = "chip", place_target = "object",
    next_target = "u8", sword_pick = "u8",
    junk_delay = "u8", junk_last = "u8", junk_prev = "u8", junk_oldest = "u8",
} :: StateSchema

local function state(): State
    return rules.state() :: State
end

-- BR4J 0x0800C51C, table 0x0800C554. Behaviour 2 or 10 pulses on the
-- battle clock, even between shots. Paralysis paints over it at 0x080146A0.
local BLUE = { 4, 8, 12, 16, 20, 24, 28, 31, 31, 28, 24, 20, 16, 12, 8, 4 }

-- BR4J 0x0801113A, table 0x08011174. Called at 0x080146AC (after stance pulse,
-- paralysis blink, and counter flash): pulses gold (R = G = v, B = 0) over 32
-- ticks of the battle clock while PA input mode (`op-state +0x50`) is active.
local GOLD = {
    0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30,
    30, 28, 26, 24, 22, 20, 18, 16, 14, 12, 10, 8, 6, 4, 2, 0,
}

function real_op.navi_shader(side: number, navi: Object): number?
    if battle.player(side) ~= navi then
        return nil
    end
    local s = state()
    if s.pa_mode then
        local v = GOLD[bit32.band(battle.battle_time(), 31) + 1]
        return bit32.bor(v, bit32.lshift(v, 5))
    end
    -- BR4J 08027EBE uses the regular charge glow. Operation modes and Marking
    -- (`op-state +0x16 != 0`) take precedence over either stance at 08024FF4.
    local op = operation.of(side)
    if s.stance == 0 or op.mode ~= nil or op.mark_ticks > 0 then
        return nil
    end
    -- BR4J 080284A8: Guard and Wind commands execute and clear stance on the
    -- first idle tick without pulsing blue while waiting for idle.
    local setup = rules.setup_of(side)
    local action = if s.stance == 1 then setup.action_r else setup.action_l
    if action ~= nil then
        local move = skills.command(side, action).move
        if move == "guard" or move == "suction" or move == "fan" then
            return nil
        end
    end
    if navi:status("blind") or navi:status("confused") or navi:status("paralyzed") or navi:status("dead") then
        return nil
    end
    return bit32.lshift(BLUE[bit32.band(battle.battle_time(), 15) + 1], 10)
end

local function get_slot(s: State, idx: number, catalog: { Chip? }?): Chip?
    if catalog then
        return catalog[idx + 1]
    end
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
    -- Keep the normal deal available for an instant restore while Tactics is paused.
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
local function move_cursor(s: State, dir: number, catalog: { Chip? }?): boolean
    local cur = s.cursor
    for step = 1, 2 do
        local cand = (cur + dir * step + 3) % 3
        if get_slot(s, cand, catalog) ~= nil then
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
local function consume_slot(side: number, s: State, idx: number)
    -- Practice supplies a rolling window independent of the normal draw pile.
    if battle.consume_practice_slot(side, idx) then
        return
    end
    local chip = get_slot(s, idx)
    if chip == nil then
        return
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

-- BR4J 0x08024EFE: the PA sequence and the five-chip execution queue are independent.
local function confirm_pa(side: number, s: State, chip: Chip)
    if battle.side_gauge(side) < GAUGE_STD then
        battle.play_sound_for(side, SOUND_REFUSED)
        return
    end
    local slot = s.cursor
    -- 0x08024F46 resets the timer on any miss, including a full sequence.
    s.pa_ticks = PA_TICKS
    if #s.pa_slots >= PA_MAX_SLOTS then
        return
    end
    consume_slot(side, s, slot)
    local seq: { Chip } = {}
    for i = 1, #s.pa_slots do
        seq[i] = s.pa_slots[i]
    end
    seq[#seq + 1] = chip
    s.pa_slots = seq
    local result = pa.match(seq, #seq)
    if result == nil then
        battle.play_sound_for(side, SOUND_PA_PART)
        return
    end

    -- The original refills the same slot twice on a match, first for the
    -- ingredient (0x080251F2), then for the queued result (0x080251A6).
    if battle.push_hand_chip(side, result, chip_base_damage(side, result), 0, 0) then
        consume_slot(side, s, slot)
    end
    battle.set_side_gauge(side, 0)
    clear_pa(s)
    battle.play_sound_for(side, SOUND_PA)
end

-- Initialize a side's shuffled 30-chip deck and initial HUD at round start.
function real_op.round_start(side: number)
    operation.reset(side)
    local s = state()
    local folder = battle.player_folder(side)
    local n = #folder
    s.slot_1 = nil
    s.slot_2 = nil
    s.slot_3 = nil
    s.draw = {}
    if n > 0 then
        local order = battle.shuffle_order(n, math.max(n, 1))
        -- Keep the round's RNG draws even when Practice deals in saved order.
        local ordered = if battle.practice_folder_order() then custom.folder(side) else nil
        local rest: { Chip } = {}
        for i = 1, n do
            local entry = if ordered then ordered[i] else nil
            local chip = if entry then entry.chip else folder[order[i]]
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
    -- BR4J: Real Operation opens with the cursor on the center slot (slot 1),
    -- falling back to slot 0 if fewer than two chips were dealt.
    s.cursor = if s.slot_2 ~= nil then 1 else 0
    s.shuffling = false
    s.shuffle_ticks = 0
    clear_pa(s)
    s.stance = 0
    s.pending_req = 0
    s.charge_armed = false
    s.auto_charge_cooldown = 0
    s.auto_charge_held = false
    s.ai_wait = 12
    s.attack_stuck = 0
    s.burst_mode = 0
    s.attack_phase = 0
    s.sword_sub = 0
    s.impaired_sub = 0
    s.impaired_wait = 0
    s.impaired_chip_phase = 0
    s.normal_chip_active = false
    s.prev_behaviour = 1
    s.prev_target = nil
    s.distance = DEFAULT_DISTANCE
    s.place_retries = 0
    s.place_step = 0
    s.place_busy = false
    s.place_ready = false
    s.place_chip = nil
    s.place_target = nil
    s.next_target = 0
    s.sword_pick = 0
    -- BR4J 0x08024AB2: Controller 3 opens with one Standard chip ready.
    battle.set_side_gauge(side, GAUGE_STD)
    publish_hud(side, s)
end

-- BR4J 0x08013E80 rewards the side that landed the counter.
function real_op.countered(side: number, _victim: Object)
    battle.add_side_gauge(side, GAUGE_MEGA)
end

-- BR4J 0x080113A0 (Flinch), 0x0801142A (Paralysis), 0x080114FE (Drag) -> 0x08024D1E:
-- clears operated modes (+0xB = 0xFF, +0x2E = 0), PA mode (+0x50 = 0, emptying gauge
-- if any PA ingredient was entered via 0x08028664), and R/L stance (0x080284BC).
-- Leaves Marking (+0x16), element power timers, and BlackWeapon untouched.
function real_op.interrupted(navi: Object)
    local side = navi.alliance
    local s = rules.state_of(side) :: State
    operation.cancel(operation.of(side))
    ai.cancel_stance_charge(side)
    s.stance = 0
    s.charge_armed = false
    s.auto_charge_cooldown = 0
    s.auto_charge_held = false
    -- BR4J 0x08024D34 -> 0x080284BC (clears 0x0003E000) & 0x08024D38 -> 0x08028664 (clears 0x00000100).
    -- Leaves op-state +0xA (`impaired_chip_phase`) and +0xC (`impaired_sub`) intact.
    s.pending_req = 0
    s.attack_phase = 0
    s.sword_sub = 0
    s.attack_stuck = 0
    if s.pa_mode then
        if #s.pa_slots > 0 then
            battle.set_side_gauge(side, 0)
        end
        clear_pa(s)
    end
    publish_hud(side, s)
end

-- BR4J 0x0800D5BC (`EndAction_Clear603F`, `exit_attack()` / `hands_on = true`):
-- clears pending R/L activate bits (0x4000 | 0x2000) when chip actions, Guard (0x25),
-- Barrier/Poltergeist (0x0C), ProtoMan Sword (0x0A), IceMan Ice (0x88), or reactive
-- counters exit. Preserves cancel bits (0x30000) and SELECT (0x100).
function real_op.attack_ended(side: number, navi: Object)
    if battle.player(side) ~= navi then
        return
    end
    local s = state()
    s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ACTIVATE))
    s.charge_armed = false
    -- D5EC exits preserve buffered L/R and skip this hook entirely.
    if s.auto_charge_held then
        s.auto_charge_cooldown = AUTO_CHARGE_REARM_TICKS
    end
end

local function freeze_side(side: number, s: State)
    operation.cancel(operation.of(side))
    ai.cancel_stance_charge(side)
    s.stance = 0
    s.pending_req = 0
    s.charge_armed = false
    s.auto_charge_cooldown = 0
    s.auto_charge_held = false
    s.attack_phase = 0
    s.sword_sub = 0
    s.impaired_sub = 0
    s.impaired_wait = 0
    s.impaired_chip_phase = 0
    s.normal_chip_active = false
    s.attack_stuck = 0
    s.prev_target = nil
    s.place_busy = false
    s.place_ready = false
    s.place_chip = nil
    s.place_target = nil
    s.place_retries = 0
    s.shuffling = false
    s.shuffle_ticks = 0
    if s.pa_mode then
        clear_pa(s)
    end
end

-- BR4J `UpdateController3Shuffle` (0x08025314): 50-frame countdown, shuffling + SFX 0x1D2
-- whenever the decremented counter mod 10 == 9 (ticks 49, 39, 29, 19, 9).
local function step_shuffle(side: number, s: State)
    if s.shuffle_ticks == 0 then
        s.shuffling = false
        return
    end
    s.shuffle_ticks -= 1
    if s.shuffle_ticks % SHUFFLE_INTERVAL == 9 then
        if not battle.shuffle_practice_catalog(side) then
            shuffle_deck(s)
        end
        battle.play_sound_for(side, SOUND_REAL_OP_SHUFFLE)
    end
end

-- Per-tick Controller-3 HUD/gauge/input update (called from `hooks.fight_tick`).
function real_op.fight_tick(side: number)
    local s = state()
    if battle.take_practice_deck_change(side) then
        clear_pa(s)
        s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_PA))
        s.shuffling = false
        s.shuffle_ticks = 0
        if battle.practice_catalog(side) then
            s.cursor = 0
        else
            s.cursor = if s.slot_2 ~= nil then 1 else 0
            snap_cursor(s)
        end
    end
    if battle.dimmed() then
        publish_hud(side, s)
        return
    end

    if battle.navi(side).navi.id == "junkman" then junk.tick(side, s) end
    operation.tick(side)
    local frozen = battle.practice_freeze_ai(side)
    if frozen then
        freeze_side(side, s)
    else
        ai.tick_charge(side, s :: any)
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

    if frozen then
        publish_hud(side, s)
        return
    end

    -- 2. Shuffle animation countdown (BR4J 0x08025314).
    if s.shuffling then
        step_shuffle(side, s)
        publish_hud(side, s)
        return
    end

    -- 3. Decode this side's edge-triggered button presses.
    local _held, pressed, _released = battle.side_input(side)
    if pressed ~= 0 then
        local catalog, count = battle.practice_catalog(side)
        local remaining = if catalog then count else total_remaining(s)

        -- BR4J `Controller3PadUpdate` (0x0800C7F2): SELECT > L > R > RIGHT/LEFT are
        -- mutually exclusive; SELECT/L/R only raise pending bits in `AIData + 0x44`,
        -- which are consumed exclusively when `Controller3Idle` (0x080B87A4) runs.
        if bit32.band(pressed, KEY_SELECT) ~= 0 then
            if not s.pa_mode then
                if battle.side_gauge(side) >= GAUGE_STD and remaining > 0 then
                    s.pending_req = bit32.bor(s.pending_req, REQ_PA)
                else
                    battle.play_sound_for(side, SOUND_REFUSED)
                end
            end
        elseif bit32.band(pressed, KEY_L) ~= 0 then
            local navi = battle.player(side)
            local op = operation.of(side)
            local beh_l = s.stance == 2
                and op.mode == nil
                and op.mark_ticks == 0
                and not s.pa_mode
                and (navi == nil or (not navi:status("blind") and not navi:status("confused")))
            s.pending_req = bit32.bor(s.pending_req, if beh_l then REQ_CANCEL_L else bit32.bor(REQ_L, REQ_SNAP_AIM))
        elseif bit32.band(pressed, KEY_R) ~= 0 then
            local navi = battle.player(side)
            local op = operation.of(side)
            local beh_r = s.stance == 1
                and op.mode == nil
                and op.mark_ticks == 0
                and not s.pa_mode
                and (navi == nil or (not navi:status("blind") and not navi:status("confused")))
            s.pending_req = bit32.bor(s.pending_req, if beh_r then REQ_CANCEL_R else bit32.bor(REQ_R, REQ_SNAP_AIM))
        elseif bit32.band(pressed, KEY_LEFT) ~= 0 then
            if move_cursor(s, -1, catalog) then
                battle.play_sound_for(side, SOUND_CURSOR)
            end
        elseif bit32.band(pressed, KEY_RIGHT) ~= 0 then
            if move_cursor(s, 1, catalog) then
                battle.play_sound_for(side, SOUND_CURSOR)
            end
        end

        -- BR4J 0x08025140 -> 0x080253AE (`StartController3Shuffle`) + same-frame 0x08025314
        -- (`UpdateController3Shuffle`): B plays no extra confirm SFX; the first 0x1D2 fires immediately.
        if bit32.band(pressed, KEY_B) ~= 0 and bit32.band(pressed, KEY_A) == 0 then
            if battle.side_gauge(side) >= GAUGE_STD and remaining > 2 then
                add_gauge(side, -GAUGE_STD)
                s.shuffling = true
                s.shuffle_ticks = SHUFFLE_TICKS
                step_shuffle(side, s)
                publish_hud(side, s)
                return
            else
                battle.play_sound_for(side, SOUND_REFUSED)
            end
        end

        -- A: confirm chip (normal mode or PA mode).
        if bit32.band(pressed, KEY_A) ~= 0 then
            local chip = get_slot(s, s.cursor, catalog)
            if chip == nil then
                battle.play_sound_for(side, SOUND_REFUSED)
            elseif s.pa_mode then
                confirm_pa(side, s, chip)
            else
                local cost = chip_cost(chip)
                if battle.side_gauge(side) >= cost and battle.hand_remaining(side) < HAND_MAX then
                    if battle.push_hand_chip(side, chip, chip_base_damage(side, chip), 0, 0) then
                        -- A moving navi may not dispatch the queued chip until a later tick.
                        ai.cancel_stance_charge(side)
                        s.charge_armed = false
                        -- Saito Auto Charge rule: using a Battle Chip stops an active Auto Charge
                        -- continuation immediately, requiring a manual L/R press after the chip.
                        if s.auto_charge_held then
                            s.stance = 0
                            s.auto_charge_held = false
                            s.auto_charge_cooldown = 0
                            s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ALL))
                            s.attack_phase = 0
                            s.sword_sub = 0
                            s.attack_stuck = 0
                        end
                        -- BR4J 0x08024DC0: chip record +0x16 bit 0 requires threshold but deducts 0 gauge.
                        if (chip :: any).real_op_free ~= true then
                            add_gauge(side, -cost)
                        end
                        consume_slot(side, s, s.cursor)
                        battle.play_sound_for(side, SOUND_REAL_OP_CHIP)
                    else
                        battle.play_sound_for(side, SOUND_REFUSED)
                    end
                else
                    battle.play_sound_for(side, SOUND_REFUSED)
                end
            end
        end
    end

    publish_hud(side, s)
end

local function cancel_pa_if_active(side: number, s: State)
    if s.pa_mode then
        if #s.pa_slots > 0 then
            battle.set_side_gauge(side, 0)
        end
        clear_pa(s)
    end
end

local function activate_stance(side: number, s: State, stance: number)
    if s.stance ~= stance then
        s.stance = stance
        s.auto_charge_held = false
        s.auto_charge_cooldown = 0
        ai.cancel_stance_charge(side)
        s.attack_stuck = 0
        s.attack_phase = 0
        s.sword_sub = 0
        s.ai_wait = 0
        battle.play_sound_for(side, SOUND_CURSOR)
    end
    cancel_pa_if_active(side, s)
end

-- BR4J `UpdateController3Requests` (0x08025044), called exclusively from `Controller3Idle` (0x080B87B8).
local function consume_requests(side: number, s: State)
    local req = s.pending_req
    if req == 0 then
        return
    end
    if bit32.btest(req, REQ_R) then
        req = bit32.band(req, bit32.bnot(bit32.bor(REQ_R, REQ_PA)))
        activate_stance(side, s, 1)
    end
    if bit32.btest(req, REQ_L) then
        req = bit32.band(req, bit32.bnot(bit32.bor(REQ_L, REQ_PA)))
        activate_stance(side, s, 2)
    end
    if bit32.btest(req, REQ_PA) then
        req = bit32.band(req, bit32.bnot(bit32.bor(REQ_PA, REQ_LR_ALL)))
        if not s.pa_mode then
            s.pa_mode = true
            s.pa_ticks = PA_TICKS
            s.pa_slots = {}
            battle.play_sound_for(side, SOUND_PICK)
        end
        -- BR4J 0x080250A4 -> 0x080284BC: clears L/R stance and all L/R request bits.
        s.stance = 0
        s.auto_charge_held = false
        s.auto_charge_cooldown = 0
        ai.cancel_stance_charge(side)
        s.attack_stuck = 0
        s.attack_phase = 0
        s.sword_sub = 0
    end
    s.pending_req = req
end

-- Idle controller hook (`hooks.controller`): delegates to `rules/real_op/ai.luau`.
function real_op.controller(side: number, navi: Object): "nothing" | "chip" | "buster" | "moved"
    local s = state()
    if battle.practice_freeze_ai(side) then
        freeze_side(side, s)
        publish_hud(side, s)
        return "nothing"
    end
    -- BR4J 0x080B87B8: consume pending R/L/SELECT requests, then clear charge-arm bit 0x80 (0x080B87BC).
    consume_requests(side, s)
    s.charge_armed = false
    local function finish_idle(out: "nothing" | "chip" | "buster" | "moved"): "nothing" | "chip" | "buster" | "moved"
        -- BR4J 0x080B87EA: snapshot op-state +0x44 -> +0x48 at the end of Controller3Idle.
        local _, cur_target = battle.real_op_tactics(side)
        s.prev_target = cur_target or battle.player(1 - side)
        publish_hud(side, s)
        return out
    end
    -- BR4J 0x080B87D0: queued reactive counters (0x600) dispatch right after request consumption,
    -- skipping the behaviour table for this tick (`idle.rs` invokes `reactive_chip` immediately after).
    if navi:request("anti_damage_triggered") or navi:request("anti_sword_triggered") or navi:request("guard") then
        return finish_idle("nothing")
    end
    local out = ai.controller(side, navi, s :: any, function()
        s.pa_ticks -= 1
        if s.pa_ticks == 0 then
            if #s.pa_slots > 0 then
                battle.set_side_gauge(side, 0)
            end
            clear_pa(s)
        end
    end)
    return finish_idle(out)
end

return real_op
