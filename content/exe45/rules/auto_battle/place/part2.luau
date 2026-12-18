--!strict
-- EXE4.5 auto-battle positioning classes (part 2: classes 15..47).

local c = require("./common")
local navicust = require("../../navicust")
local panels = require("@exelib/auto_battle/panels")

type State = {
    distance: number,
    place_step: number,
    place_busy: boolean,
    place_ready: boolean,
    place_chip: Chip?,
    place_target: Object?,
    next_target: number,
}
type AutoBattle = { class: string, range: string?, swings: { string }?, element_trap: boolean? }
type Step = (navi: Object, s: State) -> ()
type ClassDef = { [number]: Step } | Step

-- Panel conditions by side: an enemy in the side's area (0x08023AE4); a panel of the side's area no body stands on
-- (0x08023C94); the side's area (0x08023EEC); an enemy in its own area (0x08024648), and on a cracked panel or on
-- grass there (0x08024498, 0x08024510).
local ENEMY_IN_AREA: { { number } } = { { 0x04000000, 0x20 }, { 0x08000020, 0 } }
local HOLE_IN_AREA: { { number } } = { { 0, 0x30 }, { 0x20, 0x10 } }
local ENEMY_AT_HOME: { { number } } = { { 0x04000020, 0 }, { 0x08000000, 0x20 } }
local ENEMY_ON_CRACKED: { { number } } = { { 0x04000060, 0 }, { 0x08000040, 0x20 } }
local ENEMY_ON_GRASS: { { number } } = { { 0x04000420, 0 }, { 0x08000400, 0x20 } }

-- 0x08023A90 (`when_enemy_in_area`, class 15): an enemy stands in the navi's area.
local function enemy_in_area(navi: Object): boolean
    return c.count_panels(ENEMY_IN_AREA, navi.alliance) ~= 0
end

-- 0x08023B10 (`no_hole_ahead`, class 16): a step to a panel whose panel toward its enemies is on the field and no
-- hole (0x08023B42), or anywhere of its own area (still busy: the next decision searches again).
local function no_hole_ahead(navi: Object, s: State)
    local dir = panels.enemy_direction(navi)
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        return field.valid(x + dir, y) and c.kind_at(x + dir, y) ~= "hole"
    end)
    if x ~= nil then
        return c.go(navi, s, x, y :: number)
    end
    c.wander(navi)
end

-- 0x08023BD0 (`when_front_free`, class 17): one of its area's front panels is free to step onto (0x08023BFA: the
-- first two rows of the step conditions, whatever its shoes).
local FRONT_FREE: { { number } } = { { 0x10, 0x0F8800A0 }, { 0x30, 0x0F880080 } }
local function front_free(navi: Object): boolean
    local cond = c.by_side(FRONT_FREE, navi.alliance)
    return #panels.area_fronts(navi.alliance, 0, cond[1], cond[2]) ~= 0
end

-- 0x08023C48 (`when_hole_in_area`, class 18): a panel of the navi's area no body stands on.
local function hole_in_area(navi: Object): boolean
    return c.count_panels(HOLE_IN_AREA, navi.alliance) ~= 0
end

-- 0x080E4D94 (TimeBomb's own search): the first column, from the navi's side's edge on, with a panel meeting the
-- conditions; none: nil.
local function first_column(side: number, require: number, forbid: number): number?
    local dir = panels.side_direction(side)
    local x = if side == 0 then 1 else 6
    while x >= 1 and x <= 6 do
        for y = 1, 3 do
            if field.check(x, y, require, forbid) then
                return x
            end
        end
        x += dir
    end
    return nil
end

-- 0x08023CC0 (`when_far_front_free`, class 19, TimeBomb's): the first column with a panel of the other side's that a
-- body stands on (0x08023D50, 0x08023D58) has one free of bodies (0x08023D60, 0x08023D68).
local FAR_FRONT: { { number } } = { { 0x30, 0 }, { 0x10, 0x20 } }
local FAR_FRONT_FREE: { { number } } = { { 0x30, 0x0F880080 }, { 0x10, 0x0F8800A0 } }
local function far_front_free(navi: Object): boolean
    local cond = c.by_side(FAR_FRONT, navi.alliance)
    local x = first_column(navi.alliance, cond[1], cond[2])
    if x == nil then
        return false
    end
    local free = c.by_side(FAR_FRONT_FREE, navi.alliance)
    for y = 3, 1, -1 do
        if field.check(x, y, free[1], free[2]) then
            return true
        end
    end
    return false
end

-- 0x08023D8C (`three_ahead_open`, class 20): a panel it may step onto whose panel three ahead is on the field, one a
-- body stands on and free of bodies and the side flags (0x0F880080 clear): a step there; else not ready and a step
-- anywhere.
local function three_ahead_open(navi: Object, s: State)
    local ahead = panels.enemy_direction(navi) * 3
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        local flags = field.flags(x + ahead, y)
        return field.valid(x + ahead, y) and bit32.band(flags, c.STANDABLE) ~= 0 and bit32.band(flags, 0x0F880080) == 0
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x08023E44 (`when_object_hurt`, class 21, Repair's): one of the side's field objects (the registry's three slots,
-- BattleState +0x68) has lost HP.
local function object_hurt(navi: Object): boolean
    for i = 1, 3 do
        local o = field.object_slot(navi.alliance, i)
        if o ~= nil and o.hp < o.max_hp then
            return true
        end
    end
    return false
end

-- 0x08023EA0 (`when_area_lost`, class 22): the navi's area is 8 panels or fewer. 0x08023F5C (`when_area_whole`, class
-- 24): 9 or more.
local function area_lost(navi: Object): boolean
    return c.count_panels(c.OWN_AREA, navi.alliance) <= 8
end
local function area_whole(navi: Object): boolean
    return c.count_panels(c.OWN_AREA, navi.alliance) >= 9
end

-- 0x08023EFC (`when_panel_changed`, class 23): a panel the side holds is neither normal nor holy (0x08023F28).
local function panel_changed(navi: Object): boolean
    for y = 1, 3 do
        for x = 1, 6 do
            local p = field.panel(x, y)
            if p ~= nil and p.alliance == navi.alliance and p.kind ~= "holy" and p.kind ~= "normal" then
                return true
            end
        end
    end
    return false
end

-- 0x08023F8C (`when_visible`, class 25): the navi is neither invisible nor submerged (its flags 6).
local function visible(navi: Object): boolean
    return not navi.has_collision or not (navi:status("invisible") or navi:status("submerged"))
end

-- 0x08023FBC (`when_unbarriered`, class 26): the navi has no barrier (its collision c.record's +0x04).
local function unbarriered(navi: Object): boolean
    return not navi.has_collision or navi.collision.barrier == "none"
end

-- 0x08023FE8 (`when_enemy_barrier`, class 27): the first of the other side's navis (0x080238E0's) has a barrier. (The
-- loop means each of them, but it c.steps the c.record it read, not the list: 0x0802402A.)
local function enemy_barrier(navi: Object): boolean
    local e = c.other_navis(navi)[1]
    return e ~= nil and e.has_collision and e.collision.barrier ~= "none"
end

-- 0x08024054 (`own_panel_ahead`, class 28): a step to a panel whose panel toward its enemies is the navi's side's and
-- not holy (0x08024080); else not ready and a step anywhere.
local function own_panel_ahead(navi: Object, s: State)
    local dir = panels.enemy_direction(navi)
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        local ahead = field.panel(x + dir, y)
        return field.valid(x + dir, y) and ahead ~= nil and ahead.alliance == navi.alliance and ahead.kind ~= "holy"
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x080240F8 (`when_trap_free`, class 29, the traps): the navi's side holds no defensive chip (0x08022FCC), or an
-- element trap (chips 0x8C to 0x8F: their `auto_battle.element_trap`), which they may set over one another.
local function trap_free(navi: Object): boolean
    local held = battle.linked(navi.alliance).chip
    if held == nil then
        return true
    end
    local r = (held :: any).auto_battle :: AutoBattle?
    return r ~= nil and r.element_trap == true
end

-- 0x08024154 (`into_empty_row`, class 30): a step into a row none of whose panels has a body or a side flag
-- (0x08024182: 0x0F880080); else not ready and a step anywhere.
local function into_empty_row(navi: Object, s: State)
    local x, y = c.step_in_rows(navi, function(y: number): boolean
        for x = 1, 6 do
            if bit32.band(field.flags(x, y), 0x0F880080) ~= 0 then
                return false
            end
        end
        return true
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x080241E4 (`when_any_obstacle`, class 31): a body that is no navi's stands somewhere (0x08024210: the panels'
-- flags 0x03800000).
local function any_obstacle(_navi: Object): boolean
    for y = 1, 3 do
        for x = 1, 6 do
            if bit32.band(field.flags(x, y), 0x03800000) ~= 0 then
                return true
            end
        end
    end
    return false
end

-- 0x0802425C (`into_open_row`, class 32): a step into a row whose first panel of the other side's, from the navi's
-- side on, is one a body stands on and free of bodies (0x0802428A); else not ready and a step anywhere.
local OTHERS_PANEL: { { number } } = { { 0x20, 0 }, { 0, 0x20 } }
local function into_open_row(navi: Object, s: State)
    local cond = c.by_side(OTHERS_PANEL, navi.alliance)
    local x, y = c.step_in_rows(navi, function(y: number): boolean
        local fx = c.first_in_row(bit32.bxor(navi.alliance, 1), y, cond[1], cond[2])
        return fx ~= nil and field.check(fx, y, c.STANDABLE, c.ANY_BODY)
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x080243E8: from (x, y) on toward side `side`'s enemies, a panel one of them stands on before the field's end.
local function enemy_ahead(x: number, y: number, side: number): boolean
    local dir = panels.side_direction(side)
    local enemies = c.by_side(c.ENEMY_BODIES, side)
    x += dir
    while field.valid(x, y) do
        if bit32.band(field.flags(x, y), enemies) ~= 0 then
            return true
        end
        x += dir
    end
    return false
end

-- 0x0802432C (`own_panel_before_enemy`, class 33): a step to a panel whose panel toward its enemies is the navi's
-- side's, one a body stands on and free of bodies, with an enemy further along the row (0x0802435A); else not ready
-- and a step anywhere.
local function own_panel_before_enemy(navi: Object, s: State)
    local dir = panels.enemy_direction(navi)
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        local ax = x + dir
        local ahead = field.panel(ax, y)
        return field.valid(ax, y)
            and ahead ~= nil
            and ahead.alliance == navi.alliance
            and field.check(ax, y, c.STANDABLE, c.ANY_BODY)
            and enemy_ahead(ax, y, navi.alliance)
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- A class that waits where the navi stands: with a panel meeting the side's conditions the second step next (no
-- step, still busy); else not ready and a step anywhere.
local function wait_for(conds: { { number } }): Step
    return function(navi: Object, s: State)
        if c.count_panels(conds, navi.alliance) ~= 0 then
            s.place_step = 4
            return
        end
        c.settle(navi, s)
    end
end

-- The story's navis' flag the hurt test skips for (NaviStats +0x26 2: 0x08024544), which no netbattle's navi has.
-- 0x0802453C (`hurt_into_reach`, class 36, Muramasa's): with less than 300 HP lost, not ready (no step); else as
-- `into_reach`, but in c.reach the second step comes without a look at the target.
local function hurt_into_reach(navi: Object, s: State)
    if navi.max_hp - navi.hp < 300 then
        return c.not_ready(s)
    end
    local t, range = c.target_of(s), c.range_of(c.chip_of(s))
    if c.reaches(navi, t, range) then
        s.place_step = 4
        return
    end
    local require, forbid = panels.step_condition(navi)
    local x, y = panels.reaching(t.panel_x, t.panel_y, require, forbid, c.reach(range), navi.alliance)
    c.go_or(navi, s, x, y, c.give_up)
end

-- 0x080245B8 (`when_bugged`, class 37): side 0's navi has a NaviCust bug (0x08043014, rules/navicust's `bug_kinds`):
-- side 0's whoever asks, the routine handed the 0 just written to the busy flag where it takes a side.
local function bugged(_navi: Object): boolean
    return navicust.bug_kinds(0) ~= 0
end

-- 0x08024674 (`two_solid_ahead`, class 39): a step to a panel whose panel toward its enemies is one a body stands on,
-- free of bodies, and the one after it one a body stands on (0x080246A2); else not ready and a step anywhere.
local function two_solid_ahead(navi: Object, s: State)
    local dir = panels.enemy_direction(navi)
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        return field.valid(x + dir, y)
            and field.check(x + dir, y, c.STANDABLE, c.ANY_BODY)
            and field.valid(x + 2 * dir, y)
            and bit32.band(field.flags(x + 2 * dir, y), c.STANDABLE) ~= 0
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x08024830, 0x08024850: row `y` has a hole; has a panel that is none.
local function row_has(y: number, hole: boolean): boolean
    for x = 1, 6 do
        if (c.kind_at(x, y) == "hole") == hole then
            return true
        end
    end
    return false
end

-- 0x0802474C (`into_whole_row`, class 40): a step into a row with no hole (0x08024790); else into one that isn't all
-- holes (0x080247E0); else not ready and a step anywhere.
local function into_whole_row(navi: Object, s: State)
    local x, y = c.step_in_rows(navi, function(y: number): boolean
        return not row_has(y, true)
    end)
    if x == nil then
        x, y = c.step_in_rows(navi, function(y: number): boolean
            return row_has(y, false)
        end)
    end
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x0802488C (`to_front_before_solid`, class 41): a step to one of its area's front panels whose panel toward its
-- enemies is one a body stands on (0x080248BE); else not ready, the next target and a step anywhere.
local function to_front_before_solid(navi: Object, s: State)
    local dir = panels.enemy_direction(navi)
    local require, forbid = panels.step_condition(navi)
    local found = {}
    for _, p in panels.area_fronts(navi.alliance, 0, require, forbid) do
        local x, y = c.unpacked(p)
        if bit32.band(field.flags(x + dir, y), c.STANDABLE) ~= 0 then
            table.insert(found, p)
        end
    end
    local x, y = panels.pick(found)
    c.go_or(navi, s, x, y, c.give_up)
end

-- 0x08024938 (`when_enemy_approachable`, class 42): the panel before an enemy, on the navi's side of it, is one a
-- body stands on and free of bodies (0x08024962): the second step next (no step); else not ready and a step anywhere.
local function when_enemy_approachable(navi: Object, s: State)
    local back = -panels.enemy_direction(navi)
    for _, p in panels.filtered(c.by_side(c.ENEMY_BODIES, navi.alliance), 0) do
        local x, y = c.unpacked(p)
        if field.check(x + back, y, c.STANDABLE, c.ANY_BODY) then
            s.place_step = 4
            return
        end
    end
    c.settle(navi, s)
end

-- The eight panels around one (0x08024A98), as the search lists them.
local AROUND: { { number } } = { { 1, -1 }, { 1, 0 }, { 1, 1 }, { 0, 1 }, { -1, 1 }, { -1, 0 }, { -1, -1 }, { 0, -1 } }

-- 0x080249DC (`three_before_around_target`, class 43): of the eight panels around the target that a body stands on
-- and none does, the panels three before each (toward the navi's side) that the navi may step onto (0x08024A18): a
-- step to one; else not ready, the next target and a step anywhere.
local function three_before_around_target(navi: Object, s: State)
    local t = c.target_of(s)
    local back = -panels.enemy_direction(navi) * 3
    local require, forbid = panels.step_condition(navi)
    local found: { number } = {}
    for _, d in AROUND do
        local x, y = t.panel_x + d[1], t.panel_y + d[2]
        if field.check(x, y, c.STANDABLE, c.ANY_BODY) and field.check(x + back, y, require, forbid) then
            local p: number = c.packed(x + back, y)
            table.insert(found, p)
        end
    end
    local x, y = panels.pick(found)
    c.go_or(navi, s, x, y, c.give_up)
end

-- 0x08024ACC (`three_before_target`, class 44): a step to the panel three before the target, if the navi may step
-- there, a body stands on it and none does, and it may step onto the panel two before too (0x08024B08); else not
-- ready, the next target and a step anywhere.
local function three_before_target(navi: Object, s: State)
    local t = c.target_of(s)
    local back = -panels.enemy_direction(navi)
    local require, forbid = panels.step_condition(navi)
    local x, y = t.panel_x + 3 * back, t.panel_y
    if
        field.check(x, y, require, forbid)
        and field.check(x, y, c.STANDABLE, c.ANY_BODY)
        and field.check(t.panel_x + 2 * back, y, require, forbid)
    then
        return c.go(navi, s, x, y)
    end
    c.give_up(navi, s)
end

-- The bodies that end `into_target_row_on_ground`'s walk (0x08024C74: a side's own, the other side's navis' and
-- neutral ones).
local GROUND_BLOCKING: { number } = { 0x05800000, 0x0A800000 }

-- 0x08024B7C (`into_target_row_on_ground`, class 45): a step to a panel of the target's row, toward the navi's side,
-- with no body and no panel that none stands on between (0x08024BB4); else the next target and a step anywhere.
local function into_target_row_on_ground(navi: Object, s: State)
    local t = c.target_of(s)
    local back = -panels.side_direction(navi.alliance)
    local blocking = c.by_side(GROUND_BLOCKING, navi.alliance)
    local require, forbid = panels.step_condition(navi)
    local found: { number } = {}
    local x, y = t.panel_x + back, t.panel_y
    while true do
        local flags = field.flags(x, y)
        if bit32.band(flags, blocking) ~= 0 or bit32.band(flags, c.STANDABLE) == 0 then
            break
        end
        if field.check(x, y, require, forbid) then
            local p: number = c.packed(x, y)
            table.insert(found, p)
        end
        x += back
        if not field.valid(x, y) then
            break
        end
    end
    local px, py = panels.pick(found)
    c.go_or(navi, s, px, py, c.give_up)
end

-- Resolve Real Operation tactics distance (`op-state +0x0E`) and target (`op-state +0x44`),
-- matching `rules/real_op/ai.luau` (`tactics_of`).
local function tactics_of(side: number, s: State): (number, Object?)
    local dist, target = battle.real_op_tactics(side)
    if dist < 1 or dist > 5 then
        dist = math.max(1, s.distance)
    end
    if target == nil then
        target = battle.player(1 - side)
    end
    return dist, target
end

-- BR4J `0x08027A14` (`cannon_aim`, class 0x2E / 46): stand at `CannonAim` (`0x08025528`) using
-- tactics distance (`+0x0E`) and tactics target (`+0x44`). Already there: ready when the chip
-- target (slot `+0x08`) is hittable (`0x08025E3C`), else wander and retry; elsewhere: step there
-- if `step_condition` (`0x0800CF28`) allows (`0x0800A708`), else give up and wander.
local function cannon_aim(navi: Object, s: State)
    local side = bit32.band(navi.alliance, 1)
    local dist, aim_target = tactics_of(side, s)
    local req, forbid = panels.step_condition(navi)
    local tx, ty = c.cannon_aim_panel(navi, aim_target, dist)
    if tx ~= nil and tx == navi.panel_x and ty == navi.panel_y then
        if c.hittable(c.target_of(s)) then
            return c.in_place(s)
        end
        return c.settle(navi, s)
    end
    if tx ~= nil and field.check(tx, ty :: number, req, forbid) then
        return c.go(navi, s, tx, ty :: number)
    end
    c.give_up(navi, s)
end

-- BR4J `0x08027B10` (`magbolt_aim`, class 0x2F / 47): front-most owned panel in the chip target's
-- row via `MagboltAim` (`0x08027B72`). Same match/move/fallback structure as `cannon_aim` (`0x2E`).
local function magbolt_aim(navi: Object, s: State)
    local t = c.target_of(s)
    local req, forbid = panels.step_condition(navi)
    local tx, ty = c.magbolt_aim_panel(navi, t, req, forbid)
    if tx ~= nil and tx == navi.panel_x and ty == navi.panel_y then
        if c.hittable(t) then
            return c.in_place(s)
        end
        return c.settle(navi, s)
    end
    if tx ~= nil then
        return c.go(navi, s, tx, ty :: number)
    end
    c.give_up(navi, s)
end

-- A two-step class: its first step, then `c.arrived`.

local classes: { [string]: ClassDef } = {
    when_enemy_in_area = c.when(enemy_in_area),
    no_hole_ahead = { [0] = no_hole_ahead, [4] = c.done },
    when_front_free = c.when(front_free),
    when_hole_in_area = c.when(hole_in_area),
    when_far_front_free = c.when(far_front_free),
    three_ahead_open = { [0] = three_ahead_open, [4] = c.done },
    when_object_hurt = c.when(object_hurt),
    when_area_lost = c.when(area_lost),
    when_panel_changed = c.when(panel_changed),
    when_area_whole = c.when(area_whole),
    when_visible = c.when(visible),
    when_unbarriered = c.when(unbarriered),
    when_enemy_barrier = c.when(enemy_barrier),
    own_panel_ahead = c.steps(own_panel_ahead),
    when_trap_free = c.when(trap_free),
    into_empty_row = c.steps(into_empty_row),
    when_any_obstacle = c.when(any_obstacle),
    into_open_row = c.steps(into_open_row),
    own_panel_before_enemy = c.steps(own_panel_before_enemy),
    when_enemy_on_cracked = c.steps(wait_for(ENEMY_ON_CRACKED)),
    when_enemy_on_grass = c.steps(wait_for(ENEMY_ON_GRASS)),
    hurt_into_reach = c.steps(hurt_into_reach),
    when_bugged = c.when(bugged),
    when_enemy_at_home = c.steps(wait_for(ENEMY_AT_HOME)),
    two_solid_ahead = c.steps(two_solid_ahead),
    into_whole_row = { [0] = into_whole_row, [4] = c.done },
    to_front_before_solid = c.steps(to_front_before_solid),
    when_enemy_approachable = c.steps(when_enemy_approachable),
    three_before_around_target = c.steps(three_before_around_target),
    three_before_target = c.steps(three_before_target),
    into_target_row_on_ground = c.steps(into_target_row_on_ground),
    cannon_aim = c.steps(cannon_aim),
    magbolt_aim = c.steps(magbolt_aim),
}

return classes
