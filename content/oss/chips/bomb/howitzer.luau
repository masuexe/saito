--!strict
-- Atk1B. The ball first hits the occupant, then checks whether a hole
-- can be made on the following tick.
local collision = require("../../rules/collision")
local strike = require("../../lib/strike")
local BALL = asset.sprite("iron-ball")
local CRACK = asset.sound("panel-crack")
local DUST = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }

local ball = new.kind {
    id = "bomb/howitzer",
    pool = "attack",
    update = function(me: Object)
        if battle.over() then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.timer = 0
            me:set_lifecycle("update")
            return
        end
        me.timer += 1
        if me.timer == 7 then
            me.sprite:load(BALL)
            me.sprite:set_animation(0)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.visible = true
            me.pos = Vec3.new(me.pos.x - 0x04_0000 * me.facing, me.pos.y, 0x30_0000)
            me.vel = Vec3.new(0x02_C000 * me.facing, 0, 0x02_8000)
        elseif me.timer > 7 then
            local x, y = me.panel_x, me.panel_y
            if not me.visible then
                if field.valid(x, y) then
                    if field.break_empty(x, y) then
                        battle.play_sound(CRACK)
                    end
                    strike.effect(x, y, DUST, me.alliance)
                end
                me:free()
                return
            end
            me.vel = Vec3.new(me.vel.x, 0, me.vel.z - 0x2800)
            me.pos = Vec3.new(me.pos.x + me.vel.x, me.pos.y, me.pos.z + me.vel.z)
            if me.pos.z <= 0 then
                me.visible = false
                strike.panel(me, x, y, me.damage, 0, 2, collision.breaking)
            end
        end
    end,
}

return function(user: Object): Object?
    local x = user.panel_x + 3 * user.facing
    local o = battle.spawn(ball, user.pos)
    if o then
        o.panel_x, o.panel_y = x, user.panel_y
    end
    return o
end
