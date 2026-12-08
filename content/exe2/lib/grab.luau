--!strict
-- EXE2 PanlGrab (Chip 130) & AreaGrab (Chip 131) dimming controller & GrabShot (`0c-0e` `summon-seed`, `0:8L` -> `1:20E`).

local collision = require("../rules/collision")
local common = require("@exelib/grab")
local sparks = require("./sparks")

return common.make {
    shot_id = "grab/shot",
    controller_id = "grab/controller",
    sprite = asset.sprite("summon-seed"),
    fall_sound = asset.sound("summon-seed"), -- AE2E `Atk09` (`0x080A68A0`): SFX `0x78`
    land_sound = asset.sound("panlout-swing"), -- AE2E `Atk09` (`0x080A6900`): SFX `0x79`
    hit_effect = sparks.heavy,
    target = collision.hits_navis,
    self_type = collision.thrown,
}
