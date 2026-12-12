--!strict
-- EXE1 chip registry merge (`zeroed`, `invalid`, and playable chips and PAs).

local merge = require("@exelib/merge")

return merge {
    require("@self/zeroed"),
    require("@self/invalid"),
    require("@self/cannon"),
    require("@self/spreader"),
    require("@self/bomb"),
    require("@self/sword"),
    require("@self/impact"),
    require("@self/electric"),
    require("@self/shockwave"),
    require("@self/tower"),
    require("@self/arrow"),
    require("@self/ratton"),
    require("@self/support"),
    require("@self/overrides"),
    require("@self/field"),
    require("@self/navis"),
    require("@self/pa"),
}
