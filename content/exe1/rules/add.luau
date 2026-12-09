--!strict
-- EXE1 Custom Screen ADD button (`slot 11`, `AREE` 0x08015C34 & 0x08015E2C):
--   - Hand size starts at `5` (`custom_level = 5`) and temporarily expands `+5` up to `15`.
--   - Does NOT require picking chips (selectable whenever `hand_size < 15`), sacrifices the turn,
--     and discards `0` chips from the hand.

local add = {}

local MAX_HAND_SIZE = 15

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
