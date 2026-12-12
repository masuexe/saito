--!strict
local merge = require("@exelib/merge")
local scene = require("../../lib/scene")
local strike = require("../../lib/strike")

local CUT = asset.sound("sword")
local WARP = asset.sound("warp")
local CLOCK = asset.sprite("clock-face")
local FACE = new.effect { id = "clock/face", sprite = CLOCK, anim = 0, steps = 329 }
local HAND = new.effect { id = "clock/hand", sprite = CLOCK, anim = 1, steps = 120 }
local HOUR = new.effect { id = "clock/hour", sprite = CLOCK, anim = 2, steps = 120 }
local FLASH = asset.sprite("clock-flash")
local OPEN = new.effect { id = "clock/open", sprite = FLASH, anim = 0, steps = 12 }
local HOLD = new.effect { id = "clock/hold", sprite = FLASH, anim = 1, steps = 90 }
local END = new.effect { id = "clock/end", sprite = FLASH, anim = 2, steps = 12 }
local TICK, CHIME, BEAM = asset.sound("clock-tick"), asset.sound("clock-chime"), asset.sound("clock-beam")

-- The first column containing even one enemy panel. The two-column
-- attack must remain on the grid even when the last column stands alone.
local function clock_edge(me: Object): number
    for i = 1, 5 do
        local x = if me.alliance == 0 then i else 7 - i
        for y = 1, 3 do
            local p = field.panel(x, y)
            if p and p.alliance ~= me.alliance then
                return x
            end
        end
    end
    return if me.alliance == 0 then 5 else 2
end

local function clock_fx(me: Object, effect: Effect, height: number)
    local fx = scene.fx(me, effect, me.state.tx, 2, height * 0x10000)
    if fx then
        fx.pos = Vec3.new(fx.pos.x + me.facing * 0x14_0000, fx.pos.y, fx.pos.z)
    end
end

-- Act84, Eff57 and Eff53. Count down for 120, ring for 30, then hold
-- the beam for 90 ticks. Eff53 submits both columns six ticks after spawn.
local clock = scene.actor {
    id = "navis/clockman", sprite = asset.sprite("clockman"), duration = 393, hold = 15,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.state.tx = clock_edge(me)
            local back = math.min(2, math.max(1, (if me.alliance == 0 then me.state.tx else 7 - me.state.tx) - 3))
            scene.place(me, if me.alliance == 0 then back else 7 - back, 2)
            me.sprite:set_animation(2)
        elseif t == 5 then
            me.sprite:set_animation(0)
        elseif t == 35 then
            me.sprite:set_animation(7)
        elseif t == 59 then
            clock_fx(me, FACE, 28)
            clock_fx(me, HAND, 28)
            clock_fx(me, HOUR, 28)
        elseif t < 179 and t > 59 and (t - 60) % 20 == 0 then
            battle.play_sound(TICK)
        elseif t == 179 then
            battle.play_sound(CHIME)
        elseif t == 209 then
            clock_fx(me, OPEN, 0)
            battle.play_sound(BEAM)
        elseif t == 215 then
            for i = 0, 1 do
                for y = 1, 3 do
                    strike.panel(me, me.state.tx + i * me.facing, y, me.damage, 0, 2)
                end
            end
        elseif t == 221 then
            clock_fx(me, HOLD, 0)
        elseif t == 311 then
            clock_fx(me, END, 0)
        elseif t == 388 then
            me.sprite:set_animation(1)
        end
    end,
}

local SLASH = new.effect { id = "rogue/slash", sprite = asset.sprite("rogue-slash"), anim = 0, steps = 12 }
local function rogue_column(me: Object, x: number, multiplier: number)
    if field.valid(x, me.panel_y) then
        scene.fx(me, SLASH, x, me.panel_y, 0x18_0000)
        for y = me.panel_y - 1, me.panel_y + 1 do
            strike.panel(me, x, y, me.damage * multiplier, 0, 2)
        end
    end
end

-- Act115 selects the nearest target ahead. Atk61 triples the initial
-- column's power, then travels at eight pixels per tick at base power.
local rogue = scene.actor {
    id = "navis/rogue", sprite = asset.sprite("rogue"), duration = 184, hold = 15,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.sprite:set_animation(1)
            local victim = battle.player(1 - me.alliance)
            if victim and victim.active and (victim.panel_x - me.panel_x) * me.facing > 0 then
                me.state.tx, me.state.ty = victim.panel_x - me.facing, victim.panel_y
            else
                me.state.tx, me.state.ty = me.panel_x, me.panel_y
            end
        elseif t == 5 then
            me.sprite:set_animation(0)
        elseif t == 35 then
            battle.play_sound(WARP)
            me.sprite:set_animation(4)
        elseif t == 40 then
            scene.place(me, me.state.tx, me.state.ty)
            me.sprite:set_animation(1)
        elseif t == 45 then
            me.sprite:set_animation(0)
        elseif t == 75 then
            me.sprite:set_animation(3)
        elseif t == 83 or t == 98 then
            battle.play_sound(CUT)
            scene.fx(me, SLASH, me.panel_x + me.facing, me.panel_y, 0x18_0000)
        elseif t == 113 then
            battle.play_sound(CUT)
            rogue_column(me, me.panel_x + me.facing, 3)
        elseif t >= 116 and t <= 136 and (t - 116) % 5 == 0 then
            rogue_column(me, me.panel_x + (2 + (t - 116) // 5) * me.facing, 1)
        elseif t == 179 then
            me.sprite:set_animation(2)
        end
    end,
}

local BLADE = new.effect { id = "ss/cut", sprite = asset.sprite("wide-slash"), anim = 0, steps = 15 }
local CHARGE = new.effect { id = "ss/charge", sprite = asset.sprite("sword"), anim = 0, steps = 15 }
local WAVE = new.effect { id = "ss/wave", sprite = asset.sprite("sword-spark"), anim = 0, steps = 9 }
local STEP = asset.sound("ss-step")

local function front_center(me: Object): number
    for i = 6, 1, -1 do
        local x = if me.alliance == 0 then i else 7 - i
        local p = field.panel(x, 2)
        if p and p.alliance == me.alliance then
            return x
        end
    end
    return me.panel_x
end

-- Act86 collects both hit patterns before testing barriers. A panel shared
-- by the opening slash and the follow-up receives one combined hit.
local function submit(me: Object)
    for i = 1, 6 do
        local x = if me.alliance == 0 then i else 7 - i
        local cut = (x - me.state.count) * me.facing
        local shot = (x - me.panel_x) * me.facing
        for y = 1, 3 do
            local hits = if cut == 1 or cut == 2 then 1 else 0
            if y == me.panel_y and shot >= 1 and shot <= 3 then
                hits += 1
            end
            if hits > 0 then
                strike.panel(me, x, y, me.damage * hits, 0, 2)
            end
        end
    end
end

local star = scene.actor {
    id = "navis/ssrockman", sprite = asset.sprite("ssrockman"), duration = 257, player = true, hold = 15,
    tick = function(me: Object, _user: Object, t: number, _tier: number)
        if t == 0 then
            me.state.count = front_center(me)
            scene.place(me, me.state.count, 2)
            me.sprite:set_animation(2)
        elseif t == 4 then
            me.sprite:set_animation(1)
        elseif t == 34 then
            me.sprite:set_animation(0)
        elseif t == 64 then
            battle.play_sound(CUT)
            for i = 1, 2 do
                local x = me.panel_x + me.facing * i
                if field.valid(x, 2) then
                    scene.fx(me, BLADE, x, 2, 0x18_0000)
                end
            end
        elseif t == 104 then
            me.sprite:set_animation(2)
        elseif t == 138 then
            me.sprite:set_animation(1)
        elseif t == 178 then
            local victim = battle.player(1 - me.alliance)
            me.state.tx, me.state.ty = me.panel_x, me.panel_y
            if victim and victim.active and (victim.panel_x - me.panel_x) * me.facing > 0 then
                me.state.tx, me.state.ty = victim.panel_x - me.facing, victim.panel_y
            end
            if me.state.tx == me.panel_x and me.state.ty == me.panel_y then
                me.timer += 8
                me.sprite:set_animation(39)
            else
                battle.play_sound(STEP)
                me.sprite:set_animation(3)
            end
        elseif t == 182 then
            scene.place(me, me.state.tx, me.state.ty)
            me.sprite:set_animation(2)
        elseif t == 186 then
            me.sprite:set_animation(39)
        elseif t == 201 then
            battle.play_sound(CUT)
            scene.fx(me, CHARGE, me.panel_x, me.panel_y, 0x18_0000)
            me.sprite:set_animation(6)
        elseif t == 207 then
            submit(me)
            for i = 1, 3 do
                local x = me.panel_x + i * me.facing
                if field.valid(x, me.panel_y) then
                    scene.fx(me, WAVE, x, me.panel_y, 0x18_0000)
                end
            end
        elseif t == 223 then
            me.sprite:set_animation(1)
        elseif t == 253 then
            me.sprite:set_animation(3)
        end
    end,
}

return merge {
    scene.series("clockman", clock, "C", "null", { 120, 140, 160 }, true),
    scene.series("ssrockman", star, "S", "null", { 100 }, true),
    scene.series("rogue", rogue, "B", "null", { 60 }, true),
}
