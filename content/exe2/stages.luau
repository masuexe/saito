--!strict
-- NetBattleEncounterTable (AE2E 08009C44 / AE2J 08009B04). Each pair
-- reverses just the two Navis. The stage objects always spawn in the same order.
local support = require("./chips/support")

-- PanelPatternTable (AE2E 08008DEC / AE2J 08008CAC), visible columns 1..6.
local normal = "normal normal normal normal normal normal"
local grass = "grass grass grass grass grass grass"
local ice = "ice ice ice ice ice ice"
local cracked = "cracked cracked cracked cracked cracked cracked"
local layouts = {
    [0] = { normal, normal, normal },
    [6] = { grass, grass, grass },
    [7] = { ice, ice, ice },
    [8] = { "grass grass poison poison grass grass", "grass poison poison poison poison grass", "grass grass poison poison grass grass" },
    [9] = { "poison poison grass grass poison poison", "poison poison grass grass poison poison", "poison poison grass grass poison poison" },
    [10] = { "poison grass grass grass grass poison", "poison grass grass grass grass poison", "poison grass grass grass grass poison" },
    [11] = { "normal lava normal normal lava normal", normal, "normal lava normal normal lava normal" },
    [12] = { "lava normal lava lava normal lava", normal, "lava normal lava lava normal lava" },
    [13] = { normal, "normal lava normal normal lava normal", normal },
    [14] = { normal, "normal normal magnet magnet normal normal", "normal magnet normal normal magnet normal" },
    [15] = { "normal normal magnet magnet normal normal", normal, "magnet magnet normal normal magnet magnet" },
    [16] = { normal, "normal magnet normal normal magnet normal", normal },
    [17] = { "normal normal magnet magnet normal normal", "normal magnet normal normal magnet normal", "magnet normal normal normal normal magnet" },
    [18] = { cracked, cracked, cracked },
    [19] = { "missing missing normal normal missing missing", normal, "normal missing normal normal missing normal" },
    [20] = { "normal normal missing missing normal normal", normal, "normal normal missing missing normal normal" },
    [21] = { "missing missing normal normal missing missing", "missing normal normal normal normal missing", normal },
}

-- Handles are assigned in key order. Keep the original eight keys and sort
-- all new ones after yumland-area so recorded matches retain their fields.
local stages: { [string]: StageDef } = {}

local function arena(layout: { string }, actors: { StageActor }): StageDef
    return {
        layout = layout,
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = actors,
    }
end

local function pair(first: number, pattern: number, x: number, y: number, other_y: number, blocks: { StageActor }?)
    local left: StageActor = { place = "navi", side = 0, x = x, y = y }
    local right: StageActor = { place = "navi", side = 1, x = 7 - x, y = other_y }
    local a: { StageActor } = { left, right }
    local b: { StageActor } = { right, left }
    if blocks then
        for _, block in blocks do
            table.insert(a, block)
            table.insert(b, block)
        end
    end
    local name = if first == 57 then "comp" else "zone-" .. first
    stages[name] = arena(layouts[pattern], a)
    stages["zone-" .. (first + 1)] = arena(layouts[pattern], b)
end

local function obstacles(kind: Kind, x1: number, y1: number, x2: number, y2: number): { StageActor }
    return { { place = kind, x = x1, y = y1 }, { place = kind, x = x2, y = y2 } }
end

-- One-based first record, pattern ID, left column, left/right rows, objects.
pair(1, 0, 2, 2, 2, obstacles(support.rock, 3, 3, 4, 1))
pair(3, 0, 2, 2, 2, obstacles(support.rock, 3, 2, 4, 2))
pair(5, 0, 2, 2, 2, obstacles(support.rock, 3, 1, 4, 3))
pair(7, 0, 1, 2, 2, obstacles(support.rock, 3, 3, 4, 3))
pair(9, 6, 1, 2, 2, obstacles(support.boulder, 2, 2, 5, 2))
pair(11, 6, 2, 2, 2, obstacles(support.boulder, 2, 1, 5, 1))
pair(13, 6, 2, 2, 2, obstacles(support.guardian, 1, 1, 6, 3))
pair(15, 6, 2, 2, 2, obstacles(support.guardian, 6, 1, 1, 3))
pair(17, 7, 2, 2, 2, obstacles(support.ice, 1, 1, 6, 1))
pair(19, 7, 2, 2, 2, obstacles(support.ice, 3, 1, 4, 3))
pair(21, 7, 2, 2, 2, obstacles(support.ice, 4, 3, 3, 3))
pair(23, 7, 1, 2, 2, obstacles(support.ice, 4, 1, 3, 3))
pair(25, 8, 1, 2, 2)
pair(27, 9, 3, 1, 3)
pair(29, 10, 2, 2, 2)
pair(31, 10, 2, 2, 2, obstacles(support.boulder, 3, 1, 4, 1))
pair(33, 11, 2, 2, 2)
pair(35, 12, 2, 2, 2)
pair(37, 13, 1, 2, 2, obstacles(support.metal, 3, 1, 4, 3))
pair(39, 13, 1, 2, 2, obstacles(support.metal, 4, 1, 3, 3))
pair(41, 14, 1, 1, 1)
pair(43, 15, 2, 2, 2)
pair(45, 16, 1, 2, 2)
pair(47, 17, 1, 2, 2)
pair(49, 18, 2, 2, 2)
pair(51, 19, 2, 2, 2)
pair(53, 20, 2, 2, 2)
pair(55, 21, 2, 2, 2)
for first = 57, 63, 2 do
    pair(first, 0, 2, 2, 2)
end

-- Previous releases also used these synthetic layouts for seven backgrounds.
local function retired_arena(outer: string, middle: string?): StageDef
    return arena({ outer, middle or normal, outer }, {
        { place = "navi", side = 0, x = 2, y = 2 },
        { place = "navi", side = 1, x = 5, y = 2 },
    })
end
stages["gas-comp"] = retired_arena("normal normal poison poison normal normal")
stages["bomb-comp"] = retired_arena("lava normal normal normal normal lava")
stages["mother-comp"] = retired_arena("normal normal magnet magnet normal normal")
stages["castle-comp"] = retired_arena("normal cracked normal normal cracked normal")
stages["airplane-comp"] = retired_arena("normal ice ice ice ice normal", "normal normal ice ice normal normal")
stages["yumland-area"] = retired_arena("grass grass normal normal grass grass")
stages["netopia-square"] = retired_arena("missing normal normal normal normal missing")

return stages
