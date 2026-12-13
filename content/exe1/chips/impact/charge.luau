--!strict
local attachment = require("@exelib/attachment")
local obj_attachment = require("../../objects/attachment")
local strike = require("../../lib/strike")
local collision = require("../../rules/collision")
local sparks = require("../../lib/sparks")

local DASH = attachment.look { sprite = asset.sprite("dash"), palette = 0 }
local BURST = asset.sound("burst")
local FIRE = asset.sprite("fire-tower")
local IGNITE = asset.sound("fire-tower")

-- The body stays reserved at the origin. Only the displayed position and
-- the leading hitbox move. Dash crosses holes, actors and obstacles.
type Dash = { t: number, retreat: number }
local dash = new.action {
    id = "dash",
    state = { t = "u8", retreat = "u8" },
    update = function(me: Object, s: Dash)
        if me.step_init == 0 then
            me:set_status("using_action", true)
            me:set_animation(21)
            attachment.attach(obj_attachment.kind, me, DASH, "related", { anim = 0 })
            s.t, s.retreat = 0, 0
            me.step_init = 4
            return
        end
        s.t += 1
        if s.retreat > 0 then
            if s.t == s.retreat + 4 then
                me:set_coordinates_from_panel()
                me:set_animation(2)
            elseif s.t == s.retreat + 8 then
                me:set_status("untouchable", false)
                me:exit_attack()
            end
        elseif s.t == 24 then
            battle.play_sound(BURST)
        elseif s.t >= 28 then
            local t = s.t - 28
            if t == 0 then
                me:set_status("untouchable", true)
            else
                me.pos = Vec3.new(me.pos.x + me.facing * 0x0A_0000, me.pos.y, me.pos.z)
            end
            if t == 0 or t % 4 == 2 then
                local x = me.panel_x + (1 + (t + 2) // 4) * me.facing
                if field.valid(x, me.panel_y) then
                    strike.panel(me, x, me.panel_y, strike.power(me), 0, 2)
                else
                    me.related1 = nil
                    me:set_animation(3)
                    s.retreat = s.t
                end
            end
        end
    end,
}

-- Atk3F. The pillar remains visible after contact but stops dealing damage.
local pillar = new.kind {
    id = "impact/fire",
    pool = "attack",
    state = { hit = "bool" },
    update = function(me: Object)
        local s = me.state :: { hit: boolean }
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
            me.sprite:load(FIRE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_animation(0)
            me.sprite:set_flip(1 - me.alliance)
            me.visible = true
            me.element = 1
            me:setup_collision(collision.attack, collision.ally_and_obstacle, 2)
            me.collision:set_hit_effect(sparks.fire)
            me.timer = 0
            me:set_lifecycle("update")
        else
            me.timer += 1
            if not s.hit then
                me.collision:remove()
                if me.collision.hit_flags ~= 0 then
                    me:hit_spark()
                    s.hit = true
                end
            end
            if me.timer == 3 then
                me.sprite:set_animation(1)
            elseif me.timer == 30 then
                s.hit = true
                me.sprite:set_animation(2)
            elseif me.timer == 33 then
                me:destroy()
                return
            else
                me.sprite:step()
            end
        end
        if not s.hit then
            me.collision:present()
            field.highlight(me.panel_x, me.panel_y)
        end
    end,
}

-- AREE 08058820 / AREJ 080585C8: five offsets around the caster.
local CROSS = { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 }, { 0, 0 } }
local burn = new.action {
    id = "bodyburn",
    state = { t = "u8" },
    update = function(me: Object, s: { t: number })
        if me.step_init == 0 then
            me:set_status("using_action", true)
            me:set_animation(35)
            s.t = 0
            me.step_init = 4
            return
        end
        s.t += 1
        if s.t == 13 then
            battle.play_sound(IGNITE)
            for _, offset in CROSS do
                local x, y = me.panel_x + offset[1] * me.facing, me.panel_y + offset[2]
                if field.valid(x, y) and field.solid(x, y) then
                    local o = battle.spawn(pillar, me.pos)
                    if o then
                        o.panel_x, o.panel_y = x, y
                        o.alliance, o.flip = me.alliance, me.flip
                        o:set_damage_word(strike.power(me))
                    end
                end
            end
        elseif s.t == 43 then
            me:exit_attack()
        end
    end,
}

return { dash = dash, burn = burn }
