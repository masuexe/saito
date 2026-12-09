--!strict
-- EXE1's 12 NetBattle stages (`AREE` 0x080050F4 / `gBattleState +0x0D` = FrameCounter % 12).
-- EXE1 panels only have normal, cracked, and broken states.

local ARENA_NAMES = {
    "comp",
    "school-comp",
    "waterworks-comp",
    "traffic-comp",
    "power-plant-comp",
    "www-comp",
    "internet",
    "lans-pc",
    "dexs-pc",
    "mayls-pc",
    "yais-pc",
    "rocket-comp",
}

local stages: { [string]: StageDef } = {}
for _, name in ARENA_NAMES do
    stages[name] = {
        layout = {
            "normal normal normal normal normal normal",
            "normal normal normal normal normal normal",
            "normal normal normal normal normal normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = {
            { place = "navi", side = 0, x = 2, y = 2 },
            { place = "navi", side = 1, x = 5, y = 2 },
        },
    }
end

return stages
