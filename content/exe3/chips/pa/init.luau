--!strict
-- EXE3 Program Advances (all 32 PAs, 0x138..0x15F).
-- Behavior modules live in sibling files (`rapid_melee`, `traps_rain`, `summons_a`, `summons_b`);
-- this file defines the 32 chip entries & recipes.

local S = require("@self/shared")
local rapid_melee = require("@self/rapid_melee")
local traps_rain = require("@self/traps_rain")
local summons_a = require("@self/summons_a")
local summons_b = require("@self/summons_b")

local antis = require("./anti")
local barrier_chips = require("./barrier")
local blades = require("./sword")
local cannons = require("./cannon")
local crsshlds = require("./crsshld")
local magnums = require("./magnum")
local mega = require("./mega")
local metagels = require("./metagel")
local navis = require("./navis")
local poisons = require("./poison")
local punches = require("./punch")
local recovs = require("./recov")
local rockcubes = require("./rockcube")
local spreaders = require("./spreader")
local stages = require("./stage")
local teams = require("./team")
local traps = require("./trap")
local yoyos = require("./yoyo")

local PA_CODES = S.PA_CODES
local dim_spawn = S.dim_spawn
local spreader_lib = S.spreader_lib
local swords = S.swords
local regions = S.regions
local SWORD_HIT = S.SWORD_HIT
local FX = S.FX
local barriers = S.barriers

local make_zeta_action = rapid_melee.make_zeta_action
local TIMEBOM_CTRL = rapid_melee.TIMEBOM_CTRL
local HBURST_ACTION = rapid_melee.HBURST_ACTION
local HEAT_BURST = rapid_melee.HEAT_BURST
local BUB_BURST = rapid_melee.BUB_BURST
local ELEMSWRD_ACTION = rapid_melee.ELEMSWRD_ACTION
local EVILCUT_ACTION = rapid_melee.EVILCUT_ACTION
local hero_combo_hook = rapid_melee.hero_combo_hook
local HYPERRAT_ACTION = traps_rain.HYPERRAT_ACTION
local EVERCRSE_ACTION = traps_rain.EVERCRSE_ACTION
local GELRAIN_KIND = traps_rain.GELRAIN_KIND
local POISPHAR_CTRL = traps_rain.POISPHAR_CTRL
local BODYGRD_CTRL = summons_a.BODYGRD_CTRL
local BIGHEART_KIND = summons_a.BIGHEART_KIND
local GTSSHOOT_KIND = summons_a.GTSSHOOT_KIND
local MOMQUAKE_KIND = summons_a.MOMQUAKE_KIND
local PRIXPOWR_KIND = summons_a.PRIXPOWR_KIND
local MSTRSTYL_KIND = summons_b.MSTRSTYL_KIND
local BASSGS_KIND = summons_b.BASSGS_KIND

local chips: { [string]: Chip } = {
    ["z-canon1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 0, code_run = { chip = cannons.cannon, count = 3 } },
        },
        action = make_zeta_action("z-canon1/action", nil, 1),
    },
    ["z-canon2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 1, code_run = { chip = cannons.hicannon, count = 3 } },
        },
        action = make_zeta_action("z-canon2/action", nil, 2),
    },
    ["z-canon3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 2, code_run = { chip = cannons["m-cannon"], count = 3 } },
        },
        action = make_zeta_action("z-canon3/action", nil, 3),
    },
    ["z-punch"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 32, code_run = { chip = punches.gutpunch, count = 3 } },
        },
        action = make_zeta_action("z-punch/action", punches.gutpunch, 0),
    },
    ["z-strght"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 33, code_run = { chip = punches.gutstrgt, count = 3 } },
        },
        action = make_zeta_action("z-strght/action", punches.gutstrgt, 0),
    },
    ["z-impact"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 34, code_run = { chip = punches.gutimpct, count = 3 } },
        },
        action = make_zeta_action("z-impact/action", punches.gutimpct, 0),
    },
    ["z-varibl"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 160,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 3, code_run = { chip = blades.varswrd, count = 3 } },
        },
        action = make_zeta_action("z-varibl/action", blades.varswrd, 0),
    },
    ["z-yoyo1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 40,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 35, code_run = { chip = yoyos["yo-yo1"], count = 3 } },
        },
        action = make_zeta_action("z-yoyo1/action", yoyos["yo-yo1"], 0),
    },
    ["z-yoyo2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 36, code_run = { chip = yoyos["yo-yo2"], count = 3 } },
        },
        action = make_zeta_action("z-yoyo2/action", yoyos["yo-yo2"], 0),
    },
    ["z-yoyo3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 60,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 37, code_run = { chip = yoyos["yo-yo3"], count = 3 } },
        },
        action = make_zeta_action("z-yoyo3/action", yoyos["yo-yo3"], 0),
    },
    ["z-step1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 130,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 4, code_run = { chip = blades.stepswrd, count = 3 } },
        },
        action = make_zeta_action("z-step1/action", blades.stepswrd, 0),
    },
    ["z-step2"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 130,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        extra_flags = { "rush_cancels" },
        program_advances = {
            { order = 5, code_run = { chip = blades.stepcros, count = 3 } },
        },
        action = make_zeta_action("z-step2/action", blades.stepcros, 0),
    },
    timebom = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 38, code_run = { chip = traps.timebomb, count = 3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(TIMEBOM_CTRL, user, spec)
        end,
    },
    ["h-burst"] = {
        action = HBURST_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 15,
        flags = { "has_damage" },
        program_advances = {
            { order = 6, code_run = { chip = spreaders.spreader, count = 3 } },
        },
    },
    bubsprd = {
        codes = PA_CODES,
        element = "aqua",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 15,
        flags = { "has_damage" },
        program_advances = {
            { order = 7, sequence = { spreaders.bubbler, spreaders["bub-v"], spreaders.bublside } },
            { order = 52, code_run = { chip = spreaders.bubbler, count = 3 } },
            { order = 53, code_run = { chip = spreaders["bub-v"], count = 3 } },
            { order = 54, code_run = { chip = spreaders.bublside, count = 3 } },
        },
        action = spreader_lib.action { id = "bubsprd/action", delay = 1, z = 0x00, shot = BUB_BURST },
    },
    heatsprd = {
        codes = PA_CODES,
        element = "fire",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 15,
        flags = { "has_damage" },
        program_advances = {
            { order = 8, sequence = { spreaders.heatshot, spreaders["heat-v"], spreaders.heatside } },
            { order = 55, code_run = { chip = spreaders.heatshot, count = 3 } },
            { order = 56, code_run = { chip = spreaders["heat-v"], count = 3 } },
            { order = 57, code_run = { chip = spreaders.heatside, count = 3 } },
        },
        action = spreader_lib.action { id = "heatsprd/action", delay = 1, z = 0x00, shot = HEAT_BURST },
    },
    lifeswrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 9, sequence = { blades.sword, blades.wideswrd, blades.longswrd } },
        },
        action = swords.slash {
            id = "lifeswrd/action",
            blade = swords.blade,
            hit = { region = regions.wide_long, collision = SWORD_HIT, hit_mod = 3 },
            effect = FX.big_slash,
            sound = swords.big_swing,
        },
    },
    elemswrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 10, sequence = { blades.fireswrd, blades.aquaswrd, blades.elecswrd, blades.bambswrd } },
        },
        action = ELEMSWRD_ACTION,
    },
    evilcut = {
        action = EVILCUT_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 11, sequence = { blades.stepswrd, blades.heroswrd, blades.stepcros } },
        },
    },
    ["2xhero"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 12, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 13, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 14, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protomnv3 } },
            { order = 15, sequence = { blades.slasher, blades.custswrd, blades.varswrd, navis.protomnv4 } },
        },
        dimming = hero_combo_hook(10),
    },
    hyperrat = {
        action = HYPERRAT_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 10,
        flags = { "has_damage" },
        program_advances = {
            { order = 39, sequence = { magnums.ratton1, magnums.ratton2, magnums.ratton3 } },
        },
    },
    evercrse = {
        action = EVERCRSE_ACTION,
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 40, sequence = { crsshlds.crsshld1, crsshlds.crsshld2, crsshlds.crsshld3 } },
        },
    },
    gelrain = {
        codes = PA_CODES,
        element = "aqua",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 150,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            -- ROM 0x0800D680[48..50]: code-runs ONLY (no MetaGel1+2+3 sequence recipe!).
            { order = 20, code_run = { chip = metagels.metagel1, count = 3 } },
            { order = 21, code_run = { chip = metagels.metagel2, count = 3 } },
            { order = 22, code_run = { chip = metagels.metagel3, count = 3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GELRAIN_KIND, user, spec, true)
        end,
    },
    poisphar = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming" },
        program_advances = {
            { order = 24, sequence = { poisons.poismask, poisons.poisface, poisons.anubis } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(POISPHAR_CTRL, user, spec)
        end,
    },
    bodygrd = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 25, sequence = { antis.antidmg, antis.antinavi, blades.muramasa } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BODYGRD_CTRL, user, spec, true)
        end,
    },
    ["500barr"] = {
        action = barriers.action("pa/500barr-action", barriers.barrier_500),
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 0,
        hit_param = 0,
        lockout = 0,
        flags = {},
        program_advances = {
            { order = 26, sequence = { barrier_chips.barrier, barrier_chips.barr100, barrier_chips.barr200 } },
        },
    },
    bigheart = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 50,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 27, sequence = { stages.holypanl, recovs.recov300, navis.roll } },
            { order = 28, sequence = { stages.holypanl, recovs.recov300, navis.rollv2 } },
            { order = 29, sequence = { stages.holypanl, recovs.recov300, navis.rollv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BIGHEART_KIND, user, spec, true)
        end,
    },
    gtsshoot = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 41, sequence = { traps.guard, punches.dashatk, navis.gutsman } },
            { order = 42, sequence = { traps.guard, punches.dashatk, navis.gutsmanv2 } },
            { order = 43, sequence = { traps.guard, punches.dashatk, navis.gutsmanv3 } },
            { order = 44, sequence = { traps.guard, punches.dashatk, navis.gutsmanv4 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GTSSHOOT_KIND, user, spec)
        end,
    },
    deuxhero = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 16, sequence = { blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 17, sequence = { blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 18, sequence = { blades.custswrd, blades.varswrd, navis.protomnv3 } },
            { order = 19, sequence = { blades.custswrd, blades.varswrd, navis.protomnv4 } },
        },
        dimming = hero_combo_hook(7), -- ROM 0x080CF774[0] = 7 hits (490 total)!
    },
    momquake = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 200,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 30, sequence = { rockcubes.rockcube, rockcubes.rockcube, mega.godstone } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(MOMQUAKE_KIND, user, spec, true)
        end,
    },
    prixpowr = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            -- ROM 0x0800D57C[15..17]: ONLY V5 Navis (KingManV5 / MistManV5 / BowlManV5)!
            { order = 49, sequence = { teams.team1, teams.team2, navis.kingmanv5 } },
            { order = 50, sequence = { teams.team1, teams.team2, navis.mistmanv5 } },
            { order = 51, sequence = { teams.team1, teams.team2, navis.bowlmanv5 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(PRIXPOWR_KIND, user, spec, true)
        end,
    },
    mstrstyl = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 31, sequence = { mega.salamndr, mega.fountain, mega.bolt, mega.gaiablad } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(MSTRSTYL_KIND, user, spec, true)
        end,
    },
    bassgs = {
        codes = { "X" },
        element = "null",
        family = "break",
        class = "giga",
        rarity = 4,
        mb = 99,
        damage = 700,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage", "navi", "library" },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BASSGS_KIND, user, spec, true)
        end,
    },
}

return chips
