--!strict
-- EXE1 shared Cannon action (`@exelib/cannon_action`).

local attachment = require("@exelib/attachment")
local cannon_action = require("@exelib/cannon_action")
local obj_attachment = require("../objects/attachment")
local projectile = require("./projectile")
local effects = require("./effects")

local function attach_arm(owner: Object, look: any, which: Slot, anim: number): Object?
    return attachment.attach(obj_attachment.kind, owner, look, which, { anim = anim })
end

local cannon = cannon_action.make {
    raise_anim = 8,
    lower_anim = 9,
    attach = attach_arm,
    spawn_shot = projectile.spawn,
    fire_sound = asset.sound("cannon"),
    muzzle_flash = effects.muzzle_flash,
    drop_arm_early = true,
}

local CANNON = asset.sprite("cannon")

function cannon.arm_look(palette: number): AttachmentLook
    return attachment.look { sprite = CANNON, palette = palette, attach_point = 7 }
end

return cannon
