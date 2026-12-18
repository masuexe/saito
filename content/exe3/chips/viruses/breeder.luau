--!strict
-- The GBA battle saves have all tiers captured, with 100 BugFrags per family.
-- Freeze the two distributions in content so both consoles and replays agree.
-- Rows follow controller vkind, not the order in the save. Each tier's damage
-- uses 0x0800D764 + 5 * floor(feed / 5). The weights are from 0x0800D793.
local api = require("../../rules/api")

-- ready is the first selection tick, counting the first entrance update as
-- tick zero. Each ROM timer has an initialization tick before its countdown.
type Family = {
    base: { number }, white: { number }, blue: { number },
    period: number, weights: { number }?, ready: number, marker_z: number,
}

local families: { Family } = {
    -- Mettaur
    { base = { 40, 80, 120, 150 }, white = { 60, 30, 10, 0 }, blue = { 80, 20, 0, 0 }, period = 4, weights = { 8, 4, 2, 1 }, ready = 85, marker_z = 30 },
    -- Bunny
    { base = { 60, 90, 140, 160 }, white = { 40, 20, 0, 40 }, blue = { 90, 10, 0, 0 }, period = 3, weights = { 4, 4, 4, 4 }, ready = 48, marker_z = 30 },
    -- Spikey
    { base = { 50, 80, 120, 170 }, white = { 50, 20, 0, 30 }, blue = { 50, 20, 0, 30 }, period = 2, weights = { 7, 4, 3, 2 }, ready = 34, marker_z = 30 },
    -- Swordy
    { base = { 120, 120, 120, 120 }, white = { 25, 25, 25, 25 }, blue = { 80, 20, 0, 0 }, period = 9, ready = 48, marker_z = 46 },
    -- Jelly
    { base = { 50, 80, 80, 150 }, white = { 60, 20, 20, 0 }, blue = { 60, 20, 20, 0 }, period = 4, ready = 28, marker_z = 50 },
    -- Mushy
    { base = { 60, 80, 100, 120 }, white = { 50, 30, 20, 0 }, blue = { 60, 40, 0, 0 }, period = 18, weights = { 4, 4, 4, 4 }, ready = 32, marker_z = 40 },
    -- Momogra
    { base = { 90, 120, 150, 200 }, white = { 30, 30, 30, 10 }, blue = { 70, 30, 0, 0 }, period = 8, weights = { 4, 4, 4, 4 }, ready = 13, marker_z = 30 },
    -- KillrEye
    { base = { 100, 100, 100, 150 }, white = { 0, 50, 50, 0 }, blue = { 100, 0, 0, 0 }, period = 10, ready = 28, marker_z = 50 },
    -- Scuttlst
    { base = { 100, 150, 200, 130, 100, 200 }, white = { 0, 0, 0, 0, 0, 100 }, blue = { 0, 50, 0, 0, 50, 0 }, period = 4, ready = 28, marker_z = 50 },
}

local breeder = {}
breeder.families = families

function breeder.damage(side: number, kind: number, tier: number): number
    local family = families[kind]
    local feed = if api.version(side) == "blue" then family.blue else family.white
    return family.base[tier + 1] + (feed[tier + 1] // 5) * 5
end

function breeder.preview(kind: number): (number, Chip) -> number
    return function(side: number, _chip: Chip): number
        return breeder.damage(side, kind, 0)
    end
end

function breeder.next_tier(kind: number, current: number): number
    local family = families[kind]
    local weights = family.weights
    if not weights then
        -- 0x080CBC80 builds a list of captured tiers in ascending order.
        return (current + 1) % #family.base
    end
    -- 0x08007750 excludes the displayed tier before the weighted draw.
    local total = 0
    for i, weight in weights do
        if i ~= current + 1 then
            total += weight
        end
    end
    local roll = battle.rng_positive() % total
    for i, weight in weights do
        if i ~= current + 1 then
            roll -= weight
            if roll < 0 then
                return i - 1
            end
        end
    end
    return current
end

return breeder
