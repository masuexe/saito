--!strict
-- EXE1 barrier visual object kind (`@exelib/barriers/visual`).

local visual = require("@exelib/barriers/visual")

return visual.make {
    id = "barrier-visual",
    blows = false,
    hides_off_field = false,
    mirror_owner_visibility = true,
}
