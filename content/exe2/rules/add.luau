--!strict
-- EXE2's Custom Screen ADD button (slot 11) and hand size computation (`AE2E` `0x08004D9E` & `0x0800AE5C`):
--   - Normal / Guts / Team / Shield start at `custom_level = 5`.
--   - Custom Style starts at `custom_level = 7`.
--   - HubStyle starts at `custom_level = 10` (DO NOT clamp `stats.custom_level` to 8!).
--   - Pressing ADD (`slot 11`) permanently expands `hand_size` for the entire round by `#custom.picks(side)` (up to 10).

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
            if total >= MAX_HAND_SIZE or #custom.picks(side) < 1 then
                return "unavailable"
            end
            return "selectable"
        end,
        pressed = function(side: number)
            local total = add.hand_size(side) or 5
            if total >= MAX_HAND_SIZE or #custom.picks(side) < 1 then
                custom.refuse(side)
                return
            end
            custom.confirm_add(side)
        end,
    } :: ButtonSpec,
}

return add
