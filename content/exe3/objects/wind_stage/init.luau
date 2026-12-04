--!strict
-- EXE3 periodic stage Wind/Fan hazard (EffObj 0x0A, A6BE 0x080EE8B0, stage actor type 0x08 at 0x08005BEA):
--   - Heavy NetBattle stages (`heavy-1..heavy-10`) place two instances with `b0 = 0`: one blowing across side 0's
--     panels (`side = 0`), one blowing across side 1's panels (`side = 1`).
--   - Every 12 frames (while fighting and not dimmed/over), advances `row_cycle = (row_cycle + 1) % 4`
--     (initialized to 1), scans rows y = 1..3 from that side's back column inward (`x = 1..6` for side 0,
--     `x = 6..1` for side 1) for the first panel belonging to `side` without neutral obstacle (`0x0080_0000`,
--     GBA `0x0800_0000`):
--     if `y == row_cycle` it picks `(x, y)` immediately; otherwise collects candidates and picks one via RNG2.
--   - Calls `0x080D926C` to spawn `AttackObj[0x1E]` (`wind/air-gust`, `10-0f`, `alliance = side ^ 1`,
--     `param = b0 ^ 1 = 1` / `pulls = true`), blowing forward from the back column toward the center
--     (0 dmg, strips Barriers/Auras, pushes actors forward, upgrades to 50-dmg sandstorm on Sand panels).

local air_gust = require("./air_gust")

local INTERVAL = 12

-- ROM 0x080EE99C: side 0 (`req=0, forbid=neutral_object | SIDE_1`), side 1 (`req=SIDE_1, forbid=neutral_object`).
-- GBA neutral obstacle bit `0x0800_0000` maps to Saito `0x0080_0000` (`0x0800_0000` in Saito is `BODY_SIDE0`).
local SIDE_REQ: { [number]: number } = { [0] = 0x0000_0000, [1] = 0x0000_0020 }
local SIDE_FORBID: { [number]: number } = { [0] = 0x0080_0020, [1] = 0x0080_0000 }

local function pick_target_panel(side: number, row_cycle: number): (number?, number?)
    local req = SIDE_REQ[side]
    local forbid = SIDE_FORBID[side]
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local cand_x: { number } = {}
    local cand_y: { number } = {}
    for y = 1, 3 do
        local x = start_x
        while field.valid(x, y) do
            if field.check(x, y, req, forbid) then
                if y == row_cycle then
                    return x, y
                end
                table.insert(cand_x, x)
                table.insert(cand_y, y)
                break
            end
            x += step_x
        end
    end
    local n = #cand_x
    if n == 0 then
        return nil, nil
    end
    local idx = (battle.rng_positive() % n) + 1
    return cand_x[idx], cand_y[idx]
end

type StageState = {
    row_cycle: number,
}

local wind_stage = {}

wind_stage.kind = new.kind {
    id = "stage/wind",
    pool = "effect",
    state = { row_cycle = "u8" },
    update = function(me: Object)
        if not battle.fighting() or battle.paused() or battle.dimmed() or battle.over() then
            return
        end
        local t = me.timer - 1
        me.timer = int.u16(t)
        if t > 0 then
            return
        end
        me.timer = INTERVAL
        local s = me.state :: StageState
        local next_row = s.row_cycle + 1
        if next_row > 3 then
            next_row = 0
        end
        s.row_cycle = next_row
        local tx, ty = pick_target_panel(me.alliance, next_row)
        if tx ~= nil and ty ~= nil then
            -- ROM 0x080EE8E4..0x080EE8F6: alliance = side ^ 1, param = b0 ^ 1 = 1 (`pulls = true`).
            air_gust.spawn(tx, ty, bit32.bxor(me.alliance, 1), 0, true, false)
        end
    end,
    place = function(spec: PlaceSpec): Object?
        local o = battle.spawn(wind_stage.kind)
        if not o then
            return nil
        end
        o.alliance = spec.side
        o.timer = INTERVAL
        ;(o.state :: StageState).row_cycle = 1
        return o
    end,
}

return wind_stage
