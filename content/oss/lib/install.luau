--!strict
-- Dim04 waits 12 + 8 ticks, starts Fx00[44] (12 visible ticks) and
-- holds for 40 ticks. Timed PAs take effect on the flash itself.
local dimming = require("@exelib/dimming")
local FLASH = asset.sprite("max-mode")
local PRE_FLASH = 12 + 8

return function(apply: (Object, Object) -> (), on_flash: ((Object, Object) -> ())?): (Object) -> ()
    return dimming.phases {
        name = "Dim04",
        effect = function(me: Object)
            local user = me.related1
            if not user or not user.active or user.hp == 0 then
                dimming.done(me)
                return
            end
            if me.phase_init == 0 then
                me.timer = 0
                me.phase_init = 4
            end
            me.timer += 1
            if me.timer == PRE_FLASH then
                me.sprite:load(FLASH)
                me.sprite.shadow = "with_sprite"
                me.sprite:set_flip(me.alliance)
                me.sprite:set_animation(0)
                me.pos = user.pos
                me.visible = true
                if on_flash then
                    on_flash(user, me)
                end
            elseif me.timer > PRE_FLASH and me.timer < PRE_FLASH + 12 then
                me.sprite:step()
            elseif me.timer == PRE_FLASH + 12 then
                me.visible = false
            end
            if me.timer == PRE_FLASH + 40 then
                me.visible = false
                apply(user, me)
                dimming.done(me)
            end
        end,
    }
end
