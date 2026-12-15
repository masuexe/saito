--!strict
-- EXE4.5 SP navi chip damage: uses base (top) SP damage tier.

local sp_chips = {}

function sp_chips.damage(_side: number, chip: Chip): number
    local by_time = (chip :: any).sp :: { number }
    return by_time[1] or 0
end

return sp_chips
