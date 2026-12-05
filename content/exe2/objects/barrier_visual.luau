--!strict
-- EXE2's barrier/aura visual (`0c-04` Barrier, `0c-1c` BblWrap, `0c-1d` LeafShld, `0c-1a` Auras;
-- Effect 0x2A @ AE2E `0x080BD72C`, table @ `0x080BD64C`) following a navi.

local common = require("@exelib/barriers/visual")

local visual = {}

local made = common.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    -- AE2E `Effect2A_BarrierVisual` (`0x080BD7AA..0x080BD7D2`) & `gBarrierVisualTable` (`0x080BD64C`):
    --   - Barrier / BblWrap / LeafShld (`+0x06 == 0`, `+0x03 == 0`): `y = owner.y`, `z = owner.z` (in front of MegaMan).
    --   - Threshold Auras (`+0x06 == 1`, `+0x03 == -4`): `y = owner.y - 1`, `z = owner.z - 4 + 1 = owner.z - 3` (behind MegaMan).
    y_offset = function(_owner: Object, b: Barrier): number
        return if b.threshold > 0 then -1 else 0
    end,
    offset = function(_owner: Object, b: Barrier): (number, number)
        return 0, if b.threshold > 0 then -2 else 0
    end,
    stops_running_paused_in_fight = true,
    steps_paused = true,
    side_only = true,
    mirror_owner_visibility = true,
}

visual.kind = made.kind
visual.spawn = made.spawn

return visual
