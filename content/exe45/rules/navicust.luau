--!strict
-- EXE4.5 has no installed NaviCust programs. Battle chips can still
-- change the live bug fields on a side's NaviStats.

local navicust = {}

function navicust.bug_kinds(_side: number): number
    return 0
end

function navicust.has_bug(_side: number): boolean
    return false
end

function navicust.clear_bugs(_side: number)
end

type State = { start_charge_shot: Weapon? }

navicust.state = { start_charge_shot = "weapon" } :: StateSchema

function navicust.round_start(side: number)
    local s = rules.state_of(side) :: State
    s.start_charge_shot = battle.navi(side).charge_shot_weapon
end

-- BugFix, BR4J 0x080AF590 -> 0x080AF5CE. Clear the drain from
-- BlackWeapon while preserving its buster, rapid and charge upgrades.
function navicust.fix_bugs(side: number)
    local stats = battle.navi(side)
    stats.move_bug = 0
    stats.buster_blanks = 0
    stats.hp_drain = 0
    stats.custom_drain = 0
    stats.panel_trail = 0xFF
    stats.charge_shot_weapon = (rules.state_of(side) :: State).start_charge_shot
end

return navicust
