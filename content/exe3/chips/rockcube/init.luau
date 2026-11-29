--!strict
-- EXE3 RockCube (0x08D): places a 200-HP RockCube obstacle on the panel ahead.

local collision = require("../rules/collision")
local common_cube = require("@exelib/rockcube/cube")
local common_debris = require("@exelib/rock/debris")
local common_rock = require("@exelib/rock")
local sparks = require("../lib/sparks")

local CUBE_SPRITE = asset.sprite("rockcube-obj") -- A6BE 10-08 anim 2, SFX 0x93 / 0x76
local DEBRIS_SPRITE = asset.sprite("dust")
local SMALL_PUFF_SPRITE = asset.sprite("small-puff")
local PUFF_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 16 }
local DUST_FX = new.effect { sprite = SMALL_PUFF_SPRITE, anim = 1, palette = 0, steps = 16 }

local DEBRIS = common_debris.make_kind("rockcube/debris", DEBRIS_SPRITE, DUST_FX)

local ROCK = common_rock.make {
    id = "rockcube/rock",
    sprite = CUBE_SPRITE,
    reloads_anim = false,
    debris = DEBRIS,
    effects = { puff = PUFF_FX, dust = DUST_FX },
    spark = sparks.breaking,
    is = collision.navi,
    hits = collision.navi_target,
    leaves_by_hp = true,
    crush = "destroys",
}

local CUBE_VARIANT = common_rock.variant {
    anim = 2,
    hp = 200,
    element = "null",
    debris_palette = 0,
    break_sound = asset.sound("hit-bomb"),
    identity = nil,
}

local CONTROLLER = common_cube.make {
    id = "rockcube/controller",
    spawn_rock = ROCK.spawn,
    place_sound = asset.sound("fade"),
    side_only = true,
}

local rockcube: Chip = {
    codes = { "A", "C", "E", "H", "R", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 9,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = CONTROLLER.places { variant = CUBE_VARIANT, class = 0, entrance = "instant" },
}

return { rockcube = rockcube }
