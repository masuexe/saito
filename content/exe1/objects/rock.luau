--!strict
-- NetBattle's two Atk25 variants (AREE 0x080735DC, AREJ 0x08073338).
-- Both block either player's shots and steps, regardless of panel ownership.
local collision = require("../rules/collision")
local ROCK = asset.sprite("rock")
local BREAK = asset.sound("rock-break")
local RISE = asset.sound("fade")
local LIFETIME = 6000

local debris = new.kind {
    id = "rock/debris",
    pool = "effect",
    update = function(me: Object)
        if me.lifecycle == "init" then
            me.sprite:load(ROCK)
            me.sprite:set_animation(me.anim)
            me.visible = true
            me:set_lifecycle("update")
        end
        local p, v = me.pos, me.vel
        me.pos = Vec3.new(p.x + v.x, p.y, p.z + v.z)
        me.vel = Vec3.new(v.x, 0, v.z - 0x4000)
        if me.pos.z < 0 then
            me:free()
        end
    end,
}

local function shatter(me: Object)
    for dir = -1, 1, 2 do
        local piece = battle.spawn(debris, me.pos)
        if piece then
            piece.anim = if dir == 1 then 2 else 3
            piece.vel = Vec3.px(dir * 2, 0, 3)
        end
    end
    battle.play_sound(BREAK)
    me:destroy()
end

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
            me.sprite:set_animation(if me.max_hp == 1 then 4 else 6)
            me:setup_collision(collision.obstacle_self, collision.rock_target, 0)
            me.collision.self_damage = 0
            me.timer = LIFETIME
        else
            me.collision:remove()
            me.timer -= 1
            if me.timer == 0 or not field.solid(me.panel_x, me.panel_y)
                or bit32.btest(me.collision.hit_flags, 2) or me:take_damage(2) < 0 then
                shatter(me)
                return
            end
        end
        me.collision:present()
    end,
}

return { kind = kind }
