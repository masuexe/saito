--!strict
-- EXE2's guard shield visual (`0c-03` `guard-shield`, used by Guard chip and Shield/HubStyle B+Back Guard).

local common = require("@exelib/rflectr/shield")

local shield = {}

local SPRITE = asset.sprite("guard-shield")
-- AE2E `0c-03`: anims 0, 3, 6 = 7t open; anims 1, 4, 7 = 1t hold; anims 2 (7t), 5 (8t), 8 (8t) = fade.
local FADE_TICKS = 7

local made = common.make {
    id = "guard-shield",
    sound = asset.sound("shield"),
    animates_while_dimmed = true,
    runs_while_paused = false,
    hides_with_vanished_owner = false,
    side_only = true,
}

shield.kind = made.kind

function shield.look(spec: { anim: number, fade_anim: number?, fade_ticks: number? }): ReflectorShieldLook
    local anim = spec.anim
    return common.look {
        sprite = SPRITE,
        anim = anim,
        palette = 0,
        fade_anim = spec.fade_anim or anim,
        fade_ticks = spec.fade_ticks or FADE_TICKS,
    }
end

function shield.spawn(owner: Object, offset: Vec3, look: ReflectorShieldLook): Object?
    return made.spawn(owner, offset, look)
end

return shield
