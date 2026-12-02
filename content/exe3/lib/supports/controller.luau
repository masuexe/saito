--!strict
-- EXE3 NaviCust supports dimming controller (A6BE Dimming[0x18] = 0x080FA1C8).
-- Unlike EXE4-6, EXE3 Rush/Beat/Tango do NOT warp MegaMan out/in during dimming.

local beat = require("./beat")
local dimming_chips = require("@exelib/dimming")
local rush = require("./rush")
local tango = require("./tango")

local supports = {}

export type Support = "rush" | "beat" | "tango"

export type State = {
    support: Support,
    out: boolean,
    eaten: Chip?,
    telop_chip: Chip?,
}

local function wait_ticks(me: Object, ticks: number): boolean
    if me.phase_init == 0 then
        me.timer = ticks
        me.phase_init = 4
    end
    local t = me.timer - 1
    me.timer = math.max(t, 0)
    return t > 0
end

local function next_phase(me: Object, phase: number)
    me.phase, me.phase_init = phase, 0
end

local function sent(s: State): SupportActor
    if s.support == "rush" then
        return rush
    elseif s.support == "beat" then
        return beat
    else
        return tango
    end
end

-- A6BE 0x080FA204..0x080FA27C: 30t pre-wait -> spawn support & wait -> 30t + 10t post-wait -> undim.
local function effect(me: Object)
    local s = me.state :: State
    local p = me.phase
    if p == 0 then
        if not wait_ticks(me, 0x1E) then
            next_phase(me, 4)
        end
    elseif p == 4 then
        if me.phase_init == 0 then
            sent(s).spawn(me, s.eaten)
            me.phase_init = 4
        end
        if not s.out then
            next_phase(me, 8)
        end
    elseif p == 8 then
        if not wait_ticks(me, 0x1E) then
            next_phase(me, 0xC)
        end
    elseif p == 0xC then
        if not wait_ticks(me, 0x0A) then
            dimming_chips.done(me)
        end
    else
        error(string.format("EXE3 supports controller phase %#x out of range", p))
    end
end

supports.kind = new.kind {
    id = "support/controller",
    pool = "effect",
    state = { support = { "rush", "beat", "tango" }, out = "bool", eaten = "chip", telop_chip = "chip" },
    update = dimming_chips.phases { name = "EXE3 supports", effect = effect },
}

function supports.dimming(support: Support): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = battle.spawn(supports.kind, Vec3.zero)
        if not o then
            return nil
        end
        o.panel_x, o.panel_y = user.panel_x, user.panel_y
        o.element = spec.element
        o.related1 = user
        o.alliance = user.alliance
        o:set_damage_word(spec.damage)
        local s = o.state :: { support: Support, telop_chip: Chip? }
        s.support = support
        s.telop_chip = spec.chip
        return o
    end
end

return supports
