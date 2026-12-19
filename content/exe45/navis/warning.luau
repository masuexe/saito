--!strict
-- BR4J effect 83. 080B41AC marks one panel, 080B41DA a region.
-- The AI sees this independently of the visible floor highlight.
local function marker(id: string, ticks: number): Kind
    return new.kind {
        id = id,
        pool = "effect",
        update = function(me: Object)
            if me.lifecycle == "init" then
                me:set_panel_from_coordinates()
                if ticks > 0 then me.timer = ticks end
                me:set_lifecycle("update")
            elseif me.timer == 0 or me.lifecycle ~= "update" then
                me:free()
            else
                me.timer -= 1
            end
        end,
    }
end

local aqua = marker("operator/aqua-warning", 20)
local single = marker("operator/panel-warning", 0)

local function panel(me: Object, x: number, y: number, ticks: number)
    local px, py = field.center(x, y)
    local w = battle.spawn(single, Vec3.new(px, py, 0))
    if w then
        w.alliance, w.timer = me.alliance, ticks
    end
end

local function splash(me: Object)
    local w = battle.spawn(aqua, me.pos)
    if w then
        w.alliance, w.flip = me.alliance, me.flip
    end
end

-- 080255E8 ignores friendly warnings. Step candidates reject either side.
local function warned(x: number, y: number, ignore_side: number?): boolean
    for _, w in battle.objects_of(single) do
        if w.alliance ~= ignore_side and w.panel_y == y and w.panel_x == x then return true end
    end
    for _, w in battle.objects_of(aqua) do
        if w.alliance ~= ignore_side and w.panel_y == y and (w.panel_x == x or w.panel_x + w.facing == x) then
            return true
        end
    end
    return false
end

return { panel = panel, splash = splash, warned = warned }
