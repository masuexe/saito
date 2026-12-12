--!strict
-- OV0 0x02067562 and 0x02067834. ADD keeps the five chips and grows the next hand to ten.

local add = {}

local MAX_HAND_SIZE = 10

function add.hand_size(side: number): number?
    local stats = battle.navi(side)
    local bonus = custom.add_bonus(side)
    return math.min(stats.custom_level + bonus, MAX_HAND_SIZE)
end

add.buttons = {
    add = {
        slot = 11,
        shown = function(_side: number): boolean
            return true
        end,
        state = function(side: number): "selectable" | "unavailable"
            local total = add.hand_size(side) or 5
            if total >= MAX_HAND_SIZE then
                return "unavailable"
            end
            return "selectable"
        end,
        pressed = function(side: number)
            local total = add.hand_size(side) or 5
            if total >= MAX_HAND_SIZE then
                custom.refuse(side)
                return
            end
            custom.confirm_add(side)
        end,
    } :: ButtonSpec,
}

return add
