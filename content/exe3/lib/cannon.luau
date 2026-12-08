--!strict
-- EXE3 Cannon family action (A6BE Fam 4 `0x080B11E4..0x080B12D2`).

local anims = require("./anims")
local attachment = require("../objects/attachment")
local common = require("@exelib/cannon_action")
local projectile = require("./projectile")

return common.make {
    raise_anim = anims.CANNON_RAISE,
    lower_anim = anims.CANNON_LOWER,
    attach = attachment.attach,
    spawn_shot = projectile.spawn,
    fire_sound = asset.sound("cannon"),
    muzzle_flash = new.effect { sprite = asset.sprite("cannon"), anim = 1, palette = 0, steps = 28 },
    drop_arm_early = true,
}
