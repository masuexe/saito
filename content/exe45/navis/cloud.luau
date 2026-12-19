--!strict
-- BR4J 0800E9D4. Controller 3 gets one cloud at level zero. The patrol
-- (actor 33) and its contact attack (6A) share one lifetime here.
local collision = require("../rules/collision")
local statuses = require("../rules/status")
local regions = require("@exelib/regions")
local sprite = asset.sprite("thunder-cloud")

-- 080884E0, starting at index 4. Only the four corners snap to center.
local path = { {1,1}, {2,1}, {3,1}, {4,1}, {5,1}, {5,2}, {5,3}, {4,3}, {3,3}, {2,3}, {1,3}, {1,2} }
local function panel(me: Object, i: number): (number, number)
    local point = path[i % 12 + 1]
    return if me.alliance == 0 then 7 - point[1] else point[1], point[2]
end

local function blocked(me: Object, i: number): boolean
    local x, y = panel(me, i)
    return bit32.btest(field.flags(x, y), 0x0380_0000)
end

type State = { index: number, goal: number, waiting: boolean }
local speed = 0x1_0000

-- 08088410 chooses a velocity just once per leg, including a reversal.
local function aim(me: Object, s: State, goal: number)
    s.goal = goal % 12
    local x, y = field.center(panel(me, s.goal))
    me.vel = Vec3.new(math.sign(x - me.pos.x) * speed, math.sign(y - me.pos.y) * speed, 0)
end

-- 08088334 / 08088368 / 08088392. Retreat to the last waypoint when
-- blocked. If that too is occupied, continue back to its predecessor.
local function patrol(me: Object, s: State)
    local ahead = s.index + 1
    local obstacle = blocked(me, ahead)
    if s.waiting then
        if not obstacle then
            s.waiting = false
            aim(me, s, ahead)
        elseif blocked(me, s.index) then
            s.index = (s.index + 11) % 12
            s.waiting = false
            aim(me, s, s.index)
        end
        return
    end
    local returning = s.goal == s.index
    if not returning and obstacle then
        aim(me, s, s.index)
        return
    end
    local x, y = field.center(panel(me, s.goal))
    local p = me.pos
    if math.abs(x - p.x) > speed or math.abs(y - p.y) > speed then
        me.pos = Vec3.new(p.x + me.vel.x, p.y + me.vel.y, 0)
        return
    end
    if returning or (s.goal % 6 == 0 or s.goal % 6 == 4) then
        me.pos = Vec3.new(x, y, 0)
    end
    s.index = s.goal
    if returning and obstacle and not blocked(me, s.index) then
        s.waiting = true
    else
        aim(me, s, s.index + 1)
    end
end

local cloud = new.kind {
    id = "operator/thunder-cloud",
    pool = "attack",
    state = { index = "u8", goal = "u8", waiting = "bool" },
    update = function(me: Object)
        local s = me.state :: State
        if me.lifecycle == "init" then
            me.sprite:load(sprite)
            me.sprite.shadow = "ground"
            me.sprite:set_flip(me.alliance)
            me.anim, me.anim_loaded = 0, 0xFF
            me.visible = true
            s.index = 4
            me.panel_x, me.panel_y = panel(me, s.index)
            me:set_coordinates_from_panel()
            aim(me, s, 5)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.attack, collision.hits_navis, 0)
            me.collision.status_base = statuses.paralyze_90
            me.timer = 0
            me:set_lifecycle("update")
        elseif me.lifecycle == "update" and battle.over() then
            me.collision:remove()
            me.collision:set_region(nil)
            me:destroy()
            return
        elseif me.lifecycle ~= "update" then
            me:destroy()
            return
        elseif battle.fighting() then
            me.run_while_paused = false
            local c = me.collision
            c:remove()
            me:hit_spark()
            if c.hit_flags ~= 0 then c:set_region(nil) end
            -- 080A1820 re-arms on a panel change or 100 ticks in place.
            -- 080A17EA still reaches the timer at 080A1834 during dimming.
            me.timer += 1
            if not battle.dimmed() then
                local x, y = me.panel_x, me.panel_y
                patrol(me, s)
                me:set_panel_from_coordinates()
                me:update_collision_panels()
                if me.panel_x ~= x or me.panel_y ~= y then me.timer = 100 end
            end
            if me.timer >= 100 then
                c:set_region(regions.single)
                me.timer = 1
            end
            c:present()
        end
        if not battle.dimmed() then me:update_sprite() end
    end,
}

local function spawn(owner: Object)
    local o = battle.spawn(cloud)
    if o then
        o.alliance = owner.alliance
        o.run_while_paused, o.run_while_dimmed = true, true
        o:set_damage_word(0)
    end
end

return { spawn = spawn }
