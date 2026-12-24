--!strict
-- BR4J `Controller3AttackAI` (0x080280A8 / 0x08028254): charge ticking, firing,
-- 5-state attack dispatcher (0=aim, 4=wait, 8=fire, 12=0x8000 CannonAim snap,
-- 16=ProtoMan Sword DispatchChipUse positioning), and Saito Auto Charge support.

local chips = require("../../chips")
local jump = require("../../navis/jump")
local skills = require("../../navis/skills")
local panels = require("@exelib/auto_battle/panels")
local place = require("../auto_battle/place")
local operation = require("../operation")

local attack = {}

local GAUGE_MAX = 0x4000
-- Saito EXE4.5 per-side battle effect bits (`setup::effects::REAL_OP_AUTO_CHARGE_P1` / `_P2`).
local REAL_OP_AUTO_CHARGE_P1 = 0x0000_0040
local REAL_OP_AUTO_CHARGE_P2 = 0x0000_0020
-- Post-attack Idle/Move cooldown before Auto Charge re-arms the next charge
-- (30 ticks ≈ 0.50 s at 59.7275 Hz), keeping manual re-pressing faster.
local AUTO_CHARGE_REARM_TICKS = 30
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

-- BR4J `0x0802847A`: after 5 failed State 16 positioning cycles, force LongSwrd.
local MAX_PLACE_RETRIES = 5

-- BR4J `0x0802851C`: burst/pause transition table (indexed by prev_mode * 2 + (rng % 4)).
-- Values 0..2 transition directly to State 8 (fire on next idle tick); value 3 pauses 9 ticks.
local ATTACK_BURST_TABLE: { number } = { 1, 2, 3, 0, 2, 3, 0, 1, 3, 0, 1, 2 }

-- BR4J `AIData + 0x44` Controller-3 request bits (shared with `real_op/init.luau`).
local REQ_SNAP_AIM = 0x20 -- 0x00008000 (initial CannonAim snap on R/L activation)
local REQ_LR_ALL = 0x2F   -- 0x0003E000 (all L/R activate, cancel, and snap bits)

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

export type Nav = {
    cannon_aim: (navi: Object, target: Object, distance: number) -> (number, number),
    panel_threatened: (navi: Object, x: number, y: number) -> boolean,
    front_threatened: (navi: Object, x: number, y: number) -> boolean,
    enemy_ahead_in_row: (navi: Object) -> boolean,
    step_toward: (navi: Object, s: State, tx: number, ty: number) -> boolean,
    dodge_vertical: (navi: Object, s: State) -> boolean,
    dodge_4dir: (navi: Object, s: State) -> boolean,
    clear_place_state: (s: State) -> (),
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

function attack.binding(side: number, stance: number): string?
    if stance == 0 then
        return nil
    end
    local setup = rules.setup_of(side)
    return if stance == 1 then setup.action_r else setup.action_l
end

function attack.clear_charge(navi: Object)
    navi.charge_counter, navi.charge_source, navi.charge_level = 0, 0, 0
end

-- 080280D0: both shoulder buttons charge source 2, using the bound
-- command's delay, gated on `AIData + 0x44 & 0x80` (`charge_armed`).
-- 08027EBE: FinalGun temporarily owns the same source for 120 ticks.
function attack.tick_charge(side: number, s: State)
    local navi = battle.player(side)
    if navi == nil then
        return
    end
    local op = operation.of(side)
    local action = attack.binding(side, s.stance)
    local current = navi:navi_action()
    local active = current == "idle" or current == "move" or current == jump.wood or current == jump.knight
    -- Tick down the post-attack Auto Charge re-arm gap only after returning from the attack
    -- (never during attack frames, chips, modes, marking, or Blind/Confused).
    if s.auto_charge_cooldown > 0 then
        local auto_charge_bit = if side == 0 then REAL_OP_AUTO_CHARGE_P1 else REAL_OP_AUTO_CHARGE_P2
        if s.auto_charge_held and not bit32.btest(battle.effects(), auto_charge_bit) then
            s.stance = 0
            s.auto_charge_held = false
            s.auto_charge_cooldown = 0
            s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ALL))
            attack.clear_charge(navi)
            return
        end
        if active
            and op.mode == nil
            and op.mark_ticks == 0
            and action ~= nil
            and navi:next_chip() == nil
            and not navi:status("blind")
            and not navi:status("confused")
            and not navi:status("dead")
        then
            s.auto_charge_cooldown -= 1
        end
    end
    local ticks, delay = 0, 0
    if active and op.mode == chips.finalgun then
        delay = operation.GUN_CHARGE
        ticks = delay - op.gun_ticks
    elseif active and s.auto_charge_cooldown == 0 and op.mode == nil and op.mark_ticks == 0 and action ~= nil and navi:next_chip() == nil then
        if s.charge_armed then
            delay = skills.command(side, action).ticks
            ticks = math.min(delay, navi.charge_counter + 1)
        elseif navi.charge_counter > 0 then
            -- BR4J 0x0800C638 (`TickController3Charge`): when `0x80` is momentarily clear
            -- (e.g. `0x080280AA` target-change yield), pause without wiping accumulated charge.
            delay = skills.command(side, action).ticks
            ticks = math.min(delay, navi.charge_counter)
        end
    end
    if delay == 0 or navi:status("dead") then
        attack.clear_charge(navi)
        return
    end
    -- 0800C57A: the first nine ticks have no glow. Engine level 2 is
    -- BR4J level 3 (full), selecting animation 2 of effect 5.
    navi.charge_counter = ticks
    navi.charge_source = 2
    navi.charge_level = if ticks >= delay then 2 elseif ticks >= 10 then 1 else 0
end

function attack.cancel_stance_charge(side: number)
    local navi = battle.player(side)
    if navi ~= nil and operation.of(side).mode ~= chips.finalgun then
        attack.clear_charge(navi)
    end
end

-- BR4J `0x080284D6`: pick next R/L burst/pause step from `0x0802851C`.
-- Modes 0..2 transition directly to phase 8 (fire on next idle tick); mode 3 pauses
-- 9 idle ticks (`strh #8, [+0x32]` + `sub #1; bge`) in phase 4.
local function schedule_attack(s: State, ready: boolean)
    if not ready then
        return
    end
    local idx = s.burst_mode * 2 + (battle.rng_positive() % 4) + 1
    local next_mode = ATTACK_BURST_TABLE[idx] or 0
    s.burst_mode = next_mode
    if next_mode < 3 then
        s.ai_wait = 0
        s.attack_phase = 8
    else
        s.ai_wait = 9
        s.attack_phase = 4
    end
end

local function fire(side: number, navi: Object, s: State, action: string, committed: boolean)
    local spec = skills.command(side, action)
    if not committed and navi.charge_counter < spec.ticks then
        return
    end
    -- BR4J `0x080237F4` (`RunController3Attack`): sets live Rapid (`NaviStats +6`) to 4
    -- before executing any L/R command (unlike Blind/Confused buster `0x080237BC`, which
    -- restores Rapid from `NaviStatsSource +6`).
    battle.navi(side).rapid = 4
    if skills.fire(navi, spec) then
        add_gauge(side, spec.gain)
    end
    attack.clear_charge(navi)
    s.charge_armed = false
    -- 080283D4: command return r0 clears both buttons via 080284BC.
    -- Only the busters and Guts Machine Gun return zero. Under Saito's optional
    -- EXE4.5 Auto Charge rule, attack charge commands also keep stance active
    -- for the enabled side(s), waiting `AUTO_CHARGE_REARM_TICKS` after the attack
    -- ends before re-arming `charge_armed` on Idle.
    local auto_charge_bit = if side == 0 then REAL_OP_AUTO_CHARGE_P1 else REAL_OP_AUTO_CHARGE_P2
    local native_keep = spec.move == "buster" or spec.move == "machine"
    local auto_keep = not native_keep
        and bit32.btest(battle.effects(), auto_charge_bit)
        and not AUTO_CHARGE_EXCLUDED[spec.move]
    if native_keep then
        s.auto_charge_held = false
        s.auto_charge_cooldown = 0
    elseif auto_keep then
        s.auto_charge_held = true
        s.auto_charge_cooldown = AUTO_CHARGE_REARM_TICKS
    else
        s.stance = 0
        s.auto_charge_held = false
        s.auto_charge_cooldown = 0
        s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_LR_ALL))
    end
end

-- BR4J `0x08028280` (`Controller3AttackAI` state 0): initial `0x8000` CannonAim snap,
-- 1-panel formation alignment, dodging, and burst scheduling.
local function run_attack_state0(navi: Object, target: Object, distance: number, s: State, ready: boolean, nav: Nav)
    -- BR4J 0x08028286..0x080282A8: first idle tick after pressing R or L snaps once
    -- to `CannonAim` via state 0x0C (`attack_phase = 12`) if not already standing there.
    if bit32.btest(s.pending_req, REQ_SNAP_AIM) then
        s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_SNAP_AIM))
        local aim_x, aim_y = nav.cannon_aim(navi, target, math.max(1, distance))
        if aim_x ~= navi.panel_x or aim_y ~= navi.panel_y then
            s.attack_phase = 12
            return
        end
    end
    -- 080282AA skips CannonAim until 08028528 reports full charge.
    -- The hazard check at 08028350 still runs while waiting.
    if not ready then
        if nav.front_threatened(navi, navi.panel_x, navi.panel_y) then
            nav.dodge_4dir(navi, s)
        end
        return
    end
    local aim_x, aim_y = nav.cannon_aim(navi, target, math.max(1, distance))
    if navi.panel_x == aim_x and navi.panel_y == aim_y then
        if nav.panel_threatened(navi, navi.panel_x, navi.panel_y) then
            if nav.dodge_4dir(navi, s) then
                return
            end
        end
        if nav.front_threatened(navi, navi.panel_x, navi.panel_y) then
            if nav.dodge_vertical(navi, s) then
                return
            end
        else
            schedule_attack(s, ready)
            return
        end
    elseif not nav.panel_threatened(navi, aim_x, aim_y) then
        if not nav.front_threatened(navi, aim_x, aim_y) then
            -- BR4J 0x08028320: successful `StepTowardPanel` never resets `op-state +0x4F`
            -- (`attack_stuck`); only overflow (> 5) or firing resets it.
            if nav.step_toward(navi, s, aim_x, aim_y) then
                return
            end
            s.attack_stuck += 1
            if s.attack_stuck > 5 then
                s.attack_stuck = 0
                schedule_attack(s, ready)
                return
            end
            if nav.dodge_vertical(navi, s) then
                return
            end
        end
    else
        if nav.front_threatened(navi, navi.panel_x, navi.panel_y) then
            if nav.dodge_4dir(navi, s) then
                return
            end
        end
    end

    if nav.enemy_ahead_in_row(navi) then
        schedule_attack(s, ready)
    end
end

-- BR4J `0x080280A8` + `0x08028254`: active R/L attack stance controller.
function attack.step(side: number, navi: Object, dist: number, enemy: Object?, action: string, s: State, nav: Nav)
    -- BR4J 0x080280AA: if the tactics target changed since the previous idle tick,
    -- clear the initial snap bit (`0x8000`) and yield one idle tick (preserving charge).
    if s.prev_target ~= nil and enemy ~= s.prev_target then
        s.pending_req = bit32.band(s.pending_req, bit32.bnot(REQ_SNAP_AIM))
        return
    end
    local spec = skills.command(side, action)
    -- BR4J 0x080280D0..0x080280F4: arm source-2 charge (`AIData + 0x44 |= 0x80`)
    -- while in attack stance (behaviour 2 or 10) for slots with nonzero charge ticks,
    -- once any post-attack Auto Charge re-arm cooldown has elapsed.
    if spec.ticks > 0 and s.auto_charge_cooldown == 0 then
        s.charge_armed = true
    end
    -- 08028140: only guard and the two winds use 080284A8 (immediate fire + clear stance).
    -- Barrier, invisibility, Poltergeist, and all other commands use 08028254.
    if spec.move == "guard" or spec.move == "suction" or spec.move == "fan" then
        if navi.charge_counter >= spec.ticks then
            fire(side, navi, s, action, false)
            s.attack_phase = 0
            s.sword_sub = 0
            s.attack_stuck = 0
            return
        end
    end

    -- 5-state dispatcher (`0x0802826C`):
    --   0 = aim/move/charge, 4 = wait, 8 = fire, 12 = 0x8000 CannonAim snap,
    --   16 = ProtoMan Sword `DispatchChipUse` positioning (`0x0802842C`).
    if s.attack_phase == 4 then
        if s.ai_wait > 0 then
            s.ai_wait -= 1
            if s.ai_wait == 0 then
                s.attack_phase = 0
            end
            return
        end
        s.attack_phase = 0
    elseif s.attack_phase == 8 then
        if navi.charge_counter < spec.ticks then
            s.attack_phase = 0
            return
        end
        s.attack_stuck = 0
        if spec.move == "sword" then
            -- BR4J 0x08023C3E returns r0 = 1, r1 = 1 -> 0x080283E6 transitions to
            -- State 0x10 (16) (`0x0802842C`), keeping stance & charge lit while positioning.
            s.attack_phase = 16
            s.sword_sub = 0
            return
        end
        s.attack_phase = 0
        fire(side, navi, s, action, false)
        return
    elseif s.attack_phase == 12 then
        -- BR4J 0x080283FA: transition to State 8 and direct-move to `CannonAim` if walkable.
        s.attack_phase = 8
        s.ai_wait = 0
        if enemy ~= nil then
            local aim_x, aim_y = place.cannon_aim_panel(navi, enemy, math.max(1, dist))
            local req, forbid = panels.step_condition(navi)
            if aim_x ~= nil and aim_y ~= nil and field.check(aim_x, aim_y, req, forbid) and navi:can_move() then
                jump.start(navi, aim_x, aim_y, 0)
            end
        end
        return
    elseif s.attack_phase == 16 then
        -- BR4J 0x0802842C: ProtoMan charged Sword positioning via `DispatchChipUse` on LongSwrd
        -- (chip 0x32, `into_reach` `two_in_row = { {1, 0}, {2, 0} }`).
        if s.sword_sub == 0 then
            if enemy == nil then
                s.sword_sub = 8
                return
            end
            place.start(s :: any, chips.longswrd, enemy)
            s.sword_sub = 4
        end
        if s.sword_sub == 4 then
            if s.place_target == nil then
                s.sword_sub = 8
                return
            end
            if place.step(navi, s :: any) then
                return
            end
            if s.place_ready then
                s.sword_sub = 8
                return
            end
            s.attack_stuck += 1
            if s.attack_stuck >= MAX_PLACE_RETRIES then
                s.sword_sub = 8
                return
            end
            s.sword_sub = 0
            return
        end
        -- `sword_sub == 8` (BR4J 0x0802848A): unconditionally execute the already-committed
        -- LongSwrd (even if a reactive counter cleared charge during positioning).
        if navi:status("moving") then
            return
        end
        nav.clear_place_state(s)
        s.attack_stuck = 0
        s.attack_phase = 0
        s.sword_sub = 0
        fire(side, navi, s, action, true)
        return
    end

    if enemy ~= nil then
        -- BR4J 0x08028254 always aims using the player's tactics distance (`op-state +0x0E`),
        -- never overriding distance per Navi or weapon.
        run_attack_state0(navi, enemy, dist, s, navi.charge_counter >= spec.ticks, nav)
    end
end

return attack
