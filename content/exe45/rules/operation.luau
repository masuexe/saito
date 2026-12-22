--!strict
-- BR4J operation state. These clocks stop during time freeze, including the
-- freeze of the chip that sets a power. Each side owns its own timers.
local operation = {}
operation.GUN_CHARGE = 120

export type State = {
    mode: Chip?,
    mode_ticks: number,
    mode_sub: number,
    mark_ticks: number,
    power_ticks: number,
    power_element: number,
    black_weapon: boolean,
    gun_ticks: number,
}

operation.state = {
    mode = "chip",
    mode_ticks = "u16",
    mode_sub = "u8",
    mark_ticks = "u16",
    power_ticks = "u16",
    power_element = "u8",
    black_weapon = "bool",
    gun_ticks = "u8",
} :: StateSchema

function operation.of(side: number): State
    return rules.state_of(side) :: State
end

function operation.cancel(s: State)
    s.mode = nil
    s.mode_ticks = 0
    s.mode_sub = 0
    s.gun_ticks = 0
end

function operation.reset(side: number)
    local s = operation.of(side)
    operation.cancel(s)
    s.mark_ticks = 0
    s.power_ticks = 0
    s.black_weapon = false
end

function operation.tick(side: number)
    local s = operation.of(side)
    if s.mark_ticks > 0 then
        s.mark_ticks -= 1
        -- BR4J 0x08024C7C -> 0x0800B8E8(2): refresh 2-tick invulnerability
        -- (complete damage immunity + flashing green glow at 0x08010D7C).
        local navi = battle.player(side)
        if navi ~= nil then
            navi:set_status_timer("invulnerable", 2)
            navi:set_status("invulnerable", true)
        end
    end
    if s.power_ticks > 0 then
        s.power_ticks -= 1
    end
    if s.mode_ticks > 0 then
        s.mode_ticks -= 1
        if s.mode_ticks == 0 then
            operation.cancel(s)
        elseif s.gun_ticks > 0 then
            s.gun_ticks -= 1
        end
    end
end

-- 0x080248C8 dispatches on the chip element. The additive bonus is
-- independent of the damage halfword (which carries the doubling flag).
local elements: { [string]: number } = { fire = 0, aqua = 1, elec = 2, wood = 3 }

function operation.chip_prepared(side: number, navi: Object, chip: Chip)
    local s = operation.of(side)
    if s.power_ticks == 0 or elements[chip.element or "null"] ~= s.power_element then
        return
    end
    if s.power_element == 0 or s.power_element == 2 then
        navi.extra += 40
    else
        navi.attack_damage = bit32.bor(navi.attack_damage, 0x8000)
    end
end

function operation.sword_pick(side: number): number
    return (rules.state_of(side) :: { sword_pick: number }).sword_pick
end

return operation
