--!strict
-- BR4J list 2 (0x08021DB0). Read the same ordered sequences as the folder editor.
local chips = require("../../chips")

type Recipe = { result: Chip, seq: { Chip } }
local RECIPES: { Recipe } = {}
for _, chip in chips do
    for _, recipe in chip.program_advances or {} do
        RECIPES[recipe.order + 1] = { result = chip, seq = recipe.sequence }
    end
end

local pa = {}

--- Try matching a contiguous 3-chip sequence inside `seq` (`1..count`).
--- Mirrors `BR4J CheckProgramAdvance` (`0x0801F7F8`, flag `0x1E30` clear -> list 2).
function pa.match(seq: { Chip? }, count: number): Chip?
    if count < 3 then
        return nil
    end
    for start = 1, count - 2 do
        local c1, c2, c3 = seq[start], seq[start + 1], seq[start + 2]
        if c1 ~= nil and c2 ~= nil and c3 ~= nil then
            for _, r in RECIPES do
                if r.seq[1] == c1 and r.seq[2] == c2 and r.seq[3] == c3 then
                    return r.result
                end
            end
        end
    end
    return nil
end

return pa
