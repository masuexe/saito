--!strict
-- Scan ordered recipes longest first so a five-code Omega beats its Zeta prefix.

local cannons = require("./cannon")
local swords = require("./sword")
local pa = require("../lib/pa")

local function advance(chip: Chip?, ticks: number, recipes: { any }): ChipSpec
    return {
        codes = {},
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 0,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        slot_in_limit = 0,
        flags = { "dimming" },
        dimming = pa.activate(chip, ticks),
        program_advances = recipes,
    }
end

local function canon(chip: Chip, length: number, order: number): ChipSpec
    local codes = assert(chip.codes)
    local recipes = {}
    for first = 1, #codes - length + 1 do
        local sequence = {}
        for i = first, first + length - 1 do
            table.insert(sequence, { chip = chip, code = codes[i] })
        end
        table.insert(recipes, { order = order + first - 1, coded_sequence = sequence })
    end
    return advance(chip, if length == 3 then 300 else 600, recipes)
end

return {
    ["z-canon1"] = canon(cannons.cannon, 3, 1),
    ["z-canon2"] = canon(cannons.hicannon, 3, 4),
    ["z-canon3"] = canon(cannons["m-cannon"], 3, 7),
    ["o-canon1"] = canon(cannons.cannon, 5, 10),
    ["o-canon2"] = canon(cannons.hicannon, 5, 11),
    ["o-canon3"] = canon(cannons["m-cannon"], 5, 12),
    ["b-sword"] = advance(nil, 0, {
        {
            order = 13,
            coded_sequence = {
                { chip = swords.sword, code = "S" },
                { chip = swords.wideswrd, code = "S" },
                { chip = swords.longswrd, code = "S" },
            },
        },
    }),
}
