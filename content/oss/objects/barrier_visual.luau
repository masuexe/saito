--!strict
-- OSS barrier visual object kind (`@exelib/barriers/visual`).

local visual = require("@exelib/barriers/visual")

return visual.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    mirror_owner_visibility = true,
    y_offset = function(_owner: Object, b: Barrier): number
        return if b.threshold > 0 then -1 else 0
    end,
}
