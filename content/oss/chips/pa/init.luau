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
local overrides = require("./overrides")
local pa = require("../lib/pa")
local pwr_canon = require("@self/pwr_canon")
local attacks = require("@self/attacks")
local team = require("@self/team")
local partners = require("@self/partners")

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

-- OV9 0x021D0088. Four picks can also form an Omega. Only the first or
-- last letter of a consecutive triple can be doubled, never the middle.
local ZETA = { "123", "234", "345" }
local OMEGA = { "1234", "2345", "1123", "1233", "2234", "2344", "3345", "3455" }

local function timed(chip: Chip, first: number, five: number?): ChipSpec
    local codes = assert(chip.codes)
    local recipes = {}
    local function add(order: number, pattern: string)
        local sequence = {}
        for j = 1, #pattern do
            local i = string.byte(pattern, j) - 48
            table.insert(sequence, { chip = chip, code = codes[i] })
        end
        table.insert(recipes, { order = order, coded_sequence = sequence })
    end
    for offset, pattern in if five then OMEGA else ZETA do
        add(first + offset - 1, pattern)
    end
    if five then
        add(five, "12345")
    end
    return advance(pa.timed(chip, if five then 600 else 300), recipes)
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

-- Starred slots in the PA table are literal codes. List each permitted
-- spelling, including the finishing Navi version, in table order.
local function combo(hook: DimHook, power: number, first: number, parts: { Chip }, patterns: { string }, versions: { Chip }?): ChipSpec
    local recipes = {}
    for i, pattern in patterns do
        local sequence = {}
        for j, chip in parts do
            table.insert(sequence, { chip = chip, code = string.sub(pattern, j, j) })
        end
        if versions then
            table.insert(sequence, { chip = versions[i], code = string.sub(pattern, -1) })
        end
        table.insert(recipes, { order = first + i - 1, coded_sequence = sequence })
    end
    return advance(hook, recipes, power, 1)
end

return {
    ["z-canon1"] = timed(cannons.cannon, 1),
    ["z-canon2"] = timed(cannons.hicannon, 4),
    ["z-canon3"] = timed(cannons["m-cannon"], 7),
    ["z-spread"] = timed(spread.spreader, 10),
    ["z-raton1"] = timed(rattons.ratton1, 13),
    ["z-raton2"] = timed(rattons.ratton2, 16),
    ["z-raton3"] = timed(rattons.ratton3, 19),
    ["z-arrow"] = timed(arrows.triarrow, 22),
    ["z-spear"] = timed(arrows.trispear, 25),
    ["z-lance"] = timed(arrows.trilance, 28),
    ["o-canon1"] = timed(cannons.cannon, 54, 136),
    ["o-canon2"] = timed(cannons.hicannon, 62, 137),
    ["o-canon3"] = timed(cannons["m-cannon"], 70, 138),
    ["o-spread"] = timed(spread.spreader, 78, 139),
    ["o-raton1"] = timed(rattons.ratton1, 86, 140),
    ["o-raton2"] = timed(rattons.ratton2, 94, 141),
    ["o-raton3"] = timed(rattons.ratton3, 102, 142),
    ["o-arrow"] = timed(arrows.triarrow, 110, 143),
    ["o-spear"] = timed(arrows.trispear, 118, 144),
    ["o-lance"] = timed(arrows.trilance, 126, 145),
    ["b-bomb"] = beta(BOMB_TIERS, "B", 32),
    ["b-sword"] = beta(SWORD_TIERS, "S", 33),
    ["b-wave"] = beta(WAVE_TIERS, "C", 34),
    ["b-quake"] = beta(QUAKE_TIERS, "Q", 35),
    ["s-bomb"] = sigma(BOMB_TIERS, "B", 146),
    ["s-sword"] = sigma(SWORD_TIERS, "S", 152),
    ["s-wave"] = sigma(WAVE_TIERS, "C", 158),
    ["s-quake"] = sigma(QUAKE_TIERS, "Q", 164),
    bgstrait = combo(attacks.punch, 350, 31, { impact.gutspnch, impact.icepunch, impact.dash }, { "BBB" }),
    gtsshoot = combo(team.toss, 400, 36, { support.metguard, impact.dash }, { "GGG", "GGG", "GGG", "GG*" },
        { navis.gutsman, navis.gutsman2, navis.gutsman3, navis.gutsman }),
    lifesavr = combo(team.life, 0, 40, { support.barrier, support.aquaaura }, { "*RR", "*RR", "*RR" },
        { navis.roll, navis.roll2, navis.roll3 }),
    ["pwr-canon"] = combo(pwr_canon, 200, 43, { spread.shotgun, spread.crossgun, spread.spreader, cannons["m-cannon"] },
        { "KKKK", "*KKK", "K*KK", "**KK", "**LL" }),
    hvystamp = combo(attacks.stamp, 400, 48, { impact.gaia1, impact.gaia2, impact.gaia3, bombs.quake3 }, { "CCCC" }),
    bloodsuk = combo(attacks.rain, 200, 49, { field_chips.drain1, field_chips.drain2, field_chips.drain3, impact.wave }, { "AAAA" }),
    storm = combo(attacks.storm, 200, 50, { impact.typhoon, impact.huricane, impact.cyclone, support.repair }, { "GGGG" }),
    ["2xhero"] = combo(team.heroes, 400, 51, { swords.ftrsword, swords.kngtswrd, swords.heroswrd }, { "BBBB", "BBBB", "BBBB" },
        { navis.protoman, navis.protoman2, navis.protoman3 }),
    dblrock = combo(partners.rock, 500, 134, { support.barrier, swords.ftrsword, overrides.bstrswrd, navis.ssrockman }, { "*SSS" }),
    dblhero2 = combo(partners.heroes, 450, 135, { swords.ftrsword, swords.kngtswrd, swords.heroswrd, navis.rogue }, { "BBBB" }),
}
