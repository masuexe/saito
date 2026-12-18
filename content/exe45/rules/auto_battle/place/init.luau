--!strict
-- EXE4.5 auto-battle positioning dispatcher (`place`).

local c = require("@self/common")
local merge = require("@exelib/merge")
local part1 = require("@self/part1")
local part2 = require("@self/part2")

export type State = {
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

local CLASSES: { [string]: ClassDef } = merge { part1, part2 }

local place = {}
place.start = c.start
place.skip_target = c.skip_target
place.cannon_aim_panel = c.cannon_aim_panel

function place.step(navi: Object, s: State): boolean
    s.place_busy = true
    local class = c.record(c.chip_of(s)).class
    local handler = CLASSES[class]
    if handler == nil then
        error(string.format("unknown positioning class %s", class))
    end
    if type(handler) == "function" then
        (handler :: Step)(navi, s)
    else
        local step = (handler :: { [number]: Step })[s.place_step]
        if step == nil then
            error(string.format("positioning class %s step %#x out of range", class, s.place_step))
        end
        step(navi, s)
    end
    return s.place_busy
end

return place
