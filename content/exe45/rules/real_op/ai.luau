--!strict
-- EXE4.5 Real Operation Controller-3 navi AI.
--
-- Mirrors BR4J `Controller3Idle` (0x080B87A4), `Controller3DefaultAI` (0x08027F6C),
-- `Controller3AttackAI` (0x080280A8 / 0x08028254), `Controller3ChipUse` (0x080B8990),
-- `CannonAim` (0x08025528), and the 1-panel orthogonal stepping helpers (0x080256A0..0x08025764).

local warning = require("../../navis/warning")
local jump = require("../../navis/jump")
local roster = require("../../navis/roster")
local skills = require("../../navis/skills")
local exelib_panels = require("@exelib/panels")
local panels = require("@exelib/auto_battle/panels")
local place = require("../auto_battle/place")

local chips = require("../../chips")
local operation = require("../operation")

local ai = {}

local GAUGE_MAX = 0x4000
-- Saito EXE4.5 per-side battle effect bits (`setup::effects::REAL_OP_AUTO_CHARGE_P1` / `_P2`).
local REAL_OP_AUTO_CHARGE_P1 = 0x0000_0040
local REAL_OP_AUTO_CHARGE_P2 = 0x0000_0020
-- Non-attack / dimming commands that must always drop stance after firing even
-- when Auto Charge is enabled.
local AUTO_CHARGE_EXCLUDED: { [string]: boolean } = {
    guard = true,
    barrier = true,
    shadow = true,
    suction = true,
    fan = true,
    polter = true,
}

-- BR4J `0x080B8A26`: after 5 failed chip positioning cycles, force-fire on the next idle tick.
local MAX_PLACE_RETRIES = 5

-- BR4J panel threat / body bitmasks (`0x080255E0`, `0x08025620`, `0x080271A0`).
local ENEMY_ATTACK: { [number]: number } = { [0] = 0x50000000, [1] = 0xA0000000 }
local ENEMY_THREAT: { [number]: number } = { [0] = 0x54000000, [1] = 0xA8000000 }
local ENEMY_BODY: { [number]: number } = { [0] = 0x04000000, [1] = 0x08000000 }
local PANEL_LAVA_FLAG = 0x1000
local ELEMENT_FIRE = 1

-- BR4J `0x0802851C`: R-attack burst/pause transition table (indexed by prev_mode * 2 + (rng % 4)).
-- Values 0..2 trigger an attack after 1 tick; value 3 pauses 8 ticks.
local ATTACK_BURST_TABLE: { number } = { 1, 2, 3, 0, 2, 3, 0, 1, 3, 0, 1, 2 }

local OFFSETS_VERTICAL: { { number } } = { { 0, -1 }, { 0, 1 } }

export type State = {
    stance: number,
    ai_wait: number,
    attack_stuck: number,
    burst_mode: number,
    attack_pending: boolean,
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

local function add_gauge(side: number, delta: number)
    local g = battle.side_gauge(side) + delta
    if g < 0 then
        g = 0
    elseif g > GAUGE_MAX then
        g = GAUGE_MAX
    end
    battle.set_side_gauge(side, g)
end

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

local function fire_hand_chip(side: number, navi: Object, s: State): "chip" | "nothing"
    clear_place_state(s)
    -- Never clobber an active Move (`EngineAction::Move`) or `f1::MOVING` and panel reservations leak.
    if navi:status("moving") then
        return "nothing"
    end
    navi:set_request("chip", true)
    if navi:use_chip() then
        return "chip"
    end
    battle.advance_hand(side)
    return "nothing"
end

-- BR4J `0x0800CF28` + `0x08025AAC` + `0x08025750`: walkable panel condition that also
-- forbids incoming enemy attacks and (unless Fire or FloatShoes) Lava panels.
local function safe_step_condition(navi: Object): (number, number)
    local req, forbid = panels.step_condition(navi)
    local side = bit32.band(navi.alliance, 1)
    forbid = bit32.bor(forbid, ENEMY_ATTACK[side])
    if not navi:status("float_shoe") and navi.element ~= ELEMENT_FIRE then
        forbid = bit32.bor(forbid, PANEL_LAVA_FLAG)
    end
    return req, forbid
end

-- BR4J `0x080255E8`: panel has an enemy attack, enemy body, or enemy warning.
-- Does not test floor hazards (poison/lava); only `safe_step_condition` (`0x08025AAC`) excludes lava when stepping.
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
    -- BR4J `0x080241D8` + `0x08028082` (`sub #1; bge` counts down `wait + 1` idle ticks: 1..=8).
    s.ai_wait = 1 + bit32.band(battle.rng_positive(), 7)
    return true
end

-- BR4J `0x08025764`: step 1 orthogonal panel toward `(tx, ty)` onto a safe walkable cell.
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
    local req, forbid = safe_step_condition(navi)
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
    local req, forbid = safe_step_condition(navi)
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

-- BR4J `0x080284D6`: pick next R-attack burst/pause step from `0x0802851C`.
local function schedule_attack(s: State, ready: boolean)
    if not ready then
        return
    end
    local idx = s.burst_mode * 2 + (battle.rng_positive() % 4) + 1
    local next_mode = ATTACK_BURST_TABLE[idx] or 0
    s.burst_mode = next_mode
    if next_mode < 3 then
        s.ai_wait = 1
        s.attack_pending = true
    else
        s.ai_wait = 8
        s.attack_pending = false
    end
end

local function binding(side: number, stance: number): string?
    if stance == 0 then return nil end
    local setup = rules.setup_of(side)
    return if stance == 1 then setup.action_r else setup.action_l
end

local function clear_charge(navi: Object)
    navi.charge_counter, navi.charge_source, navi.charge_level = 0, 0, 0
end

-- 080280D0: both shoulder buttons charge source 2, using the bound
-- command's delay. Share the actor counter with its glow and hit resets.
-- 08027EBE: FinalGun temporarily owns the same source for 120 ticks.
function ai.tick_charge(side: number, stance: number)
    local navi = battle.player(side)
    if navi == nil then return end
    local op = operation.of(side)
    local action = binding(side, stance)
    local current = navi:navi_action()
    local active = current == "idle" or current == "move" or current == jump.wood or current == jump.knight
    local ticks, delay = 0, 0
    if active and op.mode == chips.finalgun then
        delay = operation.GUN_CHARGE
        ticks = delay - op.gun_ticks
    elseif active and op.mode == nil and op.mark_ticks == 0 and action ~= nil and navi:next_chip() == nil then
        delay = skills.command(side, action).ticks
        ticks = math.min(delay, navi.charge_counter + 1)
    end
    if delay == 0 or navi:status("dead") then
        clear_charge(navi)
        return
    end
    -- 0800C57A: the first nine ticks have no glow. Engine level 2 is
    -- BR4J level 3 (full), selecting animation 2 of effect 5.
    navi.charge_counter = ticks
    navi.charge_source = 2
    navi.charge_level = if ticks >= delay then 2 elseif ticks >= 10 then 1 else 0
end

function ai.cancel_stance_charge(side: number)
    local navi = battle.player(side)
    if navi ~= nil and operation.of(side).mode ~= chips.finalgun then
        clear_charge(navi)
    end
end

local function fire(side: number, navi: Object, s: State, action: string)
    local spec = skills.command(side, action)
    if navi.charge_counter < spec.ticks then
        return
    end
    if skills.fire(navi, spec) then
        add_gauge(side, spec.gain)
    end
    clear_charge(navi)
    -- 080283D4: command return r0 clears both buttons via 080284BC.
    -- Only the busters and Guts Machine Gun return zero. Under Saito's optional
    -- EXE4.5 Auto Charge rule, attack charge commands also keep stance active
    -- for the enabled side(s).
    local auto_charge_bit = if side == 0 then REAL_OP_AUTO_CHARGE_P1 else REAL_OP_AUTO_CHARGE_P2
    local keep_stance = spec.move == "buster"
        or spec.move == "machine"
        or (bit32.btest(battle.effects(), auto_charge_bit) and not AUTO_CHARGE_EXCLUDED[spec.move])
    if not keep_stance then
        s.stance = 0
    end
end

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
                s.attack_stuck = 0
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

-- BR4J `0x08028254` (`Controller3AttackAI`, R-attack stance): 1-panel alignment, dodging, and firing.
local function run_attack_ai(navi: Object, target: Object, distance: number, s: State, ready: boolean)
    -- 080282AA skips CannonAim until 08028528 reports full charge.
    -- The hazard check at 08028350 still runs while waiting.
    if not ready then
        if front_threatened(navi, navi.panel_x, navi.panel_y) then
            dodge_4dir(navi, s)
        end
        return
    end
    local aim_x, aim_y = cannon_aim(navi, target, math.max(1, distance))
    if navi.panel_x == aim_x and navi.panel_y == aim_y then
        if panel_threatened(navi, navi.panel_x, navi.panel_y) then
            if dodge_4dir(navi, s) then
                return
            end
        end
        if front_threatened(navi, navi.panel_x, navi.panel_y) then
            if dodge_vertical(navi, s) then
                return
            end
        else
            schedule_attack(s, ready)
            return
        end
    elseif not panel_threatened(navi, aim_x, aim_y) then
        if not front_threatened(navi, aim_x, aim_y) then
            if step_toward(navi, s, aim_x, aim_y) then
                s.attack_stuck = 0
                return
            end
            s.attack_stuck += 1
            if s.attack_stuck > 5 then
                s.attack_stuck = 0
                schedule_attack(s, ready)
                return
            end
            if dodge_vertical(navi, s) then
                return
            end
        end
    else
        if front_threatened(navi, navi.panel_x, navi.panel_y) then
            if dodge_4dir(navi, s) then
                return
            end
        end
    end

    if enemy_ahead_in_row(navi) then
        schedule_attack(s, ready)
    end
end

-- BR4J 0x08024B94 (`GetCommandPause` 0x08024B78): per-navi base recovery lag
-- indexed by NaviStats +0x23 (0..=22), added to `(rng_positive() & 7)`.
local COMMAND_PAUSE: { number } = {
    12, 5, 30, 10, 5, 15, 20, 3, 20, 30, 30, 10, 40, 40, 40, 4, 8, 30, 16, 4, 16, 16, 8,
}

local function command_pause(navi: Object): number
    local id = battle.navi(navi.alliance).navi.id
    local row = roster[id]
    local base = if row then COMMAND_PAUSE[row.index + 1] or 12 else 12
    return base + bit32.band(battle.rng_positive(), 7)
end

-- BR4J 0x08024BAC + 0x08024B78: direct move used by operated modes with
-- per-navi command pause as movement end lag. Always consumes `command_pause`
-- when called (matching BR4J calling 0x08024B78 before 0x08024BAC).
local function mode_move(navi: Object, tx: number, ty: number)
    local lag = command_pause(navi)
    if tx ~= 0 and navi:can_move() then
        jump.start(navi, tx, ty, lag)
    end
end

-- BR4J 0x08027C86: pick a random walkable panel in `row` meeting `step_condition`.
-- Draws RNG unconditionally whenever `n > 0` (matching 0x08027C94).
local function random_walkable_in_row(navi: Object, row: number): (number, number)
    local req, forbid = panels.step_condition(navi)
    local found: { number } = {}
    for x = 1, 6 do
        if field.check(x, row, req, forbid) then
            found[#found + 1] = x
        end
    end
    local n = #found
    if n == 0 then
        return 0, 0
    end
    local pick = (battle.rng_positive() % n) + 1
    return found[pick], row
end

local function fire_mode_weapon(navi: Object, weapon: Chip, damage: number?, hit_param: number?)
    navi:load_chip_attack(weapon)
    if damage ~= nil then
        navi.attack_damage = damage
    end
    if hit_param ~= nil then
        navi.hit_param = hit_param
    end
    navi:start_chip_attack(weapon, 2)
end

-- BR4J 0x08027BBC..0x08027F50. These actions use a fresh attack
-- block and leave the confirmed hand and its queued bonuses alone.
-- None of the four modes gate on `s.ai_wait`; movement pacing uses
-- `GetCommandPause` passed as `StartController3Move` end lag.
local function run_mode(side: number, navi: Object, s: State, mode: Chip)
    local op = operation.of(side)
    if mode == chips.finalgun then
        if op.gun_ticks == 0 then
            operation.cancel(op)
            clear_charge(navi)
            navi:load_chip_attack(chips.finalgunshot)
            navi:start_chip_attack(chips.finalgunshot, 2)
            return
        end
        -- BR4J 0x08027EF8: draw `GetCommandPause` first, try 1 panel backward
        -- using `gPanelTestWords` (`step_condition`), else random vertical neighbor
        -- excluding `ENEMY_ATTACK[side]` (`0x08027F5C`), moving with `lag`.
        local req, forbid = panels.step_condition(navi)
        local lag = command_pause(navi)
        local back_x = navi.panel_x - panels.enemy_direction(navi)
        if field.valid(back_x, navi.panel_y) and field.check(back_x, navi.panel_y, req, forbid) then
            if navi:can_move() then
                jump.start(navi, back_x, navi.panel_y, lag)
            end
            return
        end
        local side_idx = bit32.band(navi.alliance, 1)
        local v_forbid = bit32.bor(forbid, ENEMY_ATTACK[side_idx])
        local cand_y: { number } = {}
        for _, d in OFFSETS_VERTICAL do
            local ny = navi.panel_y + d[2]
            if field.valid(navi.panel_x, ny) and field.check(navi.panel_x, ny, req, v_forbid) then
                cand_y[#cand_y + 1] = ny
            end
        end
        if #cand_y > 0 and navi:can_move() then
            local pick = (battle.rng_positive() % #cand_y) + 1
            jump.start(navi, navi.panel_x, cand_y[pick], lag)
        end
        return
    end
    local _, target = tactics_of(side, s)
    if target == nil then
        return
    end

    if mode == chips.cannonmode then
        -- BR4J 0x08027BBC: state 0 aligns to target row (direct move, mode_sub = 4)
        -- or fires Cannon if already aligned / no walkable panel exists; state 4 fires Cannon.
        if op.mode_sub == 4 then
            op.mode_sub = 0
            fire_mode_weapon(navi, chips.cannon, nil, nil)
            return
        end
        if target.panel_y == navi.panel_y then
            fire_mode_weapon(navi, chips.cannon, nil, nil)
            return
        end
        local tx, ty = random_walkable_in_row(navi, target.panel_y)
        if tx == 0 then
            tx, ty = panels.random_own(navi)
        end
        if tx == 0 then
            fire_mode_weapon(navi, chips.cannon, nil, nil)
        else
            op.mode_sub = 4
            mode_move(navi, tx, ty)
        end
    elseif mode == chips.ballmode then
        -- BR4J 0x08027CAC: state 0 fires CannonBall when 3 panels behind target in same row;
        -- else moves directly to (target.x - 3*dir, target.y) if walkable (staying in state 0),
        -- or falls back to a random own panel with mode_sub = 4; state 4 fires CannonBall.
        if op.mode_sub == 4 then
            op.mode_sub = 0
            fire_mode_weapon(navi, chips.ball, 100, 30)
            return
        end
        local dir = panels.enemy_direction(navi)
        if navi.panel_x + 3 * dir == target.panel_x and navi.panel_y == target.panel_y then
            fire_mode_weapon(navi, chips.ball, 100, 30)
            return
        end
        local req, forbid = panels.step_condition(navi)
        local want_x, want_y = target.panel_x - 3 * dir, target.panel_y
        if field.valid(want_x, want_y) and field.check(want_x, want_y, req, forbid) then
            mode_move(navi, want_x, want_y)
            return
        end
        op.mode_sub = 4
        local rx, ry = panels.random_own(navi)
        if rx ~= 0 then
            mode_move(navi, rx, ry)
        end
    else
        -- BR4J 0x08027DA8 (SwordMode): state 0 fires LongSwrd (hit_param 20) when on the
        -- front-most own panel in target's row; else moves directly to the front-most walkable
        -- panel in target's row (`closest_in_row`) or fallback own panel with mode_sub = 4;
        -- state 4 fires LongSwrd (hit_param 30).
        if op.mode_sub == 4 then
            op.mode_sub = 0
            fire_mode_weapon(navi, chips.longswrd, nil, 30)
            return
        end
        local dir = panels.enemy_direction(navi)
        local ahead = field.panel(navi.panel_x + dir, navi.panel_y)
        local at_front = ahead == nil or ahead.alliance ~= navi.alliance
        if navi.panel_y == target.panel_y and at_front then
            fire_mode_weapon(navi, chips.longswrd, nil, 20)
            return
        end
        local req, forbid = panels.step_condition(navi)
        local tx = exelib_panels.closest_in_row(navi.alliance, target.panel_y, req, forbid)
        local ty = target.panel_y
        if tx == 0 then
            tx, ty = panels.random_own(navi)
        end
        if tx == 0 then
            fire_mode_weapon(navi, chips.longswrd, nil, 20)
        else
            op.mode_sub = 4
            mode_move(navi, tx, ty)
        end
    end
end

-- BR4J 0x0800AB1C: count panels in column `col` owned by `side`.
local function column_owned_count(col: number, side: number): number
    local n = 0
    for y = 1, 3 do
        local p = field.panel(col, y)
        if p ~= nil and p.alliance == side then
            n += 1
        end
    end
    return n
end

-- BR4J 0x080B85A8..0x080B8676 (`MarkingIdle`):
-- - State 0 (`0x080B85A8`): advance forward if the full next column is owned and
--   the panel ahead passes `gPanelTestWords` (`step_condition`); else if aligned
--   with the opposing navi's row, invoke `OperatedCommand([op-state + 0x7])`,
--   which in Real Operation (flag `0x1E30` clear, `+0x7 == 0`) dispatches to
--   `gCommandRoutinesKind0` = `gCommandNothing` (no attack/shot); else step 1
--   panel vertically toward the opponent's row, or enter state 4 if blocked.
-- - State 4 (`0x080B8626`): pick a random walkable vertical neighbor via
--   `step_condition` (or stay on current panel), start move with lag 0, enter state 8.
-- - State 8 (`0x080B8658`): pause `GetCommandPause(navi) + 1` ticks, then return to state 0.
local function mark(side: number, navi: Object, op: operation.State)
    if op.mark_sub == 8 then
        if not op.mark_wait_init then
            op.mark_wait = command_pause(navi)
            op.mark_wait_init = true
        end
        op.mark_wait -= 1
        if op.mark_wait < 0 then
            op.mark_sub = 0
            op.mark_wait_init = false
        end
        return
    end

    local req, forbid = panels.step_condition(navi)

    if op.mark_sub == 4 then
        local cand_y: { number } = {}
        for _, d in OFFSETS_VERTICAL do
            local ny = navi.panel_y + d[2]
            if field.valid(navi.panel_x, ny) and field.check(navi.panel_x, ny, req, forbid) then
                cand_y[#cand_y + 1] = ny
            end
        end
        local ty = navi.panel_y
        if #cand_y > 0 then
            ty = cand_y[(battle.rng_positive() % #cand_y) + 1]
        end
        op.mark_sub = 8
        op.mark_wait_init = false
        if navi:can_move() then
            jump.start(navi, navi.panel_x, ty, 0)
        end
        return
    end

    local next_x = navi.panel_x + panels.enemy_direction(navi)
    if column_owned_count(next_x, navi.alliance) >= 3
        and field.valid(next_x, navi.panel_y)
        and field.check(next_x, navi.panel_y, req, forbid)
    then
        op.mark_sub = 8
        op.mark_wait_init = false
        if navi:can_move() then
            jump.start(navi, next_x, navi.panel_y, 0)
        end
        return
    end

    local enemy = battle.player(1 - side)
    if enemy == nil then
        return
    end
    if navi.panel_y == enemy.panel_y then
        -- BR4J 0x080B85E8: OperatedCommand(0) -> gCommandNothing (no shot, 0 gauge).
        return
    end
    local dy = if enemy.panel_y > navi.panel_y then 1 else -1
    local ny = navi.panel_y + dy
    if field.valid(navi.panel_x, ny) and field.check(navi.panel_x, ny, req, forbid) then
        op.mark_sub = 8
        op.mark_wait_init = false
        if navi:can_move() then
            jump.start(navi, navi.panel_x, ny, 0)
        end
    else
        op.mark_sub = 4
    end
end

-- Idle controller hook (`hooks.controller`): drives the operator automatically.
function ai.controller(side: number, navi: Object, s: State): "nothing" | "chip" | "buster" | "moved"
    -- 1. Execute queued Battle Chips in hand (highest priority; preserves R stance per BR4J 0x08028100).
    local chip = navi:next_chip()
    local op = operation.of(side)
    local mode = op.mode
    if mode ~= nil then
        if chip == nil or chip == mode then
            run_mode(side, navi, s, mode)
            return "nothing"
        end
        operation.cancel(op)
    end
    if chip ~= nil then
        clear_charge(navi)
        operation.reset_marking_sub(op)
        s.attack_pending = false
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

    -- Clear any stale chip placement state once hand is empty.
    clear_place_state(s)

    -- 2. Marking (BR4J 0x08024FF4 behaviour 0): takes priority over PA mode and R/L stance.
    if op.mark_ticks > 0 then
        clear_charge(navi)
        mark(side, navi, op)
        return "nothing"
    end

    -- Stance identifies the active button for the HUD, independent of its binding.
    local action = binding(side, s.stance)
    if action ~= nil then
        local spec = skills.command(side, action)
        -- 08028140: only guard and the two winds use 080284A8.
        -- Barrier, invisibility and Poltergeist use the normal charge AI.
        if spec.move == "guard" or spec.move == "suction" or spec.move == "fan" then
            if navi.charge_counter >= spec.ticks then
                fire(side, navi, s, action)
                s.attack_pending = false
                s.attack_stuck = 0
                return "nothing"
            end
        end
    end

    -- Wait countdown between steps / attack bursts (`0x08028082` / `0x080283AE`).
    if s.ai_wait > 0 then
        s.ai_wait -= 1
        return "nothing"
    end

    -- 3. Attack stance (`0x08028254`): execute queued burst shot or step 1 panel & aim.
    if action ~= nil then
        if s.attack_pending then
            s.attack_pending = false
            s.attack_stuck = 0
            fire(side, navi, s, action)
            return "nothing"
        end
        local dist, enemy = tactics_of(side, s)
        if enemy ~= nil then
            local spec = skills.command(side, action)
            local move = spec.move
            if move == "sword" or move == "aqua" then
                dist = 2
            elseif move == "spin" or move == "fist" or move == "hammer" then
                dist = 1
            elseif move == "dice" or move == "ice" or move == "ball" then
                dist = 3
            end
            run_attack_ai(navi, enemy, dist, s, navi.charge_counter >= spec.ticks)
        end
        return "nothing"
    end

    -- 4. Neutral Controller-3 movement (`0x08027F6C`): 1-panel formation & threat avoidance.
    s.attack_pending = false
    local dist, enemy = tactics_of(side, s)
    if enemy ~= nil then
        run_default_ai(navi, enemy, dist, s)
    end
    return "nothing"
end

return ai
