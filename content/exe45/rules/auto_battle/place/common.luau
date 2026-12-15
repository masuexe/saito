--!strict
-- Shared helpers for EXE4.5 auto-battle positioning classes.

local data = require("../data")
local navi_list = require("../../../lib/navi_list")
local panels = require("@exelib/auto_battle/panels")

export type State = {
    place_step: number,
    place_busy: boolean,
    place_ready: boolean,
    place_chip: Chip?,
    place_target: Object?,
    next_target: number,
}

export type AutoBattle = { class: string, range: string?, swings: { string }?, element_trap: boolean? }
export type Step = (navi: Object, s: State) -> ()
export type ClassDef = { [number]: Step } | Step

local common = {}

common.STANDABLE = 0x10
common.ANY_BODY = 0x0F800000
common.ENEMY_BODIES = { 0x04000000, 0x08000000 } :: { number }
common.OWN_BODIES = { 0x01800000, 0x02800000 } :: { number }

function common.start(s: State, chip: Chip, target: Object)
    s.place_chip, s.place_target = chip, target
    s.place_step = 0
    s.place_ready = false
end

function common.skip_target(s: State)
    s.next_target += 1
    if s.next_target > 1 then
        s.next_target = 0
    end
end

function common.chip_of(s: State): Chip
    return s.place_chip :: Chip
end

function common.target_of(s: State): Object
    return s.place_target :: Object
end

function common.record(chip: Chip): AutoBattle
    local r = (chip :: any).auto_battle :: AutoBattle?
    if r == nil then
        error(string.format("chip %s has no auto_battle metadata", chip.id :: string))
    end
    return r
end

function common.range_of(chip: Chip): string
    local range = common.record(chip).range
    if range == nil then
        error(string.format("%s's positioning class %s requires a reach list", chip.id :: string, common.record(chip).class))
    end
    return range
end

function common.reach(range: string): { { number } }
    local list = data.ranges[range]
    if list == nil then
        error(string.format("unknown auto_battle reach list %s", range))
    end
    return list
end

function common.reaches(navi: Object, target: Object, range: string): boolean
    local dir = panels.enemy_direction(navi)
    for _, d in common.reach(range) do
        if navi.panel_x + d[1] * dir == target.panel_x and navi.panel_y + d[2] == target.panel_y then
            return true
        end
    end
    return false
end

function common.hittable(target: Object): boolean
    return not target.has_collision
        or not (target:status("invisible") or target:status("invulnerable") or target:status("flashing"))
end

function common.move(navi: Object, x: number, y: number)
    navi:start_move_to(x, y, navi:move_lag())
end

function common.in_place(s: State)
    s.place_busy, s.place_ready = false, true
end

function common.not_ready(s: State)
    s.place_busy, s.place_ready = false, false
end

function common.wander(navi: Object)
    local x, y = panels.random_own(navi)
    common.move(navi, x, y)
end

function common.go(navi: Object, s: State, x: number, y: number)
    s.place_step = 4
    common.move(navi, x, y)
end

function common.settle(navi: Object, s: State)
    common.not_ready(s)
    common.wander(navi)
end

function common.give_up(navi: Object, s: State)
    common.skip_target(s)
    common.settle(navi, s)
end

function common.go_or(navi: Object, s: State, x: number?, y: number?, otherwise: (navi: Object, s: State) -> ())
    if x == nil then
        return otherwise(navi, s)
    end
    common.go(navi, s, x, y :: number)
end

function common.by_side<T>(pair: { T }, side: number): T
    return pair[bit32.band(side, 1) + 1]
end

function common.packed(x: number, y: number): number
    return bit32.bor(x, bit32.lshift(y, 4))
end

function common.unpacked(p: number): (number, number)
    return bit32.band(p, 7), bit32.rshift(p, 4)
end

function common.kind_at(x: number, y: number): PanelType?
    local p = field.panel(x, y)
    return if p then p.kind else nil
end

function common.count_panels(conds: { { number } }, side: number): number
    local c = common.by_side(conds, side)
    return #panels.filtered(c[1], c[2])
end

function common.step_where(navi: Object, test: (x: number, y: number) -> boolean): (number?, number?)
    local require, forbid = panels.step_condition(navi)
    local found = {}
    for _, p in panels.filtered(require, forbid) do
        local x, y = common.unpacked(p)
        if test(x, y) then
            table.insert(found, p)
        end
    end
    return panels.pick(found)
end

function common.step_in_rows(navi: Object, test: (y: number) -> boolean): (number?, number?)
    local require, forbid = panels.step_condition(navi)
    local found = {}
    for y = 1, 3 do
        if test(y) then
            for x = 1, 6 do
                if field.check(x, y, require, forbid) then
                    table.insert(found, common.packed(x, y))
                end
            end
        end
    end
    return panels.pick(found)
end

function common.arrived(navi: Object, s: State)
    s.place_busy = false
    if common.hittable(common.target_of(s)) then
        s.place_ready = true
        return
    end
    common.wander(navi)
end

function common.done(_navi: Object, s: State)
    common.in_place(s)
end

function common.when(test: (navi: Object, s: State) -> boolean): Step
    return function(navi: Object, s: State)
        if test(navi, s) then
            return common.in_place(s)
        end
        common.not_ready(s)
    end
end

function common.steps(first: Step): { [number]: Step }
    return { [0] = first, [4] = common.arrived }
end

function common.other_navis(navi: Object): { Object }
    local out = {}
    for i = 0, 2 do
        local other = navi_list.at(i)
        if other ~= nil and other.alliance ~= navi.alliance then
            table.insert(out, other)
        end
    end
    return out
end

function common.before_enemies(navi: Object, element: number?): (number?, number?)
    local dir = panels.enemy_direction(navi)
    local found = {}
    for _, enemy in common.other_navis(navi) do
        if element == nil or enemy.element == element then
            local x, y = enemy.panel_x - dir, enemy.panel_y
            local require, forbid = panels.step_condition(navi)
            if field.valid(x, y) and field.check(x, y, require, forbid) then
                table.insert(found, common.packed(x, y))
            end
        end
    end
    return panels.pick(found)
end

return common
