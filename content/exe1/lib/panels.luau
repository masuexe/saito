--!strict
-- All scan orders are relative to the caster. Shuffle only the candidates
-- with the shared simulation RNG, so playback and rollback see the same board.
local strike = require("./strike")
local panels = {}
export type Tile = { x: number, y: number }

function panels.open(x: number, y: number): boolean
    return field.valid(x, y) and field.solid(x, y) and not strike.occupied(x, y)
end

function panels.candidates(side: number, enemy: boolean, front: boolean): { Tile }
    local free: { Tile } = {}
    for i = 1, 6 do
        local x = if side == 0 then i else 7 - i
        for y = 3, 1, -1 do
            local p = field.panel(x, y)
            if p and (not enemy or p.alliance ~= side) and panels.open(x, y) then
                table.insert(free, { x = x, y = y })
            end
        end
        if front and #free > 0 then
            break
        end
    end
    return free
end

function panels.shuffle(tiles: { Tile }): { Tile }
    local n = #tiles
    if n < 2 then
        return tiles
    end
    local out: { Tile } = {}
    for _, i in battle.shuffle_order(n, n) do
        table.insert(out, tiles[i])
    end
    return out
end

return panels
