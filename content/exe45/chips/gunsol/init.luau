--!strict
-- BR4J 080B7318: 60, 90, 120 and 120 ticks of sunlight two panels ahead.
-- GunSolEX also covers the next column.

local gunsol = require("@self/gunsol")
local regions = require("@exelib/regions")
local sun_beam_ex_sprite = asset.sprite("sun-beam-ex")
local sun_beam_sprite = asset.sprite("sun-beam")

-- GunSol1 to 3's beam (0x080E7130's first sprite) in the shade and in the sun, and GunSolEX's (its second).
local BEAM: SunBeamLook = { sprite = sun_beam_sprite, palette = 0 }
local BEAM_IN_SUN: SunBeamLook = { sprite = sun_beam_sprite, palette = 2 }
local WIDE_BEAM: SunBeamLook = { sprite = sun_beam_ex_sprite, palette = 0 }
local WIDE_BEAM_IN_SUN: SunBeamLook = { sprite = sun_beam_ex_sprite, palette = 3 }

local gunsol1: Chip = {
    action = gunsol.action {
        id = "gunsol1/action",
        gun = gunsol.gun(0),
        firing_ticks = 60,
        beam = BEAM,
        beam_in_sun = BEAM_IN_SUN,
        region = regions.wide,
        columns = 1,
    },
    codes = { "A" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 15,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    megaman = "light",
    auto_battle = { class = "into_reach", range = "column_two_ahead" },
}

local gunsol2: Chip = {
    action = gunsol.action {
        id = "gunsol2/action",
        gun = gunsol.gun(3),
        firing_ticks = 90,
        beam = BEAM,
        beam_in_sun = BEAM_IN_SUN,
        region = regions.wide,
        columns = 1,
    },
    codes = { "A" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 25,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    megaman = "light",
    auto_battle = { class = "into_reach", range = "column_two_ahead" },
}

local gunsol3: Chip = {
    action = gunsol.action {
        id = "gunsol3/action",
        gun = gunsol.gun(6),
        firing_ticks = 120,
        beam = BEAM,
        beam_in_sun = BEAM_IN_SUN,
        region = regions.wide,
        columns = 1,
    },
    codes = { "A" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 35,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
    megaman = "light",
    auto_battle = { class = "into_reach", range = "column_two_ahead" },
}

local gunsolex: Chip = {
    action = gunsol.action {
        id = "gunsolex/action",
        gun = gunsol.gun(9),
        firing_ticks = 120,
        beam = WIDE_BEAM,
        beam_in_sun = WIDE_BEAM_IN_SUN,
        region = regions.wide_long,
        columns = 2,
    },
    codes = { "A" },
    element = "null",
    family = "null",
    class = "mega",
    rarity = 4,
    mb = 80,
    damage = 40,
    hit_param = 0,
    lockout = 0,
    flags = { "library" },
    megaman = "light",
    auto_battle = { class = "into_reach", range = "columns_two_and_three" },
}

return { gunsol1 = gunsol1, gunsol2 = gunsol2, gunsol3 = gunsol3, gunsolex = gunsolex }
