--!strict
-- EXE3's Custom Screen ADD button (slot 11) and hand size computation (base Custom level + ADD bonus, capped at 10).
-- Uses Track B's Gen-1 Custom Screen ADD APIs: `custom.start_add`, `custom.cancel_add`, `custom.is_adding`,
-- `custom.add_bonus`.

local bug_style = require("./styles/bug_style")

local add = {}

local MAX_HAND_SIZE = 10

-- Effective hand size when the Custom Screen opens: Bug Style Custom-10 perk, or NaviStats custom_level
-- (5 base + Custom Style + Custom1/2, up to 10 in EXE3) plus persistent round ADD bonus, capped at 10.
function add.hand_size(side: number): number?
    if bug_style.has_custom_10(side) then
        return MAX_HAND_SIZE
    end
    local stats = battle.navi(side)
    local base = math.min(stats.custom_level, MAX_HAND_SIZE)
    local bonus = custom.add_bonus(side)
    return math.min(base + bonus, MAX_HAND_SIZE)
end

-- Slot 11 ADD button definition.
add.buttons = {
    add = {
        slot = 11,
        shown = function(_side: number): boolean
            return true
        end,
        state = function(side: number): "selectable" | "unavailable"
            local total = add.hand_size(side) or 5
            if total >= MAX_HAND_SIZE or #custom.picks(side) == 0 then
                return "unavailable"
            end
            return "selectable"
        end,
        pressed = function(side: number)
            local total = add.hand_size(side) or 5
            if total >= MAX_HAND_SIZE or #custom.picks(side) == 0 then
                custom.refuse(side)
                return
            end
            custom.confirm_add(side)
        end,
    } :: ButtonSpec,
}

return add
