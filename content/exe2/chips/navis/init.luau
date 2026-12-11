--!strict
-- EXE2 Complete Mega Navi (58) & Giga Gospel (4) Chips (62 chips total).

local merge = require("@exelib/merge")

return merge {
    require("@self/part1_roll_guts"),
    require("@self/part1"),
    require("@self/part2"),
}
