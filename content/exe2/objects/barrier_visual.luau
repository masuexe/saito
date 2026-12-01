--!strict
-- EXE2's barrier/aura visual (`0c-04` Barrier, `0c-1c` BblWrap, `0c-1d` LeafShld, `0c-1a` Auras;
-- Effect 0x2A @ AE2E `0x080BD72C`, table @ `0x080BD64C`) following a navi.

local common = require("@exelib/barriers/visual")

local visual = {}

local made = common.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    offset = function(_owner: Object, b: Barrier): (number, number)
        -- `@exelib/barriers/visual` sets `(p.x, p.y - 2, p.z - 2)` and adds `(ax, 0, ay)`:
        --   - Barrier / BblWrap / LeafShld (`threshold == 0`): `(0, +2)` -> `(p.x, p.y - 2, p.z)`
        --   - Threshold Auras (`threshold > 0`): `(0, -1)` -> `(p.x, p.y - 2, p.z - 3)` (`AE2E` `z - 3px`)
        return 0, if b.threshold > 0 then -1 else 2
    end,
    stops_running_paused_in_fight = true,
    steps_paused = true,
    side_only = true,
}

visual.kind = made.kind
visual.spawn = made.spawn

return visual
