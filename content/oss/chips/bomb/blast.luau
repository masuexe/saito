--!strict
-- Eff04 is shared by bomb explosions and Quake splash. Each panel
-- collides once on entry and then shows the rest of the animation.
local regions = require("@exelib/regions")
local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local BLAST = new.effect { sprite = asset.sprite("bomb-blast"), anim = 0, palette = 0, steps = 28 }

return function(me: Object, x: number, y: number)
    if field.valid(x, y) and field.solid(x, y) then
        local cx, cy = field.center(x, y)
        battle.effect(Vec3.new(cx, cy, 0), BLAST)
        hitbox.spawn(me, {
            panel_x = x,
            panel_y = y,
            element = 0,
            region = regions.single,
            self_type = collision.attack,
            target = collision.ally_and_obstacle,
            damage = me.damage,
            hit_mod = 0,
        })
    end
end
