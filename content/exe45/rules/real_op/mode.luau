--!strict
-- BR4J `0x08027BBC..0x08027F50`: Real Operation operated-mode AI
-- (CannonMode, BallMode, SwordMode, FinalGun) and per-navi `GetCommandPause`.

local jump = require("../../navis/jump")
local roster = require("../../navis/roster")
local exelib_panels = require("@exelib/panels")
local panels = require("@exelib/auto_battle/panels")
local chips = require("../../chips")
local operation = require("../operation")

local mode = {}

-- BR4J `0x08024B94` (`GetCommandPause` 0x08024B78): per-navi base recovery lag
-- indexed by NaviStats +0x23 (0..=22), added to `(rng_positive() & 7)`.
local COMMAND_PAUSE: { number } = {
    12, 5, 30, 10, 5, 15, 20, 3, 20, 30, 30, 10, 40, 40, 40, 4, 8, 30, 16, 4, 16, 16, 8,
}

local ENEMY_ATTACK: { [number]: number } = { [0] = 0x50000000, [1] = 0xA0000000 }
local OFFSETS_VERTICAL: { { number } } = { { 0, -1 }, { 0, 1 } }

function mode.command_pause(navi: Object): number
    local id = battle.navi(navi.alliance).navi.id
    local row = roster[id]
    local base = if row then COMMAND_PAUSE[row.index + 1] or 12 else 12
    return base + bit32.band(battle.rng_positive(), 7)
end

-- BR4J 0x08024BAC + 0x08024B78: direct move used by operated modes with
-- per-navi command pause as movement end lag. Always consumes `command_pause`
-- when called (matching BR4J calling 0x08024B78 before 0x08024BAC).
local function mode_move(navi: Object, tx: number, ty: number)
    local lag = mode.command_pause(navi)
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
function mode.run(side: number, navi: Object, target: Object?, active_mode: Chip, clear_charge: (Object) -> ())
    local op = operation.of(side)
    if active_mode == chips.finalgun then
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
        local lag = mode.command_pause(navi)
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
    if target == nil then
        return
    end

    if active_mode == chips.cannonmode then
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
    elseif active_mode == chips.ballmode then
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

return mode
