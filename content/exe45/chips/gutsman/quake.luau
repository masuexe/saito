--!strict
-- GutsMan's quake (attack object #0x1C, 0x080D055C: EXE4's own), which his hammer sets off on the panel ahead of him:
-- unseen there, on a solid panel, it shakes the field for 40 ticks with a crash and cracks the solid panels from its
-- column to the field's far end, six of them at random (GutsMan's) or all (GutsMnSP's and GutsMnDS's); 30 ticks
-- later rocks fall (../../objects/falling_rock) on two of the other side's free solid panels at random, and on the
-- panel its navi stands on.
--
-- (Action 0x44, a navi's hammer that no netbattle starts, spawns it too, with a Param1 of its own: given 0, it cracks
-- Param2 of the other side's panels at random and drops its rocks around the other side's navi or the target
-- 0x0800C456 picks, by its owner's flags 0xA000. The game tests Param1 against its routine's address left in r1,
-- 0x080D058F: GutsMan's 1 and 2 have a bit of it.)

local falling_rock = require("../../objects/falling_rock")
local panels = require("@exelib/panels")

local quake = {}

type State = {
    -- It cracks all the solid panels ahead, not six at random (Param1 2, not 1).
    cracks_all: boolean,
    operator: boolean,
}

local SOUND = asset.sound("metal-punch")
local SOLID = 0x10
-- Its rocks fall on solid panels without these (bodies of the stage's and the sides' objects: 0x080D07FA).
local ROCK_FORBID = 0x0380_0000
-- The other side's navi's body, by side (0x080D088C).
local OTHER_NAVI: { [number]: number } = { [0] = 0x20_0000, [1] = 0x40_0000 }
-- How many panels it cracks at random, and rocks it drops at random.
local CRACKS, ROCKS = 6, 2

local ROCK = falling_rock.make("gutsman/rock")

-- `object_isPanelSolid`, which reads no panel off the field (0x0800A3D8).
local function solid(x: number, y: number): boolean
    return field.valid(x, y) and field.solid(x, y)
end

-- 0x080D0654: the solid panels from its column on toward the other side, rows 3 to 1 of each column, while the
-- column is -1 to 6; all of them cracked (last listed first), or six after a shuffle (the sixth first). (With
-- fewer than six the game reads on into stale stack: what its crash's sound queued there, 0x0800073C's saved r7 (the
-- quake's own list node, 0x0203C070 on by 0xD8) and return address (0x080005AB). As panels (x the low three bits, y
-- the high nibble) each it reaches is off the field, which a crack leaves be: the port cracks only those it listed.)
local function crack(me: Object, all: boolean)
    local dir = panels.side_direction(me.alliance)
    local list: { number } = {}
    local x = me.panel_x
    while true do
        for y = 3, 1, -1 do
            if solid(x, y) then
                list[#list + 1] = panels.pack(x, y)
            end
        end
        x += dir
        if x < -1 or x > 6 then
            break
        end
    end
    local n = #list
    if n == 0 then
        return
    end
    local count = n
    if not all then
        panels.shuffle(list, n, n)
        count = CRACKS
    end
    for i = count, 1, -1 do
        local p = list[i]
        if p then
            field.crack(panels.x(p), panels.y(p))
        end
    end
end

-- A rock of its element and damage word on (x, y), running while dimmed.
local function rock(me: Object, x: number, y: number)
    local o = ROCK.spawn(me, x, y, me.element, bit32.bor(me.damage, bit32.lshift(me.stamina, 16)))
    if o then
        o.run_while_dimmed = me.run_while_dimmed
    end
end

-- 0x080D07C4: from the far column of the field (the other side's back: 6, or 1) back to its own, rows 3 to 1, the
-- solid panels nothing else stands on: the first the other side's navi stands on is its target, the rest listed;
-- rocks on two of the listed after a shuffle (the second first), then on the target.
local function drop(me: Object)
    local mask = OTHER_NAVI[me.alliance]
    local back = -panels.side_direction(me.alliance)
    local stop = me.panel_x + back
    local x = 6 - 5 * me.alliance
    local list: { number } = {}
    local tx, ty = 0, 0
    repeat
        for y = 3, 1, -1 do
            if field.check(x, y, SOLID, ROCK_FORBID) then
                if tx == 0 and bit32.btest(field.flags(x, y), mask) then
                    tx, ty = x, y
                else
                    list[#list + 1] = panels.pack(x, y)
                end
            end
        end
        x += back
        if x < -1 or x > 8 then
            error("GutsMan's quake looks for its rocks' panels past its own column (0x080D0836 would loop on)")
        end
    until x == stop
    local n = #list
    if n > 0 then
        panels.shuffle(list, n, n)
        for i = math.min(n, ROCKS), 1, -1 do
            rock(me, panels.x(list[i]), panels.y(list[i]))
        end
    end
    if tx ~= 0 then
        rock(me, tx, ty)
    end
end

-- Native command 44 (BR4J 0x08097B76 -> 0x08097D4C / 0x08097CDC):
-- Normally drops one rock on the opposing player Navi and two on random other
-- opposing panels (`0x08097DD8`). When the owner is Blind or Confused (`0xA000`),
-- drops three rocks on random opposing panels excluding the opposing Navi's panel.
local function operator_drop(me: Object)
    local enemy = battle.player(1 - me.alliance)
    local owner = me.related1
    local impaired = owner ~= nil and (owner:status("blind") or owner:status("confused"))
    local list = panels.filtered(if me.alliance == 0 then 0x20 else 0, if me.alliance == 0 then 0x80 else 0xA0, me.alliance)
    if enemy ~= nil then
        local ex, ey = enemy.panel_x, enemy.panel_y
        if not impaired then
            rock(me, ex, ey)
        end
        local p = table.find(list, panels.pack(ex, ey))
        if p then
            table.remove(list, p)
        end
    end
    local count = if impaired then 3 else 2
    local n = #list
    if n > 0 then
        panels.shuffle(list, n, n)
        for i = 1, math.min(count, n) do
            rock(me, panels.x(list[i]), panels.y(list[i]))
        end
    end
end

-- 0x080D058E: the shake and its sound and the cracks; 30 ticks; then the rocks, and it goes.
local function tick(me: Object)
    if me.phase_init == 0 then
        battle.play_sound(SOUND)
        battle.shake_camera(1, 40)
        local s = me.state :: State
        if s.operator then
            local list = panels.filtered(if me.alliance == 0 then 0x30 else 0x10, if me.alliance == 0 then 0 else 0x20, me.alliance)
            if #list > 0 then
                panels.shuffle(list, #list, #list)
                field.crack(panels.x(list[1]), panels.y(list[1]))
            end
        else
            crack(me, s.cracks_all)
        end
        me.timer = 30
        me.phase_init = 4
    end
    local left = me.timer - 1
    me.timer = int.u16(left)
    if left > 0 then
        return
    end
    if (me.state :: State).operator then operator_drop(me) else drop(me) end
    me:set_lifecycle("destroy")
end

quake.kind = new.kind {
    id = "gutsman/quake",
    pool = "attack",
    state = { cracks_all = "bool", operator = "bool" },
    -- 0x080D055C: by its state.
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            -- 0x080D057C: on a solid panel, on; else gone.
            me:set_lifecycle(if field.solid(me.panel_x, me.panel_y) then "update" else "destroy")
        elseif l == "update" then
            tick(me)
        else
            me:destroy()
        end
    end,
}

-- 0x080D0894: a quake on (x, y) of GutsMan's side, his, with his element and damage word, running while dimmed (his
-- hammer's: 0x080B9AC8). (Its position is the spawner's registers: the row, the element and what the caller left in
-- r3; it never sets one.)
function quake.spawn(gutsman: Object, x: number, y: number, cracks_all: boolean, power: number?): Object?
    local o = battle.spawn(quake.kind, Vec3.new(y, gutsman.element, 0))
    if not o then
        return nil
    end
    o.panel_x, o.panel_y = x, y
    o.element = gutsman.element
    o.related1 = gutsman
    o:set_damage_word(power or bit32.bor(gutsman.damage, bit32.lshift(gutsman.stamina, 16)))
    o.alliance = gutsman.alliance
    ;(o.state :: State).cracks_all = cracks_all
    ;(o.state :: State).operator = power ~= nil
    o.run_while_dimmed = power == nil
    return o
end

return quake
