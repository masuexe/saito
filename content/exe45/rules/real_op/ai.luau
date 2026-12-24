--!strict
-- EXE4.5 Real Operation Controller-3 navi AI.
--
-- Mirrors BR4J `Controller3Idle` (0x080B87A4), `Controller3DefaultAI` (0x08027F6C),
-- `Controller3ChipUse` (0x080B8990), `CannonAim` (0x08025528), and the 1-panel
-- orthogonal stepping helpers (0x080256A0..0x08025764). Delegates active L/R
-- attack stance (`0x080280A8` / `0x08028254`) to `./attack.luau`.

local warning = require("../../navis/warning")
local jump = require("../../navis/jump")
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

-- BR4J panel threat / body bitmasks (`0x080255E0`, `0x08025620`, `0x080271A0`).
local ENEMY_ATTACK: { [number]: number } = { [0] = 0x50000000, [1] = 0xA0000000 }
local ENEMY_THREAT: { [number]: number } = { [0] = 0x54000000, [1] = 0xA8000000 }
local ENEMY_BODY: { [number]: number } = { [0] = 0x04000000, [1] = 0x08000000 }
local PANEL_LAVA_FLAG = 0x1000
local ELEMENT_FIRE = 1

local OFFSETS_VERTICAL: { { number } } = { { 0, -1 }, { 0, 1 } }

-- BR4J `AIData + 0x44` Controller-3 request bits (shared with `real_op/init.luau`).
local REQ_LR_CANCEL = 0x0C -- REQ_CANCEL_R (0x04) | REQ_CANCEL_L (0x08)
local REQ_LR_ALL = 0x2F    -- 0x0003E000 (all L/R activate, cancel, and snap bits)
local SOUND_CURSOR = asset.sound("custom-cursor")

export type State = {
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

-- BR4J `0x08024FF4` (`GetController3BehaviourIndex`): maps current state to 0..=10.
local function behaviour_index(navi: Object, mode: Chip?, mark_ticks: number, stance: number): number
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
    if stance == 1 then
        return 2
    elseif stance == 2 then
        return 10
    end
    return 1
end

-- Idle controller hook (`hooks.controller`): drives the operator automatically.
function ai.controller(side: number, navi: Object, s: State): "nothing" | "chip" | "buster" | "moved"
    -- 1. Execute queued Battle Chips in hand (highest priority; preserves R/L stance per BR4J 0x08028100).
    local chip = navi:next_chip()
    local op = operation.of(side)
    local mode = op.mode
    if mode ~= nil then
        if chip == nil or chip == mode then
            local beh = behaviour_index(navi, mode, op.mark_ticks, s.stance)
            if beh ~= s.prev_behaviour then
                s.prev_behaviour = beh
                s.attack_phase = 0
                s.sword_sub = 0
                s.ai_wait = 0
                if mode ~= chips.finalgun then
                    attack.clear_charge(navi)
                end
            end
            local _, target = tactics_of(side, s)
            operated_mode.run(side, navi, target, mode, attack.clear_charge)
            return "nothing"
        end
        operation.cancel(op)
    end
    -- BR4J 0x080B880C: reset sub-state, wait timer, and charge when Controller-3 behaviour
    -- changes (when not actively running `Controller3ChipUse` for a hand chip).
    if chip == nil then
        local beh = behaviour_index(navi, op.mode, op.mark_ticks, s.stance)
        if beh ~= s.prev_behaviour then
            if s.attack_phase == 16 then
                clear_place_state(s)
            end
            s.prev_behaviour = beh
            s.attack_phase = 0
            s.sword_sub = 0
            s.ai_wait = 0
            attack.clear_charge(navi)
        end
    end
    -- BR4J 0x080280BA: inside `Controller3AttackAI` (behaviour 2 or 10), check
    -- pending L/R cancel bits (`0x00030000`) before arming charge or dispatching chips.
    if mode == nil and op.mark_ticks == 0 and s.stance ~= 0
        and not navi:status("blind") and not navi:status("confused")
        and bit32.btest(s.pending_req, REQ_LR_CANCEL)
    then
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
    if chip ~= nil then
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

    -- Clear any stale chip placement state once hand is empty (unless ProtoMan State 16 owns it).
    if s.attack_phase ~= 16 then
        clear_place_state(s)
    end

    -- 2. Marking (BR4J 0x08024FF4 behaviour 0): takes priority over PA mode and R/L stance.
    if op.mark_ticks > 0 then
        attack.clear_charge(navi)
        marking.step(side, navi, op, operated_mode.command_pause)
        return "nothing"
    end

    -- 3. Active R/L attack stance (`0x080280A8` / `0x08028254`).
    -- BR4J 0x08024FF4: Blind/Confused (behaviour 7) preempts L/R stances (behaviours 2 and 10).
    local status_impaired = navi:status("blind") or navi:status("confused")
    local action = if status_impaired then nil else attack.binding(side, s.stance)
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

    -- 4. Neutral Controller-3 movement (`0x08027F6C`): 1-panel formation & threat avoidance.
    s.attack_phase = 0
    s.sword_sub = 0
    local dist, enemy = tactics_of(side, s)
    if enemy ~= nil then
        run_default_ai(navi, enemy, dist, s)
    end
    return "nothing"
end

return ai
