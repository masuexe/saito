--!strict
-- Y calls the guard action with subtype 1. Its independent cooldown
-- starts after the 15-frame recovery, regardless of the button hold.
local attachment = require("@exelib/attachment")
local obj = require("../../../objects/attachment")
local shield = attachment.look { sprite = asset.sprite("ss-shield"), palette = 0 }
local raise = asset.sound("ss-shield")
local block = asset.sound("ss-guard")

local START, ACTIVE, RECOVER = 8, 60, 15
local action = new.action {
    id = "ss-shield",
    state = { timer = "u8", sound_delay = "u8" },
    update = function(me: Object, s: { timer: number, sound_delay: number })
        if me.step_init == 0 then
            me:set_animation(1)
            me:set_status("using_action", true)
            me:set_navi_state("controllable", false)
            me:set_request("back_special", false)
            attachment.attach(obj.kind, me, shield, "related", { anim = 0 })
            battle.play_sound(raise)
            s.timer, s.sound_delay = 0, 0
            me.step_init = 4
            return
        end
        s.timer += 1
        local fx = me.related1
        if s.timer == START then
            me:set_status("guard", true)
            if fx then
                fx:set_animation(1)
            end
        elseif s.timer == START + ACTIVE then
            me:set_status("guard", false)
            if fx then
                fx:set_animation(2)
            end
        elseif s.timer >= START + ACTIVE + RECOVER then
            me.related1 = nil
            me:exit_attack(true)
            -- The engine decrements the cooldown at the end of this tick.
            me.back_special_cooldown = 81
        end
        if s.sound_delay > 0 then
            s.sound_delay -= 1
        end
        if me.collision.guard_dirs ~= 0 and s.sound_delay == 0 then
            battle.play_sound(block)
            s.sound_delay = 16
        end
    end,
}

return new.weapon {
    id = "ss-shield",
    charge_ticks = { 0, 0, 0, 0, 0, 0 },
    setup = function(_me: Object): Action
        return action
    end,
}
