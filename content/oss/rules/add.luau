--!strict
-- OV0 0x02067562 and 0x02067834. ADD keeps the five chips and grows the next hand to ten.

local add = {}

local MAX_HAND_SIZE = 10

function add.hand_size(side: number): number?
    local stats = battle.navi(side)
    local bonus = custom.add_bonus(side)
    return math.min(stats.custom_level + bonus, MAX_HAND_SIZE)
end

-- OV0 0x02067A78 dims ADD after a pick and 0x020674C0 blocks entering it.
local function can_add(side: number): boolean
    return (add.hand_size(side) or 5) < MAX_HAND_SIZE and #custom.picks(side) == 0
end

add.buttons = {
    add = {
        slot = 11,
        shown = function(_side: number): boolean
            return true
        end,
        state = function(side: number): "selectable" | "unavailable"
            return if can_add(side) then "selectable" else "unavailable"
        end,
        pressed = function(side: number)
            if not can_add(side) then
                custom.refuse(side)
                return
            end
            custom.confirm_add(side)
        end,
    } :: ButtonSpec,
}

return add
