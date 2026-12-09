--!strict
-- EXE1 link-battle random stage selection across the 12 NetBattle stages.

local stages = require("../stages")

local arena_list = {
    stages["comp"],
    stages["school-comp"],
    stages["waterworks-comp"],
    stages["traffic-comp"],
    stages["power-plant-comp"],
    stages["www-comp"],
    stages["internet"],
    stages["lans-pc"],
    stages["dexs-pc"],
    stages["mayls-pc"],
    stages["yais-pc"],
    stages["rocket-comp"],
}

return {
    stages = arena_list,
    first_round_stages = #arena_list,
    match_stages = arena_list,
    pools = {},
}
