--!strict
-- EXE2 All 32 Program Advances (`ChipTable[272..=303]`).
-- Behavior modules live in sibling files (`rapid`, `melee`, `field_pa`, `gater_guts`,
-- `bigheart_bodygrd`, `hero_darkness`); this file defines the 32 chip entries & recipes.

local S = require("@self/shared")
local rapid = require("@self/rapid")
local melee = require("@self/melee")
local field_pa = require("@self/field_pa")
local gater_guts = require("@self/gater_guts")
local bigheart_bodygrd = require("@self/bigheart_bodygrd")
local hero_darkness = require("@self/hero_darkness")

local blades = require("./sword")
local bodies = require("./body")
local bombs = require("./bomb")
local cannons = require("./cannon")
local fields = require("./field")
local navis = require("./navis")
local punches = require("./punch")
local ranged = require("./ranged")
local spreaders = require("./spreader")
local supports = require("./support").chips
local waves = require("./wave")

local PA_CODES = S.PA_CODES
local dim_spawn = S.dim_spawn

local make_zeta_action = rapid.make_zeta_action
local make_omega_action = rapid.make_omega_action
local make_burst_action = rapid.make_burst_action
local ARROWS_ACTION = rapid.ARROWS_ACTION
local ULTRABMB_ACTION = rapid.ULTRABMB_ACTION
local make_lifesrd_action = melee.make_lifesrd_action
local PUNCH_PA_ACTION = melee.PUNCH_PA_ACTION
local CURSE_ACTION = melee.CURSE_ACTION
local TIMEBOM_PLUS_CTRL = field_pa.TIMEBOM_PLUS_CTRL
local HVYSTAMP_CTRL = field_pa.HVYSTAMP_CTRL
local POISPHAR_CTRL = field_pa.POISPHAR_CTRL
local GATER_CTRL = gater_guts.GATER_CTRL
local GTSSHOOT_CTRL = gater_guts.GTSSHOOT_CTRL
local BIGHEART_CTRL = bigheart_bodygrd.BIGHEART_CTRL
local BODYGRD_CTRL = bigheart_bodygrd.BODYGRD_CTRL
local HERO_CTRL = hero_darkness.HERO_CTRL
local DARKNESS_CTRL = hero_darkness.DARKNESS_CTRL
local darkness_damage = hero_darkness.darkness_damage

-- =============================================================================
-- All 32 Program Advance Chip Definitions (`272..=303`)
-- =============================================================================
local chips: { [string]: Chip } = {
    -- -------------------------------------------------------------------------
    -- 8 Zeta 3-Chip Code-Run PAs (`272..279`, `order = 9..16`)
    -- -------------------------------------------------------------------------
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
        program_advances = {
            { order = 9, code_run = { chip = cannons.cannon, count = 3 } },
        },
        action = make_zeta_action("z-canon1/action", 1),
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
        program_advances = {
            { order = 10, code_run = { chip = cannons.hicannon, count = 3 } },
        },
        action = make_zeta_action("z-canon2/action", 2),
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
        program_advances = {
            { order = 11, code_run = { chip = cannons["m-cannon"], count = 3 } },
        },
        action = make_zeta_action("z-canon3/action", 3),
    },
    ["h-burst"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 60,
        flags = { "has_damage" },
        program_advances = {
            { order = 12, code_run = { chip = spreaders.spreader, count = 3 } },
        },
        action = make_burst_action("h-burst/action", 5),
    },
    ["z-ball"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 13, code_run = { chip = bombs.cannball, count = 3 } },
        },
        action = make_zeta_action("z-ball/action", 4),
    },
    ["z-raton1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 14, code_run = { chip = ranged.ratton1, count = 3 } },
        },
        action = make_zeta_action("z-raton1/action", 5),
    },
    ["z-raton2"] = {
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
        program_advances = {
            { order = 15, code_run = { chip = ranged.ratton2, count = 3 } },
        },
        action = make_zeta_action("z-raton2/action", 6),
    },
    ["z-raton3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 16, code_run = { chip = ranged.ratton3, count = 3 } },
        },
        action = make_zeta_action("z-raton3/action", 7),
    },

    -- -------------------------------------------------------------------------
    -- 8 Omega 5-Chip Code-Run PAs (`280..287`, `order = 1..8` FIRST!)
    -- -------------------------------------------------------------------------
    ["o-canon1"] = {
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
        program_advances = {
            { order = 1, code_run = { chip = cannons.cannon, count = 5 } },
        },
        action = make_omega_action("o-canon1/action", 1),
    },
    ["o-canon2"] = {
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
        program_advances = {
            { order = 2, code_run = { chip = cannons.hicannon, count = 5 } },
        },
        action = make_omega_action("o-canon2/action", 2),
    },
    ["o-canon3"] = {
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
        program_advances = {
            { order = 3, code_run = { chip = cannons["m-cannon"], count = 5 } },
        },
        action = make_omega_action("o-canon3/action", 3),
    },
    ["m-burst"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 110,
        flags = { "has_damage" },
        program_advances = {
            { order = 4, code_run = { chip = spreaders.spreader, count = 5 } },
        },
        action = make_burst_action("m-burst/action", 10),
    },
    ["o-ball"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 300,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 5, code_run = { chip = bombs.cannball, count = 5 } },
        },
        action = make_omega_action("o-ball/action", 4),
    },
    ["o-raton1"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 70,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 6, code_run = { chip = ranged.ratton1, count = 5 } },
        },
        action = make_omega_action("o-raton1/action", 5),
    },
    ["o-raton2"] = {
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
        program_advances = {
            { order = 7, code_run = { chip = ranged.ratton2, count = 5 } },
        },
        action = make_omega_action("o-raton2/action", 6),
    },
    ["o-raton3"] = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 90,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 8, code_run = { chip = ranged.ratton3, count = 5 } },
        },
        action = make_omega_action("o-raton3/action", 7),
    },

    -- -------------------------------------------------------------------------
    -- 16 Multi-Chip Sequence PAs (`288..303`, `order = 17..45`)
    -- -------------------------------------------------------------------------
    arrows = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 100,
        hit_param = 0,
        lockout = 20,
        flags = { "has_damage" },
        program_advances = {
            { order = 17, sequence = { ranged.doubndl, ranged.tripndl, ranged.quadndl } },
        },
        action = ARROWS_ACTION,
    },
    ultrabmb = {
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
            { order = 18, sequence = { bombs.lilbomb, bombs.crosbomb, bombs.bigbomb } },
        },
        action = ULTRABMB_ACTION,
    },
    lifesrd1 = {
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
            { order = 19, sequence = { blades.sword, blades.wideswrd, blades.longswrd } },
        },
        action = make_lifesrd_action("lifesrd1/action"),
    },
    lifesrd2 = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 20, sequence = { blades.fireswrd, blades.aquaswrd, blades.elecswrd } },
        },
        action = make_lifesrd_action("lifesrd2/action"),
    },
    lifesrd3 = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 600,
        hit_param = 0,
        lockout = 0,
        flags = { "has_damage" },
        program_advances = {
            { order = 21, sequence = { blades.fireblde, blades.aquablde, blades.elecblde } },
        },
        action = make_lifesrd_action("lifesrd3/action"),
    },
    punch = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 80,
        hit_param = 0,
        lockout = 20,
        flags = { "has_damage" },
        program_advances = {
            { order = 22, sequence = { punches.gutpunch, punches.coldpnch, punches.dashatk } },
        },
        action = PUNCH_PA_ACTION,
    },
    curse = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 500,
        hit_param = 0,
        lockout = 20,
        flags = { "has_damage" },
        program_advances = {
            { order = 23, sequence = { ranged.crsshld1, ranged.crsshld2, ranged.crsshld3 } },
        },
        action = CURSE_ACTION,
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
            { order = 24, sequence = { fields.timebom1, fields.timebom2, fields.timebom3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(TIMEBOM_PLUS_CTRL, user, spec)
        end,
    },
    hvystamp = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 800,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 25, sequence = { waves.quake1, waves.quake2, waves.quake3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(HVYSTAMP_CTRL, user, spec)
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
            { order = 26, sequence = { supports.poismask, supports.poisface, supports.anubis } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(POISPHAR_CTRL, user, spec)
        end,
    },
    gater = {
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
            { order = 27, sequence = { supports.wind, supports.fan, navis.gateman } },
            { order = 28, sequence = { supports.wind, supports.fan, navis.gatemanv2 } },
            { order = 29, sequence = { supports.wind, supports.fan, navis.gatemanv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GATER_CTRL, user, spec)
        end,
    },
    gtsshoot = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = 400,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 30, sequence = { fields.guard, punches.dashatk, navis.gutsman } },
            { order = 31, sequence = { fields.guard, punches.dashatk, navis.gutsmanv2 } },
            { order = 32, sequence = { fields.guard, punches.dashatk, navis.gutsmanv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(GTSSHOOT_CTRL, user, spec)
        end,
    },
    bigheart = {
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
            { order = 33, sequence = { supports.holypanl, supports.recov300, navis.roll } },
            { order = 34, sequence = { supports.holypanl, supports.recov300, navis.rollv2 } },
            { order = 35, sequence = { supports.holypanl, supports.recov300, navis.rollv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BIGHEART_CTRL, user, spec)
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
            { order = 36, sequence = { bodies.dropdown, bodies.antidmg, navis.shadoman } },
            { order = 37, sequence = { bodies.dropdown, bodies.antidmg, navis.shadomnv2 } },
            { order = 38, sequence = { bodies.dropdown, bodies.antidmg, navis.shadomnv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(BODYGRD_CTRL, user, spec)
        end,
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
            { order = 39, sequence = { blades.custswrd, blades.varswrd, navis.protoman } },
            { order = 40, sequence = { blades.custswrd, blades.varswrd, navis.protomnv2 } },
            { order = 41, sequence = { blades.custswrd, blades.varswrd, navis.protomnv3 } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(HERO_CTRL, user, spec)
        end,
    },
    darkness = {
        codes = PA_CODES,
        element = "null",
        family = "program_advance",
        class = "program_advance",
        rarity = 0,
        mb = 99,
        damage = darkness_damage,
        hit_param = 0,
        lockout = 0,
        flags = { "dimming", "has_damage" },
        program_advances = {
            { order = 42, sequence = { navis.bassv3, bodies.antinavi, navis.firegspl } },
            { order = 43, sequence = { navis.bassv3, bodies.antinavi, navis.aquagspl } },
            { order = 44, sequence = { navis.bassv3, bodies.antinavi, navis.elecgspl } },
            { order = 45, sequence = { navis.bassv3, bodies.antinavi, navis.woodgspl } },
        },
        dimming = function(user: Object, spec: DimmingChipSpec): Object?
            return dim_spawn(DARKNESS_CTRL, user, spec)
        end,
    },
}

return chips
