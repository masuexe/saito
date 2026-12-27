--!strict
-- EXE2 complete chips index (298 library & Program Advance chips + `invalid` + `zeroed` = 300 keys).

local merge = require("@exelib/merge")

return merge {
    require("@self/body"),
    require("@self/bomb"),
    require("@self/cannon"),
    require("@self/field"),
    require("@self/invalid"),
    require("@self/navis"),
    require("@self/pa"),
    require("@self/punch"),
    require("@self/ranged"),
    require("@self/spreader"),
    require("@self/support").chips,
    require("@self/sword"),
    require("@self/wave"),
    require("@self/zeroed"),
}
