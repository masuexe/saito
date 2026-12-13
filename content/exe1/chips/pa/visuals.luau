--!strict
local visuals = {}

function visuals.fx(me: Object, effect: Effect, pos: Vec3): Object?
    local o = battle.effect(pos, effect, me.alliance)
    if o then
        o.run_while_dimmed = true
    end
    return o
end

-- +1 px ground Y and +1 px Z preserves screen (x, y - z) while strictly
-- sorting in front of the actor under slot-order tie-breaking.
function visuals.front(p: Vec3): Vec3
    return Vec3.new(p.x, p.y + 0x1_0000, p.z + 0x1_0000)
end

function visuals.arm(me: Object, effect: Effect): Object?
    return visuals.fx(me, effect, visuals.front(me.pos))
end

-- The wind and the two heroes share the same one-draw scatter.
-- High half picks a column ahead of the actor, low half picks a row.
function visuals.scatter(me: Object, effect: Effect)
    local r = battle.rng()
    local width = if me.facing == 1 then 6 - me.panel_x else me.panel_x - 1
    if width > 0 then
        local x = (if me.facing == 1 then me.panel_x + 1 else 1) + bit32.rshift(r, 16) % width
        local y = 1 + bit32.band(r, 0xFFFF) % 3
        local cx, cy = field.center(x, y)
        visuals.fx(me, effect, Vec3.new(cx, cy, 0))
    end
end

return visuals
