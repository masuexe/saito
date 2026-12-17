--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- The cannons' action 0x0B (lib/cannon), its variants 4 to 6: the cannon in palettes 0 to 2 (attachment rows 0
-- to 2 by 0x080EB9B4, the Cannons'), the GigaCan's shot (projectile row 12 by 0x080EB9BB), and the GigaCan's
-- afterimages (0x080EB8BE).

local attachment = require("../objects/attachment")
local boost = require("./atk-10")
local cannon_lib = require("../lib/cannon")
local cannons = require("./cannon")
local collision = require("../rules/collision")
local projectile = require("../objects/projectile")
local sparks = require("../lib/sparks")
local cannon_sprite = asset.sprite("cannon")

-- Their cannons (attachment rows 0 to 2: 0c-01 in palettes 0 to 2).
local GIGACAN1_ARM = attachment.look { sprite = cannon_sprite, palette = 0 }
local GIGACAN2_ARM = attachment.look { sprite = cannon_sprite, palette = 1 }
local GIGACAN3_ARM = attachment.look { sprite = cannon_sprite, palette = 2 }

-- The GigaCan's shot (projectile row 12, action 0x0B's variants 4 to 6): it knocks back (hit modifier 9), with the
-- blast spark.
local SHOT = projectile.variant {
    id = "gigacan/shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 9,
    element = "null",
    spark = sparks.blast,
}

local gigacan1: Chip = {
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 300,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 9, sequence = { boost["atk-10"], cannons.cannon, cannons.cannon } } },
    action = cannon_lib.action { id = "gigacan1/action", arm = GIGACAN1_ARM, shot = SHOT, afterimages = true },
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

local gigacan2: Chip = {
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 400,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 10, sequence = { boost["atk-10"], cannons.hicannon, cannons.hicannon } } },
    action = cannon_lib.action { id = "gigacan2/action", arm = GIGACAN2_ARM, shot = SHOT, afterimages = true },
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

local gigacan3: Chip = {
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 500,
    hit_param = 40,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 11, sequence = { boost["atk-10"], cannons["m-cannon"], cannons["m-cannon"] } } },
    action = cannon_lib.action { id = "gigacan3/action", arm = GIGACAN3_ARM, shot = SHOT, afterimages = true },
    auto_battle = { class = "into_reach", range = "ahead_in_row" },
}

return { gigacan1 = gigacan1, gigacan2 = gigacan2, gigacan3 = gigacan3 }
