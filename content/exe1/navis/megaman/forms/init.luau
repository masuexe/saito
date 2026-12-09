--!strict
-- EXE1 MegaMan form definitions (`base`, `heat`, `aqua`, `wood`).

local merge = require("@exelib/merge")

return merge {
    require("@self/base"),
    require("@self/armors"),
}
