--!strict
-- EXE4.5 auto-battle positioning classes (part 1: classes 0..14).

local c = require("./common")
local data = require("../data")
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
type Step = (navi: Object, s: State) -> ()
type ClassDef = { [number]: Step } | Step

-- 0x08023168 (`into_reach`, class 0): the chip c.reaches the target from where the navi stands: in place if a hit would
-- land, else a step anywhere of its own area; else a step to a panel from which it c.reaches (0x0800F910), or, with
-- none, the next target and a step anywhere.
local function into_reach(navi: Object, s: State)
    local t, range = c.target_of(s), c.range_of(c.chip_of(s))
    if c.reaches(navi, t, range) then
        if c.hittable(t) then
            return c.in_place(s)
        end
        return c.settle(navi, s)
    end
    local require, forbid = panels.step_condition(navi)
    local x, y = panels.reaching(t.panel_x, t.panel_y, require, forbid, c.reach(range), navi.alliance)
    c.go_or(navi, s, x, y, c.give_up)
end

-- 0x0800F780 from the target: a panel on its row toward the navi's side that the navi may step onto, past `skip`
-- bodies of the navi's side or neutral ones and before the next; and where the last such body met stands.
local function behind(navi: Object, s: State, skip: number): (number?, number?, number)
    local t = c.target_of(s)
    local require, forbid = panels.step_condition(navi)
    local x, y, lx = panels.behind(navi, t.panel_x, t.panel_y, require, forbid, skip)
    return x, y, lx
end

-- 0x08023210 (`into_target_row`, class 1): a step to a panel of the target's row with nothing between; else the next
-- target and a step anywhere.
local function into_target_row(navi: Object, s: State)
    local x, y = behind(navi, s, 0)
    c.go_or(navi, s, x, y, c.give_up)
end

-- 0x08023264 (`behind_target`, class 2): the same; else past one body, c.when that one stands right behind the target;
-- else the next target and a step anywhere.
local function behind_target(navi: Object, s: State)
    local x, y = behind(navi, s, 0)
    if x ~= nil then
        return c.go(navi, s, x, y :: number)
    end
    local bx, by, lx = behind(navi, s, 1)
    if bx ~= nil and lx + panels.enemy_direction(navi) == c.target_of(s).panel_x then
        return c.go(navi, s, bx, by :: number)
    end
    c.give_up(navi, s)
end

-- 0x080232E0 (`past_obstacle`, class 3): a step to a panel of the target's row past one body between; else to one
-- with nothing between; else the next target and a step anywhere.
local function past_obstacle(navi: Object, s: State)
    local x, y = behind(navi, s, 1)
    if x == nil then
        x, y = behind(navi, s, 0)
    end
    c.go_or(navi, s, x, y, c.give_up)
end

-- 0x08023348 (`to_front`, class 4): the navi stands at its area's front (the panel toward its enemies isn't its
-- side's): in place if a hit would land, else a step anywhere; else a step to its area's front line (0x0800F990), or
-- the next target and a step anywhere.
local function to_front(navi: Object, s: State)
    local x, y = navi.panel_x + panels.enemy_direction(navi), navi.panel_y
    local p = field.panel(x, y)
    if field.valid(x, y) and p ~= nil and p.alliance ~= navi.alliance then
        if c.hittable(c.target_of(s)) then
            return c.in_place(s)
        end
        return c.settle(navi, s)
    end
    local fx, fy = panels.front_line(navi, navi.alliance, 0)
    c.go_or(navi, s, fx, fy, c.give_up)
end

-- 0x080233AC (`at_once`, class 5): in place at once.
local function at_once(_navi: Object, s: State)
    c.in_place(s)
end

-- 0x080233B8 (`when_counterable`, class 6): the target's counter window is open (its collision c.record's +0x0B): ready
-- if a hit would land, else not (no step); closed, the next target and a step anywhere.
local function when_counterable(navi: Object, s: State)
    s.place_busy = false
    local t: Object = c.target_of(s)
    if t.has_collision and t.collision.counter_timer ~= 0 then
        if c.hittable(t) then
            s.place_ready = true
        end
        return
    end
    c.skip_target(s)
    c.wander(navi)
end

-- stays as the start left it: cleared.)
local function hp_low(navi: Object): boolean
    return navi.hp <= navi.max_hp // 10
end

-- 0x08023468: from the target on toward its own enemies, a panel no body stands on (0x10 clear) before the field's
-- end.
local function gap_before(t: Object): boolean
    local dir = panels.side_direction(t.alliance)
    local x, y = t.panel_x + dir, t.panel_y
    while field.valid(x, y) do
        if bit32.band(field.flags(x, y), c.STANDABLE) == 0 then
            return true
        end
        x += dir
    end
    return false
end

-- 0x0802349A: on that way, a body of the target's side or a neutral one.
local function body_before(t: Object): boolean
    local dir = panels.side_direction(t.alliance)
    local blocking = c.by_side(c.OWN_BODIES, t.alliance)
    local x, y = t.panel_x + dir, t.panel_y
    while field.valid(x, y) do
        if bit32.band(field.flags(x, y), blocking) ~= 0 then
            return true
        end
        x += dir
    end
    return false
end

-- 0x0802341C (`when_run_clear`, class 8, the MokoRus's): from the target to the far edge on the navi's side its row
-- has no gap and no body of its own: ready if a hit would land, else not (no step); else the next target and a step
-- anywhere.
local function when_run_clear(navi: Object, s: State)
    s.place_busy = false
    local t = c.target_of(s)
    if gap_before(t) or body_before(t) then
        c.skip_target(s)
        return c.wander(navi)
    end
    if c.hittable(t) then
        s.place_ready = true
    end
end

-- A panel the navi's chip lands right on: one a body stands on (0x10) that isn't lava.
local function landing(x: number, y: number): boolean
    return bit32.band(field.flags(x, y), c.STANDABLE) ~= 0 and c.kind_at(x, y) ~= "lava"
end

-- 0x080234F8 (`landing_ahead`, class 9): the panel toward its enemies is a landing: in place; else a step to a panel
-- whose panel ahead is one (0x08023550), or anywhere of its own area (still busy: the next decision searches again).
local function landing_ahead(navi: Object, s: State)
    local dir = panels.enemy_direction(navi)
    if landing(navi.panel_x + dir, navi.panel_y) then
        return c.in_place(s)
    end
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        return field.valid(x + dir, y) and landing(x + dir, y)
    end)
    if x ~= nil then
        return c.go(navi, s, x, y :: number)
    end
    c.wander(navi)
end

-- 0x080235FE's tests (a chip's c.record byte 23, less 32, the table at 0x08023624), of the target from the navi: 32, it
-- stands ahead and within a row of the navi's; 33, level or ahead and a row off; 34, on the edge of the other side's
-- three columns at the start (its top or bottom row, its back column or its front one).
local SPOTS: { [string]: (navi: Object, t: Object) -> boolean } = {
    ahead_within_a_row = function(navi: Object, t: Object): boolean
        return (t.panel_x - navi.panel_x) * panels.enemy_direction(navi) > 0 and math.abs(t.panel_y - navi.panel_y) <= 1
    end,
    a_row_off = function(navi: Object, t: Object): boolean
        return (t.panel_x - navi.panel_x) * panels.enemy_direction(navi) >= 0 and math.abs(t.panel_y - navi.panel_y) == 1
    end,
    on_far_ring = function(navi: Object, t: Object): boolean
        local side = navi.alliance
        return t.panel_y == 1 or t.panel_y == 3 or t.panel_x == 6 - 5 * side or t.panel_x == 4 - side
    end,
}

-- 0x080235FE: the spot test `name`.
local function spot_test(navi: Object, t: Object, name: string): boolean
    local test = SPOTS[name]
    if test == nil then
        -- (A c.reach list's number, under 32: 0x0802361E branches to itself.)
        error(string.format("the auto-battling navi's chip names %s where a spot test is read, and it is none", name))
    end
    return test(navi, t)
end

-- 0x080235C8 (`spot_test`, class 10): no step: the target stands where the chip's test says it c.reaches: in place if a
-- hit would land; else not; with the test failing, the next target too.
local function spot(navi: Object, s: State)
    local t = c.target_of(s)
    if spot_test(navi, t, c.range_of(c.chip_of(s))) then
        if c.hittable(t) then
            return c.in_place(s)
        end
        return c.not_ready(s)
    end
    c.skip_target(s)
    c.not_ready(s)
end

-- 0x080236AC (`three_ahead_near_enemy`, class 11): a panel it may step onto whose panel three ahead is on the field
-- and not one a body stands on, with an enemy on one of the eight panels around that one (the offset list `around`,
-- 16; the count's own pick draws): a step there; else not ready and a step anywhere.
local function three_ahead_near_enemy(navi: Object, s: State)
    local ahead = panels.enemy_direction(navi) * 3
    local enemies = c.by_side(c.ENEMY_BODIES, navi.alliance)
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        local ax = x + ahead
        if not field.valid(ax, y) or bit32.band(field.flags(ax, y), c.STANDABLE) ~= 0 then
            return false
        end
        local _, _, n = panels.random_relative(ax, y, enemies, 0, data.offsets.around, navi.alliance)
        return n ~= 0
    end)
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x080238E0: the navis a search of the other side's reads, from the local console's list (lib/navi_list, BattleState
-- +0x44): from the other side's place in it, three entries c.when that side is the console's and one c.when it isn't. On
-- the navi's own console that is the other side's navi; on the other console it, then the navi itself, then none.
-- The fire element's number (0x080237A2).
local FIRE = 1

-- 0x08023790 (`lava_ahead`, class 12): a panel it may step onto whose panel three ahead is lava (0x080237DA); else
-- three before a fire enemy, else before any; else not ready and a step anywhere.
local function lava_ahead(navi: Object, s: State)
    local ahead = panels.enemy_direction(navi) * 3
    local x, y = c.step_where(navi, function(x: number, y: number): boolean
        return field.valid(x + ahead, y) and c.kind_at(x + ahead, y) == "lava"
    end)
    if x == nil then
        x, y = c.before_enemies(navi, FIRE)
    end
    if x == nil then
        x, y = c.before_enemies(navi, nil)
    end
    c.go_or(navi, s, x, y, c.settle)
end

-- 0x08023918 (`gauge_into_reach`, class 13): with the custom gauge's damage (0x0801955A: formula 45, whose full
-- gauge gives 0 where the engine's gives 10, under 100 either way) 100 or more, a step to a panel from which the
-- c.reach list `two_columns_ahead` (11) c.reaches the target; else not ready and a step anywhere.
local function gauge_into_reach(navi: Object, s: State)
    if battle.gauge_damage(navi.alliance) >= 100 then
        local t = c.target_of(s)
        local require, forbid = panels.step_condition(navi)
        local x, y = panels.reaching(t.panel_x, t.panel_y, require, forbid, data.ranges.two_columns_ahead, navi.alliance)
        if x ~= nil then
            return c.go(navi, s, x, y :: number)
        end
    end
    c.settle(navi, s)
end

-- The side's sword pick, in its rules' state (the side's +0x12).
type SwordPick = { sword_pick: number }

-- A `sword_swing` chip's swings by the side's pick (its `auto_battle.swings`: 0x08023A68, VarSwrd's six from byte 0,
-- NeoVari's four from byte 6, which 0x08023990 and its kin pick by the chip, 0xD9): each a c.reach list, or a spot
-- test.
local function swing_of(navi: Object, s: State): string
    local swings = c.record(c.chip_of(s)).swings
    if swings == nil then
        error(string.format("%s's positioning class sword_swing reads its swings, and it names none", c.chip_of(s).id :: string))
    end
    local pick = (rules.state_of(navi.alliance) :: SwordPick).sword_pick
    local swing: string? = swings[pick + 1]
    if swing == nil then
        error(string.format("the side's sword pick %d is past its chip's swings (0x08023A68)", pick))
    end
    return swing
end

-- 0x08023980 (`sword_swing`, class 14, VarSwrd's and NeoVari's): the side's sword pick (the side's +0x12, which the
-- sword reads) drawn at random among the chip's swings; the swing a spot test (VarSwrd's pick 4, NeoVari's 1, by
-- number: 0x080239A8), the third step next, else the second.
local function swing_pick(navi: Object, s: State)
    local swings = c.record(c.chip_of(s)).swings or {}
    local pick = rules.state_of(navi.alliance) :: SwordPick
    pick.sword_pick = battle.rng_positive() % #swings
    s.place_step = if SPOTS[swing_of(navi, s)] ~= nil then 8 else 4
end

-- 0x080239B2 (`sword_swing`'s second step): the swing c.reaches the target from where the navi stands: in place if a
-- hit would land, else a step anywhere; else a step to a panel from which it c.reaches (the fourth step next), or the
-- next target and a step anywhere.
local function swing_reach(navi: Object, s: State)
    local t, range = c.target_of(s), swing_of(navi, s)
    if c.reaches(navi, t, range) then
        if c.hittable(t) then
            return c.in_place(s)
        end
        return c.settle(navi, s)
    end
    local require, forbid = panels.step_condition(navi)
    local x, y = panels.reaching(t.panel_x, t.panel_y, require, forbid, c.reach(range), navi.alliance)
    if x == nil then
        return c.give_up(navi, s)
    end
    s.place_step = 12
    c.move(navi, x, y :: number)
end

-- 0x08023A22 (`sword_swing`'s third step): the swing's spot test: the target stands there: in place if a hit would
-- land, else nothing (still busy: the next decision tests again); else not ready and the next target.
local function swing_spot(navi: Object, s: State)
    local t = c.target_of(s)
    if spot_test(navi, t, swing_of(navi, s)) then
        if c.hittable(t) then
            c.in_place(s)
        end
        return
    end
    c.skip_target(s)
    c.not_ready(s)
end


local classes: { [string]: ClassDef } = {
    into_reach = c.steps(into_reach),
    into_target_row = c.steps(into_target_row),
    behind_target = c.steps(behind_target),
    past_obstacle = c.steps(past_obstacle),
    to_front = c.steps(to_front),
    at_once = at_once,
    when_counterable = when_counterable,
    when_hp_low = c.when(hp_low),
    when_run_clear = when_run_clear,
    landing_ahead = { [0] = landing_ahead, [4] = c.done },
    spot_test = spot,
    three_ahead_near_enemy = c.steps(three_ahead_near_enemy),
    lava_ahead = c.steps(lava_ahead),
    gauge_into_reach = c.steps(gauge_into_reach),
    sword_swing = { [0] = swing_pick, [4] = swing_reach, [8] = swing_spot, [12] = c.arrived },
}

return classes
