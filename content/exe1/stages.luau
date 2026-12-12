--!strict
-- SpawnBattleSide (AREE 0x080050F4 / AREJ 0x080050E4). The host sends
-- one index for both the starting squares and the ordered list of rocks.
local rocks = require("./objects/rock")

local function brittle(x: number, y: number): StageActor
    return { place = rocks.kind, x = x, y = y, hp = 1 }
end

local function hard(x: number, y: number): StageActor
    return { place = rocks.kind, x = x, y = y, hp = 500 }
end

local function arena(x: number, y: number, blocks: { StageActor }): StageDef
    local actors: { StageActor } = {
        { place = "navi", side = 0, x = x, y = y },
        { place = "navi", side = 1, x = 7 - x, y = 4 - y },
    }
    for _, block in blocks do
        table.insert(actors, block)
    end
    return {
        layout = {
            "normal normal normal normal normal normal",
            "normal normal normal normal normal normal",
            "normal normal normal normal normal normal",
        },
        panel_pattern = 0x38,
        mode = 0,
        battle_number = 0,
        effects = 0x0000088C,
        actors = actors,
    }
end

-- AREE 0x08005128 / AREJ 0x08005118. Some pairs differ only in spawn order.
return {
    comp = arena(1, 2, { brittle(3, 2), brittle(4, 2), hard(4, 1), hard(3, 3) }),
    ["school-comp"] = arena(1, 2, { brittle(4, 2), brittle(3, 2), hard(3, 1), hard(4, 3) }),
    ["waterworks-comp"] = arena(2, 2, { hard(3, 2), hard(4, 2) }),
    ["traffic-comp"] = arena(2, 2, { hard(4, 2), hard(3, 2) }),
    ["power-plant-comp"] = arena(2, 3, { brittle(3, 2), brittle(4, 2), hard(2, 2), hard(5, 2) }),
    ["www-comp"] = arena(2, 3, { brittle(4, 2), brittle(3, 2), hard(5, 2), hard(2, 2) }),
    internet = arena(1, 2, { hard(2, 2), hard(5, 2) }),
    ["lans-pc"] = arena(1, 2, { hard(5, 2), hard(2, 2) }),
    ["dexs-pc"] = arena(2, 3, { hard(2, 1), hard(5, 3) }),
    ["mayls-pc"] = arena(2, 1, { hard(5, 1), hard(2, 3) }),
    ["yais-pc"] = arena(2, 2, { brittle(3, 1), brittle(4, 2), hard(4, 1), hard(3, 2) }),
    ["rocket-comp"] = arena(2, 2, { brittle(4, 1), brittle(3, 2), hard(3, 1), hard(4, 2) }),
}
