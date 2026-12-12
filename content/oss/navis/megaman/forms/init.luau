--!strict
-- The player constructor selects sprite 0 or 116 from the character byte.

local merge = require("@exelib/merge")

return merge {
    require("@self/base"),
    require("@self/star"),
}
