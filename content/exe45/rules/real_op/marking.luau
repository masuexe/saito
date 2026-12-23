--!strict
local jump = require("../../navis/jump")
local panels = require("@exelib/auto_battle/panels")

local marking = {}

type MarkingState = {
    mark_sub: number,
    mark_wait: number,
    mark_wait_init: boolean,
}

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
function marking.step(side: number, navi: Object, op: MarkingState, command_pause: (Object) -> number)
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
        for dy = -1, 1, 2 do
            local ny = navi.panel_y + dy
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

return marking
