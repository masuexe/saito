--!strict
-- EXE4.5 Real Operation Controller-3 navi AI.
--
-- Mirrors BR4J `Controller3Idle` (0x080B87A4), `Controller3DefaultAI` (0x08027F6C),
-- `Controller3ChipUse` (0x080B8990), `CannonAim` (0x08025528), and the 1-panel
-- orthogonal stepping helpers (0x080256A0..0x08025764). Delegates active L/R
-- attack stance (`0x080280A8` / `0x08028254`) to `./attack.luau`.

local warning = require("../../navis/warning")
local jump = require("../../navis/jump")
local skills = require("../../navis/skills")
local panels = require("@exelib/auto_battle/panels")
local place = require("../auto_battle/place")

local chips = require("../../chips")
local operation = require("../operation")
local attack = require("./attack")
local marking = require("./marking")
local operated_mode = require("./mode")

local ai = {}

-- BR4J `0x080B8A26`: after 5 failed chip positioning cycles, force-fire on the next idle tick.
local MAX_PLACE_RETRIES = 5
local GAUGE_MAX = 0x4000

-- BR4J panel threat / body bitmasks (`0x080255E0`, `0x08025620`, `0x080271A0`).
local ENEMY_ATTACK: { [number]: number } = { [0] = 0x50000000, [1] = 0xA0000000 }
local ENEMY_THREAT: { [number]: number } = { [0] = 0x54000000, [1] = 0xA8000000 }
local ENEMY_BODY: { [number]: number } = { [0] = 0x04000000, [1] = 0x08000000 }
local PANEL_LAVA_FLAG = 0x1000
local ELEMENT_FIRE = 1

local OFFSETS_VERTICAL: { { number } } = { { 0, -1 }, { 0, 1 } }
-- BR4J `0x08025988`: weighted orthogonal neighbor offsets for Blind/Confused movement
-- (`{ dx_facing, dy, weight }`: Up=6, Down=6, Forward=2, Backward=2).
local IMPAIRED_STEP_WEIGHTS: { { number } } = {
    { 0, -1, 6 },
    { 0, 1, 6 },
    { 1, 0, 2 },
    { -1, 0, 2 },
}

-- BR4J `AIData + 0x44` Controller-3 request bits (shared with `real_op/init.luau`).
local REQ_LR_CANCEL = 0x0C -- REQ_CANCEL_R (0x04) | REQ_CANCEL_L (0x08)
local REQ_LR_ALL = 0x2F    -- 0x0003E000 (all L/R activate, cancel, and snap bits)
local SOUND_CURSOR = asset.sound("custom-cursor")

export type State = {
    pa_mode: boolean,
    stance: number,
    pending_req: number,
    charge_armed: boolean,
    auto_charge_cooldown: number,
    auto_charge_held: boolean,
    ai_wait: number,
    attack_stuck: number,
    burst_mode: number,
    attack_phase: number,
    sword_sub: number,
    impaired_sub: number,
    impaired_wait: number,
    impaired_chip_phase: number,
    normal_chip_active: boolean,
    prev_behaviour: number,
    prev_target: Object?,
    distance: number,
    place_retries: number,
    place_step: number,
    place_busy: boolean,
    place_ready: boolean,
    place_chip: Chip?,
    place_target: Object?,
    next_target: number,
    sword_pick: number,
}

ai.tick_charge = attack.tick_charge
ai.cancel_stance_charge = attack.cancel_stance_charge

local function tactics_of(side: number, s: State): (number, Object?)
    local dist, target = battle.real_op_tactics(side)
    if dist < 1 or dist > 5 then
        dist = math.max(1, s.distance)
    end
    if target == nil then
        target = battle.player(1 - side)
    end
    return dist, target
end

local function enemy_target(side: number, s: State): Object?
    local _dist, selected = battle.real_op_tactics(side)
    if selected ~= nil then
        return selected
    end
    local other = 1 - side
    if s.next_target == 0 then
        local obj = field.object_slot(other, 3)
        if obj ~= nil then
            return obj
        end
    end
    return battle.player(other)
end

local function clear_place_state(s: State)
    s.place_busy = false
    s.place_ready = false
    s.place_chip = nil
    s.place_target = nil
    s.place_retries = 0
end

local function fire_hand_chip(_side: number, navi: Object, s: State): "chip" | "nothing"
    clear_place_state(s)
    -- Never clobber an active Move (`EngineAction::Move`) or `f1::MOVING` and panel reservations leak.
    if navi:status("moving") then
        return "nothing"
    end
    navi:set_request("chip", true)
    if navi:use_chip() then
        s.normal_chip_active = false
        return "chip"
    end
    -- Never advance/discard the hand if `use_chip` declined; retry on the next idle tick.
    return "nothing"
end

-- BR4J `0x0800CF28` + `0x08025AAC` (`StepTowardPanel` 0x08025764): walkable panel condition
-- forbidding Lava (unless Fire or FloatShoes), without excluding `ENEMY_ATTACK[side]`.
local function toward_step_condition(navi: Object): (number, number)
    local req, forbid = panels.step_condition(navi)
    if not navi:status("float_shoe") and navi.element ~= ELEMENT_FIRE then
        forbid = bit32.bor(forbid, PANEL_LAVA_FLAG)
    end
    return req, forbid
end

-- BR4J `0x0800CF28` + `0x08025750` + `0x08025AAC` (`StepAdjacent*` 0x080256A0..0x08025718):
-- walkable panel condition that also forbids incoming enemy attacks and Lava panels.
local function dodge_step_condition(navi: Object): (number, number)
    local req, forbid = toward_step_condition(navi)
    local side = bit32.band(navi.alliance, 1)
    forbid = bit32.bor(forbid, ENEMY_ATTACK[side])
    return req, forbid
end

-- BR4J `0x080255E8`: panel has an enemy attack, enemy body, or enemy warning.
-- Does not test floor hazards (poison/lava); only `ApplyLavaStepExclude` (`0x08025AAC`) excludes lava when stepping.
local function panel_threatened(navi: Object, x: number, y: number): boolean
    if not field.valid(x, y) then
        return false
    end
    local side = bit32.band(navi.alliance, 1)
    return bit32.band(field.flags(x, y), ENEMY_THREAT[side]) ~= 0 or warning.warned(x, y, side)
end

-- BR4J `0x080255C0`: the panel 1 column ahead of `(x, y)` has an enemy attack.
local function front_threatened(navi: Object, x: number, y: number): boolean
    local fx = x + panels.enemy_direction(navi)
    if not field.valid(fx, y) then
        return false
    end
    local side = bit32.band(navi.alliance, 1)
    return bit32.band(field.flags(fx, y), ENEMY_ATTACK[side]) ~= 0
end

-- BR4J `0x08027164`: any enemy body directly ahead in `navi`'s current row.
local function enemy_ahead_in_row(navi: Object): boolean
    local dir = panels.enemy_direction(navi)
    local side = bit32.band(navi.alliance, 1)
    local mask = ENEMY_BODY[side]
    local x = navi.panel_x + dir
    local y = navi.panel_y
    while field.valid(x, y) do
        if bit32.band(field.flags(x, y), mask) ~= 0 then
            return true
        end
        x += dir
    end
    return false
end

-- BR4J `0x08025528` (`CannonAim`): desired formation cell `(target.x - dir * distance, target.y)`,
-- clamped onto our side's back column or front-most owned column in `target.y`.
local function cannon_aim(navi: Object, target: Object, distance: number): (number, number)
    local x, y = place.cannon_aim_panel(navi, target, distance)
    return x or navi.panel_x, y or navi.panel_y
end

-- Start a 1-panel Controller-3 step (`0x08024BAC` with end_lag = 0) and arm post-step pause (`0x080241D8`: 0..=7).
local function commit_step(navi: Object, s: State, tx: number, ty: number): boolean
    if not navi:can_move() then
        return false
    end
    jump.start(navi, tx, ty)
    -- BR4J `0x080241D8` + `0x08028082`/`0x080283AE` (`sub #1; bge` counts down `wait + 1` idle ticks: 1..=8).
    s.ai_wait = 1 + bit32.band(battle.rng_positive(), 7)
    s.attack_phase = 4
    return true
end

-- BR4J `0x08025764`: step 1 orthogonal panel toward `(tx, ty)` onto a walkable cell avoiding lava and warnings.
local function step_toward(navi: Object, s: State, tx: number, ty: number): boolean
    if not navi:can_move() then
        return false
    end
    local cx, cy = navi.panel_x, navi.panel_y
    local dx = if tx > cx then 1 elseif tx < cx then -1 else 0
    local dy = if ty > cy then 1 elseif ty < cy then -1 else 0
    if dx == 0 and dy == 0 then
        return false
    end
    local req, forbid = toward_step_condition(navi)
    local cand_x: { number } = {}
    local cand_y: { number } = {}
    if dx ~= 0 and field.check(cx + dx, cy, req, forbid) and not warning.warned(cx + dx, cy, nil) then
        table.insert(cand_x, cx + dx)
        table.insert(cand_y, cy)
    end
    if dy ~= 0 and field.check(cx, cy + dy, req, forbid) and not warning.warned(cx, cy + dy, nil) then
        table.insert(cand_x, cx)
        table.insert(cand_y, cy + dy)
    end
    local n = #cand_x
    if n == 0 then
        return false
    end
    local pick = if n == 1 then 1 else (battle.rng_positive() % n) + 1
    return commit_step(navi, s, cand_x[pick], cand_y[pick])
end

-- BR4J `0x08025718` / `0x080256A0` / `0x080256DC`: step 1 orthogonal panel from an offset list.
local function step_adjacent(navi: Object, s: State, offsets: { { number } }): boolean
    if not navi:can_move() then
        return false
    end
    local cx, cy = navi.panel_x, navi.panel_y
    local req, forbid = dodge_step_condition(navi)
    local cand_x: { number } = {}
    local cand_y: { number } = {}
    for _, d in offsets do
        local nx, ny = cx + d[1], cy + d[2]
        if field.valid(nx, ny) and field.check(nx, ny, req, forbid) and not warning.warned(nx, ny, nil) then
            table.insert(cand_x, nx)
            table.insert(cand_y, ny)
        end
    end
    local n = #cand_x
    if n == 0 then
        return false
    end
    local pick = if n == 1 then 1 else (battle.rng_positive() % n) + 1
    return commit_step(navi, s, cand_x[pick], cand_y[pick])
end

local function dodge_vertical(navi: Object, s: State): boolean
    return step_adjacent(navi, s, OFFSETS_VERTICAL)
end

local function dodge_4dir(navi: Object, s: State): boolean
    local dir = panels.enemy_direction(navi)
    return step_adjacent(navi, s, { { 0, -1 }, { 0, 1 }, { -dir, 0 }, { dir, 0 } })
end

local function dodge_ud_back(navi: Object, s: State): boolean
    local dir = panels.enemy_direction(navi)
    return step_adjacent(navi, s, { { 0, -1 }, { 0, 1 }, { -dir, 0 } })
end

local NAV: {
    cannon_aim: (navi: Object, target: Object, distance: number) -> (number, number),
    panel_threatened: (navi: Object, x: number, y: number) -> boolean,
    front_threatened: (navi: Object, x: number, y: number) -> boolean,
    enemy_ahead_in_row: (navi: Object) -> boolean,
    step_toward: (navi: Object, s: State, tx: number, ty: number) -> boolean,
    dodge_vertical: (navi: Object, s: State) -> boolean,
    dodge_4dir: (navi: Object, s: State) -> boolean,
    clear_place_state: (s: State) -> (),
} = {
    cannon_aim = cannon_aim,
    panel_threatened = panel_threatened,
    front_threatened = front_threatened,
    enemy_ahead_in_row = enemy_ahead_in_row,
    step_toward = step_toward,
    dodge_vertical = dodge_vertical,
    dodge_4dir = dodge_4dir,
    clear_place_state = clear_place_state,
}

-- BR4J `0x08027F6C` (`Controller3DefaultAI`): 1-panel formation tracking & hazard avoidance.
local function run_default_ai(navi: Object, target: Object, distance: number, s: State)
    local aim_x, aim_y = cannon_aim(navi, target, math.max(1, distance))
    if navi.panel_x == aim_x and navi.panel_y == aim_y then
        if panel_threatened(navi, navi.panel_x, navi.panel_y) then
            if dodge_4dir(navi, s) then
                return
            end
        end
        if front_threatened(navi, navi.panel_x, navi.panel_y) then
            dodge_vertical(navi, s)
        end
        return
    end

    if not panel_threatened(navi, aim_x, aim_y) then
        if not front_threatened(navi, aim_x, aim_y) then
            if step_toward(navi, s, aim_x, aim_y) then
                return
            end
            if dodge_vertical(navi, s) then
                return
            end
        end
    else
        if front_threatened(navi, navi.panel_x, navi.panel_y) then
            if dodge_ud_back(navi, s) then
                return
            end
        end
    end

    if panel_threatened(navi, navi.panel_x, navi.panel_y) then
        dodge_4dir(navi, s)
    end
end

-- BR4J `0x08025908`: pick a weighted random walkable orthogonal neighbor for
-- Blind/Confused behaviour 7 (`0x080B8864`). Uses `gPanelTestWords` alone (no
-- lava, enemy-attack, or warning filtering).
local function weighted_random_adjacent(navi: Object): (number, number)
    if not navi:can_move() then
        return 0, 0
    end
    local dir = panels.enemy_direction(navi)
    local req, forbid = panels.step_condition(navi)
    local cx, cy = navi.panel_x, navi.panel_y
    local cand_x: { number } = {}
    local cand_y: { number } = {}
    for _, entry in IMPAIRED_STEP_WEIGHTS do
        local nx = cx + entry[1] * dir
        local ny = cy + entry[2]
        if field.valid(nx, ny) and field.check(nx, ny, req, forbid) then
            for _ = 1, entry[3] do
                cand_x[#cand_x + 1] = nx
                cand_y[#cand_y + 1] = ny
            end
        end
    end
    local n = #cand_x
    if n == 0 then
        return 0, 0
    end
    local pick = (battle.rng_positive() % n) + 1
    return cand_x[pick], cand_y[pick]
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

-- BR4J `0x080B8894` (Behaviour 7/8 sub-states 0, 4, 8, 12): Blind/Confused
-- random orthogonal wandering + 25% chance to fire buster (`0x080237BC`).
local function step_impaired_idle(side: number, navi: Object, s: State)
    if s.impaired_sub == 4 then
        s.impaired_sub = 0
        -- BR4J `0x080237BC`: restore live Rapid from `NaviStatsSource +6` (0 in native EXE4.5),
        -- then fire buster (`0x08023CE8` for MetalMan, `0x08023936` for others) and add gauge.
        battle.navi(side).rapid = rules.setup_of(side).buster_rapid
        local spec = skills.command(side, "buster")
        if skills.fire(navi, spec) then
            add_gauge(side, spec.gain)
        end
        return
    elseif s.impaired_sub == 8 or s.impaired_sub == 12 then
        if s.impaired_wait > 0 then
            s.impaired_wait -= 1
            if s.impaired_wait > 0 then
                return
            end
        end
        s.impaired_sub = if s.impaired_sub == 12 then 4 else 0
        return
    end

    -- Sub-state 0 (`0x080B88A4`): weighted orthogonal step, then 4/16 chance -> sub 12 (buster),
    -- 12/16 chance -> sub 8 (step again), pausing `1 + (rng & 7)` idle ticks.
    local tx, ty = weighted_random_adjacent(navi)
    if tx == 0 then
        return
    end
    local roll = bit32.band(bit32.rshift(battle.rng_positive(), 7), 0xF)
    s.impaired_sub = if roll < 4 then 12 else 8
    jump.start(navi, tx, ty, 0)
    s.impaired_wait = 1 + bit32.band(battle.rng_positive(), 7)
end

-- BR4J `0x080B8908` (`op-state +0xA == 8`): Blind/Confused chip use.
-- Moves once to a random own panel (`ChipUseFallbackCell` 0x0800FF70), pauses
-- `max(1, rng & 7)` idle ticks (`0x080B895E` `sub #1; bgt`), then fires the
-- confirmed head chip blindly without aiming or checking `real_op_direct`.
local function step_impaired_chip(side: number, navi: Object, s: State): "chip" | "nothing"
    if s.impaired_chip_phase == 1 then
        if navi:next_chip() == nil or not navi:chips_enabled() or navi:status("sliding") then
            s.impaired_chip_phase = 0
            s.impaired_wait = 0
            return "nothing"
        end
        local tx, ty = panels.random_own(navi)
        if tx ~= 0 then
            jump.start(navi, tx, ty, 0)
            local pause = bit32.band(battle.rng_positive(), 7)
            s.impaired_wait = math.max(1, pause)
            s.impaired_chip_phase = 4
        else
            s.impaired_chip_phase = 8
        end
        return "nothing"
    elseif s.impaired_chip_phase == 4 then
        if s.impaired_wait > 0 then
            s.impaired_wait -= 1
            if s.impaired_wait > 0 then
                return "nothing"
            end
        end
        s.impaired_chip_phase = 8
        return "nothing"
    end
    s.impaired_chip_phase = 0
    s.impaired_wait = 0
    local next_chip = navi:next_chip()
    if next_chip == nil then
        return "nothing"
    end
    -- `+0xA == 8` skips `DispatchChipUse`, so clamp any stale `sword_pick` left by a
    -- previous VarSwrd/NeoVari into the current chip's valid swings range (falling back
    -- to plain Sword `#swings - 1` rather than indexing past `spec.picks`).
    local ab = (next_chip :: any).auto_battle
    local swings: { string }? = if ab ~= nil and ab.class == "sword_swing" then ab.swings else nil
    if swings ~= nil and #swings > 0 and s.sword_pick >= #swings then
        s.sword_pick = #swings - 1
    end
    return fire_hand_chip(side, navi, s)
end

-- BR4J `0x08024FF4` (`GetController3BehaviourIndex`): maps current state to 0..=10.
local function behaviour_index(navi: Object, mode: Chip?, mark_ticks: number, pa_mode: boolean, stance: number): number
    if mode ~= nil then
        if mode == chips.cannonmode then return 3
        elseif mode == chips.ballmode then return 4
        elseif mode == chips.swordmode then return 5
        else return 6
        end
    end
    if mark_ticks > 0 then
        return 0
    end
    if navi:status("blind") or navi:status("confused") then
        return 7
    end
    if pa_mode then
        return 9
    end
    if stance == 1 then
        return 2
    elseif stance == 2 then
        return 10
    end
    return 1
end

-- Normal Controller-3 chip positioning and execution (`op-state +0xA == 4`, `0x080B8990`).
local function run_normal_chip_use(side: number, navi: Object, s: State, op: typeof(operation.of(0)), chip: Chip): "chip" | "nothing"
    if s.attack_phase == 16 then
        clear_place_state(s)
    end
    attack.clear_charge(navi)
    s.charge_armed = false
    if s.auto_charge_held then
        s.stance = 0
        s.auto_charge_held = false
        s.auto_charge_cooldown = 0
        s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ALL))
        s.attack_stuck = 0
    end
    operation.reset_marking_sub(op)
    s.attack_phase = 0
    s.sword_sub = 0
    if not navi:chips_enabled() then
        return "nothing"
    end
    s.normal_chip_active = true
    if s.place_chip ~= chip then
        s.place_busy = false
        s.place_ready = false
        s.place_chip = chip
        s.place_target = nil
        s.place_retries = 0
    end
    -- BR4J 0x080B89D6 branches straight to the hand read for bit 7.
    if (chip :: any).real_op_direct then
        return fire_hand_chip(side, navi, s)
    end
    s.distance = tactics_of(side, s)
    local ab = (chip :: any).auto_battle
    local target = enemy_target(side, s)
    if ab ~= nil and target ~= nil then
        -- BR4J `0x080B8A26` -> `0x080B8A3A`: after 5 failed positioning cycles, fire on the
        -- *next* idle tick (after any fallback wander move has finished), never on the same tick.
        if s.place_retries >= MAX_PLACE_RETRIES then
            return fire_hand_chip(side, navi, s)
        end
        if s.place_busy and s.place_target ~= nil and s.place_target ~= target then
            s.place_busy = false
            s.place_ready = false
            s.place_target = nil
            s.place_retries = 0
        end
        if not s.place_busy or s.place_target == nil then
            place.start(s :: any, chip, target)
        end
        if place.step(navi, s :: any) then
            return "nothing"
        end
        if s.place_ready then
            if navi:status("moving") then
                return "nothing"
            end
            return fire_hand_chip(side, navi, s)
        end
        s.place_retries += 1
        return "nothing"
    end
    -- Program Advance or chip without auto_battle metadata: step 1 panel toward enemy row, then fire.
    if target ~= nil and navi.panel_y ~= target.panel_y and s.place_retries < 2 then
        s.place_retries += 1
        if step_toward(navi, s, navi.panel_x, target.panel_y) then
            return "nothing"
        end
    end
    return fire_hand_chip(side, navi, s)
end

-- Idle controller hook (`hooks.controller`): drives the operator automatically.
function ai.controller(side: number, navi: Object, s: State, tick_pa: () -> ()): "nothing" | "chip" | "buster" | "moved"
    -- 0. BR4J `Controller3Idle` (0x080B87E0): `+0xA == 8` (Blind/Confused chip use)
    --    runs before the `+0xA == 0` behaviour dispatcher.
    if s.impaired_chip_phase ~= 0 then
        return step_impaired_chip(side, navi, s)
    end

    local chip = navi:next_chip()
    local op = operation.of(side)
    local mode = op.mode

    -- Continue already-started normal chip use (`+0xA == 4`, including the post-5th-retry
    -- force-fire tick where `place_busy` is already false) even if Blind/Confused or PA
    -- was triggered mid-sequence. ProtoMan State 16 never sets `normal_chip_active`.
    if s.normal_chip_active then
        if chip == nil then
            s.normal_chip_active = false
        else
            return run_normal_chip_use(side, navi, s, op, chip)
        end
    end

    -- 1. BR4J `0x080B8804`: resolve behaviour index (`0x08024FF4`) and reset sub-state,
    --    timers, and charge whenever behaviour changes (`0x080B880C`).
    local beh = behaviour_index(navi, mode, op.mark_ticks, s.pa_mode, s.stance)
    local has_override_chip = chip ~= nil and (beh == 0 or beh == 1 or beh == 2 or beh == 10 or (mode ~= nil and chip ~= mode))
    if not has_override_chip and beh ~= s.prev_behaviour then
        if s.attack_phase == 16 then
            clear_place_state(s)
        end
        s.prev_behaviour = beh
        s.attack_phase = 0
        s.sword_sub = 0
        s.impaired_sub = 0
        s.impaired_wait = 0
        s.ai_wait = 0
        if mode ~= chips.finalgun then
            attack.clear_charge(navi)
        end
    end

    -- 2. Operated modes (behaviours 3..=6: CannonMode, BallMode, SwordMode, FinalGun).
    if mode ~= nil then
        if chip == nil or chip == mode then
            local _, target = tactics_of(side, s)
            operated_mode.run(side, navi, target, mode, attack.clear_charge)
            return "nothing"
        end
        operation.cancel(op)
        return run_normal_chip_use(side, navi, s, op, chip)
    end

    -- 3. Marking (behaviour 0: BR4J `0x080B8570`).
    if beh == 0 then
        if chip ~= nil then
            return run_normal_chip_use(side, navi, s, op, chip)
        end
        attack.clear_charge(navi)
        marking.step(side, navi, op, operated_mode.command_pause)
        return "nothing"
    end

    -- 4. Blind / Confused (behaviour 7: BR4J `0x080B8864`).
    --    Preempts PA mode (9), R/L stances (2/10), and Default AI (1).
    if beh == 7 then
        if s.attack_phase ~= 16 then
            clear_place_state(s)
        end
        -- BR4J `0x080B8866`: if a confirmed hand chip is ready (`0x08024806`),
        -- enter `+0xA = 8` (`0x080B8908`), reset charge, and return for this tick.
        if chip ~= nil and navi:chips_enabled() and not navi:status("sliding") then
            s.impaired_chip_phase = 1
            s.impaired_sub = 0
            attack.clear_charge(navi)
            s.charge_armed = false
            if s.auto_charge_held then
                s.stance = 0
                s.auto_charge_held = false
                s.auto_charge_cooldown = 0
                s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ALL))
                s.attack_stuck = 0
            end
            return "nothing"
        end
        step_impaired_idle(side, navi, s)
        return "nothing"
    end

    -- 5. PA input mode (behaviour 9: BR4J `0x08028650`).
    if beh == 9 then
        tick_pa()
        return "nothing"
    end

    -- 6. BR4J `0x080280BA`: inside `Controller3AttackAI` (behaviour 2 or 10), check
    --    pending L/R cancel bits (`0x00030000`) before arming charge or dispatching chips.
    if (beh == 2 or beh == 10) and bit32.btest(s.pending_req, REQ_LR_CANCEL) then
        if s.attack_phase == 16 then
            clear_place_state(s)
        end
        s.stance = 0
        s.auto_charge_held = false
        s.auto_charge_cooldown = 0
        s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ALL))
        attack.clear_charge(navi)
        s.charge_armed = false
        s.attack_phase = 0
        s.sword_sub = 0
        s.attack_stuck = 0
        s.ai_wait = 0
        battle.play_sound_for(side, SOUND_CURSOR)
        return "nothing"
    end

    -- 7. Normal chip use (`+0xA == 4`, `Controller3ChipUse`) from behaviours 1, 2, 10.
    if chip ~= nil then
        return run_normal_chip_use(side, navi, s, op, chip)
    end

    -- Clear any stale chip placement state once hand is empty (unless ProtoMan State 16 owns it).
    if s.attack_phase ~= 16 then
        clear_place_state(s)
    end

    -- 8. Active R/L attack stance (behaviours 2 and 10: BR4J `0x080280A8` / `0x08028254`).
    local action = attack.binding(side, s.stance)
    if action ~= nil then
        local dist, enemy = tactics_of(side, s)
        attack.step(side, navi, dist, enemy, action, s, NAV)
        return "nothing"
    end

    -- Wait countdown between steps in neutral AI (`0x08028082`).
    if s.ai_wait > 0 then
        s.ai_wait -= 1
        if s.ai_wait == 0 then
            s.attack_phase = 0
        end
        return "nothing"
    end

    -- 9. Neutral Controller-3 movement (`0x08027F6C`): 1-panel formation & threat avoidance.
    s.attack_phase = 0
    s.sword_sub = 0
    local dist, enemy = tactics_of(side, s)
    if enemy ~= nil then
        run_default_ai(navi, enemy, dist, s)
    end
    return "nothing"
end

return ai
