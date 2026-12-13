--!strict
-- Act00_Chip06 (AREE 08057B58). The shield flashes on a block.
local attachment = require("@exelib/attachment")
local obj_attachment = require("../../objects/attachment")
local SHIELD = attachment.look { sprite = asset.sprite("metguard"), palette = 0 }
local GUARD = asset.sound("guard")

local START = 8
local HOLD = 180
local LOWER = 8

return new.action {
    id = "metguard",
    state = { timer = "u8", flash = "u8", closing = "u8" },
    update = function(me: Object, s: { timer: number, flash: number, closing: number })
        if me.step_init == 0 then
            me:set_animation(1)
            me:set_status("using_action", true)
            attachment.attach(obj_attachment.kind, me, SHIELD, "related", { anim = 0, own_white = true })
            battle.play_sound(GUARD)
            s.timer, s.flash, s.closing = 0, 0, 0
            me.step_init = 4
            return
        end
        local shield = me.related1
        if s.closing > 0 then
            s.closing -= 1
            if s.closing == 0 then
                me.related1 = nil
                me:exit_attack()
            end
            return
        end
        s.timer += 1
        if s.timer == START then
            me:set_status("guard", true)
            if shield then
                shield:set_animation(1)
            end
        elseif s.timer > START then
            if s.timer >= START + HOLD or not (me:held("a") or me:held("b")) then
                me:set_status("guard", false)
                if shield and shield.active then
                    shield.sprite.white = false
                    shield:set_animation(2)
                    s.closing = LOWER
                else
                    me.related1 = nil
                    me:exit_attack()
                end
            elseif shield then
                if me.collision.guard_dirs ~= 0 then
                    shield.sprite.white = true
                    s.flash = 2
                elseif s.flash > 0 then
                    s.flash -= 1
                    if s.flash == 0 then
                        shield.sprite.white = false
                    end
                end
            end
        end
    end,
}
