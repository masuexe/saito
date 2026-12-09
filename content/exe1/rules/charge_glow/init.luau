--!strict
-- EXE1 charge glow effect (`00-a9`, anims 0..5).

local glow = {}

local CHARGE_GLOW = asset.sprite("charge-glow")
local CHARGE_SOUND = asset.sound("buster-charge")
local CHARGED_SOUND = asset.sound("gauge-full")

glow.kind = new.kind {
    id = "charge-glow",
    pool = "effect",
    update = function(me: Object)
        local owner = me.related1
        if not owner then
            me:set_lifecycle("destroy")
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(CHARGE_GLOW)
            me.sprite.palette = 0
            me.anim = 0
            me.sprite:set_animation(0)
            me:set_lifecycle("update")
        end
        local b = owner.charge_level or 0
        me.pos = owner.pos
        me.visible = owner.visible and b > 0
        local target_anim = if b >= 2 then 2 else 0
        if target_anim ~= me.anim then
            me.anim = target_anim
            me.sprite:set_animation(target_anim)
            if b == 1 then
                battle.play_sound(CHARGE_SOUND)
            elseif b >= 2 then
                battle.play_sound(CHARGED_SOUND)
            end
        end
        if not owner.visible then
            return
        end
        me.sprite:step()
    end,
}

return glow
