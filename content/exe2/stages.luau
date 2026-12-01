--!strict
-- EXE2's 8 NetBattle stages (AE2E 0x0802B78C / AE2J 0x0802B608, uniform weights 8x32):
-- comp (BG 0), gas-comp (BG 1), bomb-comp (BG 2), mother-comp (BG 3),
-- castle-comp (BG 5), airplane-comp (BG 8), yumland-area (BG 21), netopia-square (BG 24).

local stages: { [string]: StageDef } = {
    ["comp"] = {
        layout = {
            "normal normal normal normal normal normal",
            "normal normal normal normal normal normal",
            "normal normal normal normal normal normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["gas-comp"] = {
        layout = {
            "normal normal poison poison normal normal",
            "normal normal normal normal normal normal",
            "normal normal poison poison normal normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["bomb-comp"] = {
        layout = {
            "lava normal normal normal normal lava",
            "normal normal normal normal normal normal",
            "lava normal normal normal normal lava",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["mother-comp"] = {
        layout = {
            "normal normal magnet magnet normal normal",
            "normal normal normal normal normal normal",
            "normal normal magnet magnet normal normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["castle-comp"] = {
        layout = {
            "normal cracked normal normal cracked normal",
            "normal normal normal normal normal normal",
            "normal cracked normal normal cracked normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["airplane-comp"] = {
        layout = {
            "normal ice ice ice ice normal",
            "normal normal ice ice normal normal",
            "normal ice ice ice ice normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["yumland-area"] = {
        layout = {
            "grass grass normal normal grass grass",
            "normal normal normal normal normal normal",
            "grass grass normal normal grass grass",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
    ["netopia-square"] = {
        layout = {
            "missing normal normal normal normal missing",
            "normal normal normal normal normal normal",
            "missing normal normal normal normal missing",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = { { place = "navi", side = 0, x = 2, y = 2 }, { place = "navi", side = 1, x = 5, y = 2 } },
    },
}

return stages
