--!strict
-- EXE2's MegaMan forms (base Normal Style + 5 Style Change forms: Guts, Custom, Team, Shield, HubStyle).

local merge = require("@exelib/merge")

return merge {
    require("@self/base"),
    require("@self/styles"),
}
