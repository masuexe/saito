--!strict
-- EXE3's guard shield visual (Shield & Reflect B+Left specials).

local common = require("@exelib/rflectr/shield")

local shield = {}

local SPRITE = asset.sprite("reflector-shield")
-- A6BE 0c-03 anims 1, 3, 5 = 15t [END] fade.
local FADE_TICKS = 15

local made = common.make {
    id = "guard-shield",
    sound = asset.sound("shield"),
    animates_while_dimmed = true,
    runs_while_paused = false,
    runs_while_dimmed = false,
    hides_with_vanished_owner = false,
    mirror_owner_visibility = true,
    side_only = true,
}

shield.kind = made.kind

function shield.look(spec: { anim: number, fade_anim: number? }): ReflectorShieldLook
    local anim = spec.anim
    return common.look {
        sprite = SPRITE,
        anim = anim,
        palette = 0,
        fade_anim = spec.fade_anim or anim,
        fade_ticks = FADE_TICKS,
    }
end

function shield.spawn(owner: Object, offset: Vec3, look: ReflectorShieldLook): Object?
    return made.spawn(owner, offset, look)
end

return shield
