--!strict
-- EXE2's 8 NetBattle random stage pool (`AE2E` `0x0802B78C` / `AE2J` `0x0802B608`, uniform weights 32 each = 256).

local stages = require("../stages")

local unique: { StageDef } = {
    stages["comp"],
    stages["gas-comp"],
    stages["bomb-comp"],
    stages["mother-comp"],
    stages["castle-comp"],
    stages["airplane-comp"],
    stages["yumland-area"],
    stages["netopia-square"],
}

local weighted: { StageDef } = {}
for _, stage in unique do
    for _ = 1, 32 do
        table.insert(weighted, stage)
    end
end

return {
    stages = weighted,
    first_round_stages = #weighted,
    match_stages = unique,
}
