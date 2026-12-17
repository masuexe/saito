--!strict
-- EXE4.5 Program Advance recipes from BR4J list 2 (0x08021DB0).
-- A shot along the row that bursts five times where it hits. The shared H-Burst (@exelib/h_burst: EXE4's
-- action 0x71, 0x080EE93A, and its shot, attack object #0x9E, 0x080E0B46) with EXE4's look: the navi aims in
-- its animation 14, holding the Spreader's gun (attachment row 0x0A) as the spreaders hold theirs
-- (./spreader/spreader), with the spreaders' sound (0x8D); the shot's probe of no type (row 0), its bursts an
-- attack hitting navis with no status and hit modifier 0 (0x080E0C4C), their explosions effect row 0x68
-- (0x080E1698: 14-04, animation 0 in palette 2). Its bursts: the shot's init reads them from 0x080E0B44 (5,
-- 10) at its parameter word, the chip's, 0: 5.

local action = require("@exelib/h_burst/action")
local attachment = require("../objects/attachment")
local bombs = require("./energbom")
local burst = require("@exelib/h_burst/burst")
local collision = require("../rules/collision")
local spreader = require("./spreader/spreader")
local spreaders = require("./spreader")
local pink_flash_sprite = asset.sprite("pink-flash")
local spreader_sprite = asset.sprite("spreader")

local SHOT = burst.make_kind("h-burst/burst", {
    probe = collision.nothing,
    is = collision.attack,
    hits = collision.hits_navis,
    explosion = new.effect { sprite = pink_flash_sprite, anim = 0, palette = 2, steps = 10 },
})

local LOOK: HyperBurstLook = {
    spreader = attachment.look { sprite = spreader_sprite, palette = 0 },
    hold = spreader.hold,
    slot = "related",
    sound = asset.sound("spreader"),
    burst = SHOT,
    anim = 14,
}

local chip: Chip = {
    action = action.action({ id = "h-burst/action", bursts = 5 }, LOOK),
    codes = { "A" },
    element = "null",
    family = "program_advance",
    class = "program_advance",
    rarity = 0,
    mb = 5,
    damage = 100,
    hit_param = 10,
    lockout = 0,
    flags = { "has_damage" },
    program_advances = { { order = 33, sequence = { bombs.energbom, bombs.megenbom, spreaders.spreader } } },
    auto_battle = { class = "behind_target" },
}

return { ["h-burst"] = chip }
