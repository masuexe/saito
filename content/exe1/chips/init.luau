--!strict
-- EXE1 chip registry merge (`zeroed`, `invalid`, and the 21 vertical-slice chips).

local merge = require("@exelib/merge")

return merge {
    require("@self/zeroed"),
    require("@self/invalid"),
    require("@self/cannon"),
    require("@self/sword"),
    require("@self/tower"),
    require("@self/support"),
    require("@self/navis"),
    require("@self/pa"),
}
