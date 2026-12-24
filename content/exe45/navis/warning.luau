--!strict
-- BR4J effect 83. 080B41AC marks one panel, 080B41DA a region.
-- The AI sees this independently of the visible floor highlight.
-- Pool 4 defaults to flags 19 at 08002C8E. 080B4190 decrements even during dimming.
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
local marked = marker("operator/panel-warning", 0)

-- Region 1 is a single panel, 4 a vertical three-panel strip, 6 three ahead,
-- 8 the forward row, F a 3x3.
local function panel(me: Object, x: number, y: number, ticks: number, region: number?)
    if x < 1 or x > 6 or not field.valid(x, y) then return end
    local px, py = field.center(x, y)
    local w = battle.spawn(marked, Vec3.new(px, py, 0))
    if w then
        w.alliance, w.timer = me.alliance, ticks
        w.timer2 = region or 1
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
    for _, w in battle.objects_of(marked) do
        if w.alliance ~= ignore_side then
            local region = w.timer2
            local dx, dy = math.abs(w.panel_x - x), math.abs(w.panel_y - y)
            if region == 6 then
                local ahead = (x - w.panel_x) * (1 - 2 * w.alliance)
                if dy == 0 and ahead >= 0 and ahead <= 2 then return true end
            elseif region == 8 then
                if dy == 0 and (x - w.panel_x) * (1 - 2 * w.alliance) >= 0 then return true end
            elseif dx <= (if region == 0xF then 1 else 0) and dy <= (if region == 1 then 0 else 1) then
                return true
            end
        end
    end
    for _, w in battle.objects_of(aqua) do
        if w.alliance ~= ignore_side and w.panel_y == y and (w.panel_x == x or w.panel_x + w.facing == x) then
            return true
        end
    end
    return false
end

return { panel = panel, splash = splash, warned = warned }
