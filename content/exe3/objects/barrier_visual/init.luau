--!strict
-- EXE3's barrier visual following a navi's active barrier/aura.

local common = require("@exelib/barriers/visual")

local visual = {}

local made = common.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    -- A6BE 0x080EE13E..0x080EE146: Barrier rows 1..4 have z_ofs = 0; Aura rows 6..8 have z_ofs = -4 (0xFC).
    -- `@exelib/barriers/visual` sets base `z = owner.z - 2px`, so +2 restores z_ofs = 0 and -2 gives z_ofs = -4.
    offset = function(_owner: Object, b: Barrier): (number, number)
        return 0, if b.threshold > 0 then -2 else 2
    end,
    stops_running_paused_in_fight = true,
    steps_paused = true,
    side_only = true,
}

visual.kind = made.kind
visual.spawn = made.spawn

return visual
