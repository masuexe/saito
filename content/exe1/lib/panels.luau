--!strict
-- All scan orders are relative to the caster. Shuffle only the candidates
-- with the shared simulation RNG, so playback and rollback see the same board.
local strike = require("./strike")
local panels = {}
export type Tile = { x: number, y: number }

function panels.open(x: number, y: number): boolean
    return field.valid(x, y) and field.solid(x, y) and not strike.occupied(x, y)
end

function panels.candidates(side: number, enemy: boolean): { Tile }
    local free: { Tile } = {}
    for i = 1, 6 do
        local x = if side == 0 then i else 7 - i
        for y = 3, 1, -1 do
            local p = field.panel(x, y)
            if p and (not enemy or p.alliance ~= side) and panels.open(x, y) then
                table.insert(free, { x = x, y = y })
            end
        end
    end
    return free
end

-- PickFrontEnemyTile (AREE 08001454 / AREJ 08001444) first fixes
-- the nearest solid enemy column. If all its solid panels are taken,
-- the second pass accepts occupied panels in that same column.
function panels.front(side: number): Tile?
    local free: { Tile } = {}
    local solid: { Tile } = {}
    for i = 1, 6 do
        local x = if side == 0 then i else 7 - i
        for y = 3, 1, -1 do
            local p = field.panel(x, y)
            if p and p.alliance ~= side and field.solid(x, y) then
                local tile = { x = x, y = y }
                table.insert(solid, tile)
                if not strike.occupied(x, y) then
                    table.insert(free, tile)
                end
            end
        end
        if #solid > 0 then
            local choices = if #free > 0 then free else solid
            return choices[1 + battle.rng_positive() % #choices]
        end
    end
    return nil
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
