--!strict
-- EXE2 Cannon family action (AE2E `em00atk[2]` `0x080865EC..0x08086694`).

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
    drop_arm_early = false,
}
