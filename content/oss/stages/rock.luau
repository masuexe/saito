--!strict
-- Both block either player's shots and steps, regardless of panel ownership.
local collision = require("../rules/collision")
local ROCK = asset.sprite("rock")
local shatter = require("../lib/shatter")
local RISE = asset.sound("fade")
local LIFETIME = 6000

local kind: Kind
kind = new.kind {
    id = "rock",
    pool = "attack",
    place = function(spec: PlaceSpec): Object?
        local x, y = spec.panel_x, spec.panel_y
        local cx, cy = field.center(x, y)
        local o = battle.spawn(kind, Vec3.new(cx, cy, 0))
        if o then
            o.hp = assert(spec.hp)
            o.max_hp = o.hp
            o.panel_x, o.panel_y = x, y
            o.alliance = assert(field.panel(x, y)).alliance
            o.run_while_paused = true
        end
        return o
    end,
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(ROCK)
            me.sprite.shadow = "ground"
            me.sprite:set_animation(0)
            me.visible = true
            battle.play_sound(RISE)
            me:set_lifecycle("update")
        end
        if not me.has_collision then
            me.sprite:step()
            if me.sprite.steps < 13 then
                return
            end
            if not me:create_collision() then
                me:free()
                return
            end
            me.run_while_paused = false
            -- B6XJ OV9 0x021AC26C: Atk25 obstacles set obj+0x26=1 so dimmed attacks damage/shatter them live.
            me.run_while_dimmed = true
            me.sprite:set_animation(if me.max_hp == 1 then 4 else 6)
            me:setup_collision(collision.obstacle_self, collision.rock_target, 0)
            me.collision.self_damage = 0
            me.timer = LIFETIME
        else
            me.collision:remove()
            if battle.dimmed() then
                if bit32.btest(me.collision.hit_flags, 2) or me:take_damage(2) < 0 then
                    shatter(me, false, if me.max_hp == 1 then 3 else 4, true)
                    return
                end
                me.collision:present()
                return
            end
            me.timer -= 1
            if me.timer == 0 or not field.solid(me.panel_x, me.panel_y)
                or bit32.btest(me.collision.hit_flags, 2) or me:take_damage(2) < 0 then
                shatter(me, false, if me.max_hp == 1 then 3 else 4)
                return
            end
        end
        me.collision:present()
    end,
}

return { kind = kind }
