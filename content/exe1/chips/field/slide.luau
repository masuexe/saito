--!strict
-- Atk25 and Atk1E move 4 pixels per tick. At a panel boundary the
-- object either arrives, continues (ice), or meets a body or hole.
local strike = require("../../lib/strike")
local slide = {}

function slide.push(me: Object, s: SlideState)
    if s.distance ~= 0 then
        return
    end
    local hit = me.collision.hit_flags
    if bit32.btest(hit, 0xC00) then
        s.direction = if bit32.btest(hit, 0x400) then 1 else -1
        s.distance = 10
    end
end

function slide.move(me: Object, s: SlideState, cube: boolean, ice: boolean): boolean
    if s.distance == 0 then
        return true
    end
    local dir = s.direction
    s.distance -= 1
    me.pos = Vec3.new(me.pos.x + dir * 0x04_0000, me.pos.y, 0)
    if s.distance == 5 then
        local x, y = me.panel_x + dir, me.panel_y
        if not field.valid(x, y) or not field.solid(x, y) then
            return false
        end
        if strike.occupied(x, y) then
            if cube then
                -- The side that pushed the cube scores the hit.
                me.alliance = if dir == 1 then 0 else 1
                strike.panel(me, x, y, 200, 0, 2)
            end
            return false
        end
        me.panel_x, me.collision.panel_x = x, x
    elseif s.distance == 0 and ice then
        s.distance = 10
    end
    return true
end

return slide
