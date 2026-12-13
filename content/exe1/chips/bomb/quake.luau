--!strict
-- Atk23 (AREE 08072FE8 / AREJ 08072D44). The capsule opens at the top of
-- the target panel, then the boulder unfolds before the six-tick drop.
local regions = require("@exelib/regions")
local collision = require("../../rules/collision")
local hitbox = require("../../lib/hitbox")
local sparks = require("../../lib/sparks")
local blast = require("./blast")

local CAPSULE = asset.sprite("quake-capsule")
local BOULDER = asset.sprite("quake-boulder")
local IMPACT = asset.sound("gutsman-smash")
local PUFF = new.effect { sprite = asset.sprite("warp-beam"), anim = 0, palette = 0, steps = 4 }

local RELEASE = 8
local OPEN = RELEASE + 29 -- (3 * 40 - 4) pixels at 4 px/tick
local UNFOLD = OPEN + 5
local DROP = UNFOLD + 27
local LAND = DROP + 6

local function impact(me: Object, tier: number)
    local x, y = me.panel_x, me.panel_y
    battle.play_sound(IMPACT)
    hitbox.spawn(me, {
        panel_x = x, panel_y = y, element = 0, region = regions.single,
        self_type = collision.attack, target = collision.ally_and_obstacle,
        damage = me.damage, hit_mod = 2, hit_effect = sparks.plain,
    })
    if not field.solid(x, y) then
        return
    end
    battle.shake_camera(2, 35)
    field.crack(x, y)
    -- The ROM walks 0, 4 or 8 bytes backwards in (x,y) pairs from 0807325C.
    if tier == 2 then
        blast(me, x + 1, y)
        blast(me, x - 1, y)
    end
    if tier >= 1 then
        blast(me, x, y + 1)
        blast(me, x, y - 1)
    end
end

local boulder = new.kind {
    id = "bomb/quake",
    pool = "attack",
    state = { tier = "u8" },
    update = function(me: Object)
        if battle.over() then
            me:free()
            return
        end
        if me.lifecycle == "init" then
            me.sprite:load(CAPSULE)
            me.sprite.shadow = "with_sprite"
            me.sprite:set_flip(me.alliance)
            me.sprite:set_animation(2)
            me.visible = true
            me:set_lifecycle("update")
            me.timer = 0
            return
        end
        local tier = (me.state :: { tier: number }).tier
        me.timer += 1
        local t = me.timer
        local p = me.pos
        if t == RELEASE then
            me.sprite:set_animation(3)
            me.pos = Vec3.new(p.x + me.facing * 0x04_0000, p.y, 0x30_0000)
            me.vel = Vec3.new(me.facing * 0x04_0000, 0, 29 * 0x3C00 / 2)
        elseif t == OPEN then
            if not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local cx, cy = field.center(me.panel_x, me.panel_y)
            me.pos = Vec3.new(cx, cy, 0x30_0000)
            me.sprite:set_animation(1)
        elseif t == UNFOLD then
            me.sprite:load(BOULDER)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(1 - me.alliance)
            me.sprite.palette = tier
            me.sprite:set_animation(4)
        elseif t == LAND + 1 then
            battle.effect(p, PUFF, me.alliance)
            me:free()
        else
            if t > RELEASE and t < OPEN then
                local v = me.vel
                local vz = v.z - 0x3C00
                me.vel = Vec3.new(v.x, 0, vz)
                me.pos = Vec3.new(p.x + v.x, p.y, p.z + vz)
            elseif t > DROP and t <= LAND then
                me.pos = Vec3.new(p.x, p.y, p.z - 0x08_0000)
                if t == LAND then
                    impact(me, tier)
                end
            end
            me.sprite:step()
        end
    end,
}

return function(tier: number): (Object) -> Object?
    return function(user: Object): Object?
        local o = battle.spawn(boulder, user.pos)
        if o then
            o.panel_x, o.panel_y = user.panel_x + 3 * user.facing, user.panel_y
            ;(o.state :: { tier: number }).tier = tier
        end
        return o
    end
end
