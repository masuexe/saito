--!strict
-- EXE3 PanlGrab (0x081) & AreaGrab (0x082) dimming controller & GrabShot (A6BE `0x080F8A20` -> `0x080D6AC0`).

local collision = require("../rules/collision")
local common = require("@exelib/grab")
local sparks = require("./sparks")

return common.make {
    shot_id = "grab/shot",
    controller_id = "grab/controller",
    sprite = asset.sprite("grab-shot"),
    fall_sound = asset.sound("grab-shot-fall"),
    land_sound = asset.sound("grab-shot-land"),
    hit_effect = sparks.heavy,
    target = collision.hits_navis,
    self_type = collision.thrown,
}
