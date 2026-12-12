--!strict
-- Scan ordered recipes longest first so a five-code Omega beats its Zeta prefix.

local bombs = require("./bomb")
local cannons = require("./cannon")
local spread = require("./spreader")
local waves = require("./shockwave")
local swords = require("./sword")
local pa = require("../lib/pa")
local pwr_canon = require("@self/pwr_canon")

local function advance(activate: (Object, DimmingChipSpec) -> Object?, recipes: { any }): ChipSpec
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
        dimming = activate,
        program_advances = recipes,
    }
end

local function timed(chip: Chip, length: number, order: number): ChipSpec
    local codes = assert(chip.codes)
    local recipes = {}
    for first = 1, #codes - length + 1 do
        local sequence = {}
        for i = first, first + length - 1 do
            table.insert(sequence, { chip = chip, code = codes[i] })
        end
        table.insert(recipes, { order = order + first - 1, coded_sequence = sequence })
    end
    return advance(pa.timed(chip, if length == 3 then 300 else 600), recipes)
end

local BOMB_TIERS: { Chip } = { bombs.lilbomb, bombs.crosbomb, bombs.bigbomb }
local WAVE_TIERS: { Chip } = { waves.shokwave, waves.soniwave, waves.dynawave }
local SWORD_TIERS: { Chip } = { swords.sword, swords.wideswrd, swords.longswrd }

local function beta(tiers: { Chip }, code: string, order: number): ChipSpec
    local sequence = {}
    for _, chip in tiers do
        table.insert(sequence, { chip = chip, code = code })
    end
    return advance(pa.queued(tiers, 2), { { order = order, coded_sequence = sequence } })
end

-- PA_5 entries 10..15 and 22..27 give the same six tier counts.
local function sigma(tiers: { Chip }, code: string, order: number): ChipSpec
    local recipes = {}
    for i, counts in {
        { 2, 2, 1 }, { 2, 1, 2 }, { 1, 2, 2 },
        { 3, 1, 1 }, { 1, 3, 1 }, { 1, 1, 3 },
    } do
        local sequence = {}
        for tier, count in counts do
            for _ = 1, count do
                table.insert(sequence, { chip = tiers[tier], code = code })
            end
        end
        table.insert(recipes, { order = order + i - 1, coded_sequence = sequence })
    end
    return advance(pa.queued(tiers, 3), recipes)
end

return {
    ["z-canon1"] = timed(cannons.cannon, 3, 1),
    ["z-canon2"] = timed(cannons.hicannon, 3, 4),
    ["z-canon3"] = timed(cannons["m-cannon"], 3, 7),
    ["z-spread"] = timed(spread.spreader, 3, 10),
    ["o-canon1"] = timed(cannons.cannon, 5, 13),
    ["o-canon2"] = timed(cannons.hicannon, 5, 14),
    ["o-canon3"] = timed(cannons["m-cannon"], 5, 15),
    ["o-spread"] = timed(spread.spreader, 5, 16),
    ["b-bomb"] = beta(BOMB_TIERS, "B", 17),
    ["b-sword"] = beta(SWORD_TIERS, "S", 18),
    ["b-wave"] = beta(WAVE_TIERS, "C", 19),
    ["s-bomb"] = sigma(BOMB_TIERS, "B", 20),
    ["s-wave"] = sigma(WAVE_TIERS, "C", 26),
    ["pwr-canon"] = {
        codes = {},
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 0,
        damage = 200,
        hit_param = 0,
        lockout = 1,
        slot_in_limit = 0,
        flags = { "dimming", "has_damage" },
        dimming = pwr_canon,
        program_advances = {
            {
                order = 32,
                coded_sequence = {
                    { chip = spread.shotgun, code = "K" },
                    { chip = spread.crossgun, code = "K" },
                    { chip = spread.spreader, code = "K" },
                    { chip = cannons["m-cannon"], code = "K" },
                },
            },
        },
    } :: ChipSpec,
}
