--!strict
-- em00atk24 and Atk3D. The guard's own hit report launches the shield,
-- so being hit during startup or by a guard breaker cannot reflect it.
local attachment = require("@exelib/attachment")
local obj_attachment = require("../../objects/attachment")
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")
local SPRITE = asset.sprite("iron-shield")
local SHIELD = attachment.look { sprite = SPRITE, palette = 0 }
local GUARD = asset.sound("guard")

local flying = new.kind {
    id = "support/iron-shield",
    pool = "attack",
    update = function(me: Object)
        if battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me.sprite:load(SPRITE)
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(1)
            me.visible = true
            me:set_damage_word(100)
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(sparks.plain)
            me:set_lifecycle("update")
        else
            me.collision:remove()
            if me.collision.hit_flags ~= 0 then
                me:hit_spark()
                me:destroy()
                return
            end
            me.sprite:step()
        end
        me.pos = Vec3.new(me.pos.x + me.facing * 0x08_0000, me.pos.y, me.pos.z)
        me:set_panel_from_coordinates()
        if not field.valid(me.panel_x, me.panel_y) then
            me:destroy()
            return
        end
        me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
        me.collision:present()
    end,
}

return new.action {
    id = "ironshld",
    state = { startup = "u8" },
    update = function(me: Object, s: { startup: number })
        if me.step_init == 0 then
            me:set_animation(1)
            me:set_status("using_action", true)
            attachment.attach(obj_attachment.kind, me, SHIELD, "related", { anim = 0 })
            battle.play_sound(GUARD)
            s.startup = 8
            me.step_init = 4
            return
        end
        if s.startup > 0 then
            s.startup -= 1
            if s.startup == 0 then
                me:set_status("guard", true)
            end
            return
        end
        if me.collision.guard_dirs ~= 0 then
            local o = battle.spawn(flying, me.pos)
            if o then
                o.alliance, o.flip = me.alliance, me.flip
            end
        elseif me:held("a") and me.related1 and me:status("guard") then
            return
        end
        me:set_status("guard", false)
        me.related1 = nil
        me:exit_attack()
    end,
}
