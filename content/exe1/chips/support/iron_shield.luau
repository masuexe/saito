--!strict
-- em00atk24 (AREE 08058600) and Atk3D (AREE 08076DD8).
-- Spawns the shield on the panel in front of MegaMan (`panel_x + facing`),
-- intercepts enemy attacks there, and launches forward at 8 px/f for 100 Null.
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")
local SPRITE = asset.sprite("iron-shield")
local GUARD = asset.sound("guard")

local shield_obj = new.kind {
    id = "support/iron-shield",
    pool = "attack",
    state = { phase = "u8", timer = "u8", release = "bool" },
    update = function(me: Object)
        local s = me.state :: { phase: number, timer: number, release: boolean }
        if battle.over() then
            me:destroy()
            return
        end
        if me.lifecycle == "init" then
            if not me:create_collision() then
                me:free()
                return
            end
            me:set_coordinates_from_panel()
            me.sprite:load(SPRITE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(0)
            me.visible = true
            me:set_damage_word(100)
            s.phase = 0
            s.timer = 8
            s.release = false
            me:set_lifecycle("update")
            return
        end
        me.sprite:step()
        if s.phase == 0 then
            s.timer -= 1
            if s.timer == 0 then
                me.sprite:set_animation(1)
                me:setup_collision(collision.obstacle_self, collision.rock_target, 0)
                me.collision.self_damage = 0
                me.collision:present()
                s.phase = 1
            end
            return
        elseif s.phase == 1 then
            me.collision:remove()
            local owner = me.related1
            if me.collision.hit_flags ~= 0 then
                -- Blocked an enemy attack: detach from owner and launch forward.
                if owner and owner.active and owner.related1 == me then
                    owner.related1 = nil
                end
                me.related1 = nil
                me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
                me.collision:set_hit_effect(sparks.plain)
                s.phase = 2
            elseif s.release or not owner or not owner.active or owner.related1 ~= me then
                me.sprite:set_animation(2)
                s.phase = 3
                s.timer = 8
                return
            else
                me.collision:present()
                return
            end
        elseif s.phase == 2 then
            me.collision:remove()
            if me.collision.hit_flags ~= 0 then
                me:hit_spark()
                me.sprite:set_animation(2)
                s.phase = 3
                s.timer = 8
                return
            end
        else
            s.timer -= 1
            if s.timer == 0 then
                local owner = me.related1
                if owner and owner.active and owner.related1 == me then
                    owner.related1 = nil
                end
                me:destroy()
            end
            return
        end
        -- Phase 2 flying forward at 8 px/f.
        me.pos = Vec3.new(me.pos.x + me.facing * 0x08_0000, me.pos.y, me.pos.z)
        me:set_panel_from_coordinates()
        if not field.valid(me.panel_x, me.panel_y) then
            me.sprite:set_animation(2)
            s.phase = 3
            s.timer = 8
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
            local tx = me.panel_x + me.facing
            if not field.valid(tx, me.panel_y) then
                me:exit_attack()
                return
            end
            local o = battle.spawn(shield_obj, me.pos)
            if not o then
                me:exit_attack()
                return
            end
            o.panel_x, o.panel_y = tx, me.panel_y
            o.alliance, o.flip = me.alliance, me.flip
            o.related1, me.related1 = me, o
            battle.play_sound(GUARD)
            s.startup = 8
            me.step_init = 4
            return
        end
        local shield = me.related1
        if s.startup > 0 then
            s.startup -= 1
            return
        end
        if not shield or not shield.active then
            me.related1 = nil
            me:exit_attack()
            return
        end
        if not me:held("a") then
            shield.state.release = true
        end
    end,
}
