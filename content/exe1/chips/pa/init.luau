--!strict
-- Scan ordered recipes longest first so a five-code Omega beats its Zeta prefix.

local arrows = require("./arrow")
local bombs = require("./bomb")
local cannons = require("./cannon")
local rattons = require("./ratton")
local spread = require("./spreader")
local waves = require("./shockwave")
local swords = require("./sword")
local impact = require("./impact")
local field_chips = require("./field")
local support = require("./support")
local navis = require("./navis")
local pa = require("../lib/pa")
local pwr_canon = require("@self/pwr_canon")
local attacks = require("@self/attacks")
local team = require("@self/team")

local function advance(activate: (Object, DimmingChipSpec) -> Object?, recipes: { any }, damage: number?, lockout: number?): ChipSpec
    return {
        codes = {},
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 0,
        damage = damage or 0,
        hit_param = 0,
        lockout = lockout or 0,
        slot_in_limit = 0,
        flags = if damage and damage > 0 then { "dimming", "has_damage" } else { "dimming" },
        traits = { "no_cut_in" },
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
local QUAKE_TIERS: { Chip } = { bombs.quake1, bombs.quake2, bombs.quake3 }
local WAVE_TIERS: { Chip } = { waves.shokwave, waves.soniwave, waves.dynawave }
local SWORD_TIERS: { Chip } = { swords.sword, swords.wideswrd, swords.longswrd }

local function beta(tiers: { Chip }, code: string, order: number): ChipSpec
    local sequence = {}
    for _, chip in tiers do
        table.insert(sequence, { chip = chip, code = code })
    end
    return advance(pa.queued(tiers, 2), { { order = order, coded_sequence = sequence } })
end

-- PA_5 entries 10..33 give the same six tier counts.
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

-- PA_3 and PA_4 each list the finishing Navi versions separately.
-- All inputs have one fixed code and must appear in the given order.
local function combo(hook: DimHook, power: number, first: number, code: string, parts: { Chip }, versions: { Chip }?): ChipSpec
    local recipes = {}
    for i = 1, if versions then #versions else 1 do
        local sequence = {}
        for _, chip in parts do
            table.insert(sequence, { chip = chip, code = code })
        end
        if versions then
            table.insert(sequence, { chip = versions[i], code = code })
        end
        table.insert(recipes, { order = first + i - 1, coded_sequence = sequence })
    end
    return advance(hook, recipes, power, 1)
end

return {
    ["z-canon1"] = timed(cannons.cannon, 3, 1),
    ["z-canon2"] = timed(cannons.hicannon, 3, 4),
    ["z-canon3"] = timed(cannons["m-cannon"], 3, 7),
    ["z-spread"] = timed(spread.spreader, 3, 10),
    ["z-raton1"] = timed(rattons.ratton1, 3, 13),
    ["z-raton2"] = timed(rattons.ratton2, 3, 16),
    ["z-raton3"] = timed(rattons.ratton3, 3, 19),
    ["z-arrow"] = timed(arrows.triarrow, 3, 22),
    ["z-spear"] = timed(arrows.trispear, 3, 25),
    ["z-lance"] = timed(arrows.trilance, 3, 28),
    ["o-canon1"] = timed(cannons.cannon, 5, 31),
    ["o-canon2"] = timed(cannons.hicannon, 5, 32),
    ["o-canon3"] = timed(cannons["m-cannon"], 5, 33),
    ["o-spread"] = timed(spread.spreader, 5, 34),
    ["o-raton1"] = timed(rattons.ratton1, 5, 35),
    ["o-raton2"] = timed(rattons.ratton2, 5, 36),
    ["o-raton3"] = timed(rattons.ratton3, 5, 37),
    ["o-arrow"] = timed(arrows.triarrow, 5, 38),
    ["o-spear"] = timed(arrows.trispear, 5, 39),
    ["o-lance"] = timed(arrows.trilance, 5, 40),
    ["b-bomb"] = beta(BOMB_TIERS, "B", 41),
    ["b-sword"] = beta(SWORD_TIERS, "S", 42),
    ["b-wave"] = beta(WAVE_TIERS, "C", 43),
    ["b-quake"] = beta(QUAKE_TIERS, "Q", 44),
    ["s-bomb"] = sigma(BOMB_TIERS, "B", 45),
    ["s-sword"] = sigma(SWORD_TIERS, "S", 51),
    ["s-wave"] = sigma(WAVE_TIERS, "C", 57),
    ["s-quake"] = sigma(QUAKE_TIERS, "Q", 63),
    ["pwr-canon"] = combo(pwr_canon, 200, 69, "K", { spread.shotgun, spread.crossgun, spread.spreader, cannons["m-cannon"] }),
    hvystamp = combo(attacks.stamp, 400, 70, "C", { impact.gaia1, impact.gaia2, impact.gaia3, bombs.quake3 }),
    bgstrait = combo(attacks.punch, 250, 71, "B", { impact.gutspnch, impact.icepunch, impact.dash }),
    bloodsuk = combo(attacks.rain, 200, 72, "A", { field_chips.drain1, field_chips.drain2, field_chips.drain3, impact.wave }),
    storm = combo(attacks.storm, 200, 73, "G", { impact.typhoon, impact.huricane, impact.cyclone, support.repair }),
    gtsshoot = combo(team.toss, 500, 74, "G", { support.metguard, impact.dash }, { navis.gutsman, navis.gutsman2, navis.gutsman3 }),
    lifesavr = combo(team.life, 0, 77, "R", { support.barrier, support.aquaaura }, { navis.roll, navis.roll2, navis.roll3 }),
    ["2xhero"] = combo(team.heroes, 400, 80, "B", { swords.ftrsword, swords.kngtswrd, swords.heroswrd },
        { navis.protoman, navis.protoman2, navis.protoman3 }),
}
