--!strict
-- EXE3's barrier visual following a navi's active barrier/aura.

local common = require("@exelib/barriers/visual")

local visual = {}

local made = common.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    -- A6BE 0x080EE132..0x080EE15A (`BarrierVisualTable` at 0x080EDFF4):
    --   - Plain barriers / BubbleWrap (`+0x06 == 0`, `+0x03 == 0`): `y = owner.y`, `z = owner.z` (drawn in front of MegaMan).
    --   - Auras (`+0x06 == 1`, `+0x03 == -4`): `y = owner.y - 1`, `z = owner.z - 5` (drawn behind MegaMan at z_ofs = -4).
    y_offset = function(_owner: Object, b: Barrier): number
        return if b.threshold > 0 then -1 else 0
    end,
    offset = function(_owner: Object, b: Barrier): (number, number)
        return 0, if b.threshold > 0 then -4 else 0
    end,
    stops_running_paused_in_fight = true,
    steps_paused = true,
    side_only = true,
    mirror_owner_visibility = true,
}

visual.kind = made.kind
visual.spawn = made.spawn

return visual
