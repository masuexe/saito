--!strict
-- EXE2 Field, Obstacle, Sensor, Cloud, Meteor, Summon & Guard Chips (30 chips).

local merge = require("@exelib/merge")

return merge {
    require("@self/guard_panlout"),
    require("@self/traps"),
    require("@self/sensors"),
    require("@self/summons"),
    require("@self/hole_summons"),
    require("@self/vortex"),
}
