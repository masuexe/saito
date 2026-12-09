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
    raise_anim = 6,
    lower_anim = 0,
    attach = attach_arm,
    spawn_shot = projectile.spawn,
    fire_sound = asset.sound("cannon"),
    muzzle_flash = effects.muzzle_flash,
    drop_arm_early = true,
}

cannon.arm_look = attachment.look {
    sprite = asset.sprite("cannon"),
    palette = 0,
    attach_point = 7,
}

return cannon
