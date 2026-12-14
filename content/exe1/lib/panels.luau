--!strict
-- Panel selection uses the shared simulation RNG.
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

-- AREE 080018D0 / B6XJ 0205FB34 return the upper 31 bits.
local function pick(n: number): number
    return 1 + bit32.rshift(battle.rng(), 1) % n
end

-- Mine and Anubis scan rows bottom-up, always left to right. Both
-- ROMs swap random pairs (08000B2C / 0205EC00), including self-swaps.
function panels.enemy_shuffle(side: number, empty_only: boolean, rounds: number?): { Tile }
    local tiles: { Tile } = {}
    for y = 3, 1, -1 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p and p.alliance ~= side and field.solid(x, y) and (not empty_only or not strike.occupied(x, y)) then
                table.insert(tiles, { x = x, y = y })
            end
        end
    end
    local n = #tiles
    if n > 0 then
        for _ = 1, rounds or n do
            local a = pick(n)
            local b = pick(n)
            tiles[a], tiles[b] = tiles[b], tiles[a]
        end
    end
    return tiles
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
            return choices[pick(#choices)]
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
