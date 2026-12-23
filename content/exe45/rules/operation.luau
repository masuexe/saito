--!strict
-- BR4J operation state. These clocks stop during time freeze, including the
-- freeze of the chip that sets a power. Each side owns its own timers.
local operation = {}
operation.GUN_CHARGE = 120

export type State = {
    mode: Chip?,
    mode_ticks: number,
    mode_sub: number,
    mode_timed: boolean,
    mark_ticks: number,
    mark_sub: number,
    mark_wait: number,
    mark_wait_init: boolean,
    power_ticks: number,
    power_element: number,
    black_weapon: boolean,
    gun_ticks: number,
}

operation.state = {
    mode = "chip",
    mode_ticks = "u16",
    mode_sub = "u8",
    mode_timed = "bool",
    mark_ticks = "u16",
    mark_sub = "u8",
    mark_wait = "i16",
    mark_wait_init = "bool",
    power_ticks = "u16",
    power_element = "u8",
    black_weapon = "bool",
    gun_ticks = "u8",
} :: StateSchema

function operation.of(side: number): State
    return rules.state_of(side) :: State
end

function operation.reset_marking_sub(s: State)
    s.mark_sub = 0
    s.mark_wait = 0
    s.mark_wait_init = false
end

function operation.cancel(s: State)
    s.mode = nil
    s.mode_ticks = 0
    s.mode_sub = 0
    s.mode_timed = false
    s.gun_ticks = 0
end

function operation.reset(side: number)
    local s = operation.of(side)
    operation.cancel(s)
    s.mark_ticks = 0
    operation.reset_marking_sub(s)
    s.power_ticks = 0
    s.black_weapon = false
end

function operation.tick(side: number)
    local s = operation.of(side)
    if s.mark_ticks > 0 then
        s.mark_ticks -= 1
        if s.mark_ticks == 0 then
            operation.reset_marking_sub(s)
        end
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
        if s.mode_ticks == 0 and s.mode_timed then
            -- BR4J 0x08027BE2 / 0x08027CD2 / 0x08027DCE cancel Cannon/Ball/Sword
            -- modes when +0x2E reaches 0; FinalGun (0x08027E98) ignores +0x2E.
            operation.cancel(s)
        end
    end
    if s.gun_ticks > 0 then
        s.gun_ticks -= 1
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
