--!strict
local api = require("../../rules/api")
local families = require("./families")
local breeder = {}
breeder.families = families
breeder.slots = 38

function breeder.validate(side: number, problem: (p: SetupProblem) -> ())
    local feed = api.virus_feed(side)
    if #feed == 0 then
        return
    end
    if #feed ~= breeder.slots then
        problem({ kind = "invalid", field = "virus_feed", text = "virus_feed needs one amount per tier (38 total)" })
        return
    end
    local index = 0
    for _, family in families do
        local total = 0
        for _ in family.base do
            index += 1
            local amount = feed[index]
            total += amount
            if amount % 5 ~= 0 or total > 100 then
                problem({ kind = "invalid", field = "virus_feed", entry = index,
                    text = family.chip .. ": allocate BugFrags in steps of 5, up to 100 per family" })
                return
            end
        end
    end
end

-- A6BE 0x0800D764 + 5 * floor(feed / 5). An omitted list keeps the
-- version default. An explicit all-zero allocation leaves every tier unfed.
function breeder.damage(side: number, kind: number, tier: number): number
    local family = families[kind]
    local feed = api.virus_feed(side)
    local amount: number
    if #feed == breeder.slots then
        amount = feed[(kind - 1) * 4 + tier + 1]
    else
        local defaults = if api.version(side) == "blue" then family.blue else family.white
        amount = defaults[tier + 1]
    end
    return family.base[tier + 1] + (amount // 5) * 5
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
