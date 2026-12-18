--!strict
local roster = require("../navis/roster")

local save = {}

-- Unspecified builds use full growth. Zero BusterUPs is a valid explicit
-- choice, so use a value outside the 0..4 upgrade range for automatic attack.
local AUTO_ATTACK = 0xFF
save.DEFAULT_HP = 0

save.schema = {
    action_r = { "buster", "charge", "shield" },
    action_l = { "buster", "charge", "shield" },
    hp = "u16",
    buster_attack = "u8",
    buster_rapid = "u8",
    buster_charge = "u8",
}

save.defaults = {
    action_r = "charge",
    action_l = "buster",
    hp = save.DEFAULT_HP,
    buster_attack = AUTO_ATTACK,
    buster_rapid = 0,
    buster_charge = 0,
}

function save.round_setup(side: number)
    local setup = rules.setup_of(side)
    local stats = battle.navi(side)
    local key = stats.navi.id
    local row = roster[key]
    local hp = if setup.hp == save.DEFAULT_HP then row.limit else math.clamp(setup.hp :: number, row.initial, row.limit)
    -- 0800E6C6..0800E720, the navi init hooks.
    stats.super_armor = key == "gutsman" or key == "metalman"
    stats.undershirt = key == "gutsman"
    stats.float_shoes = key == "roll" or key == "windman" or key == "metalman"
    stats.air_shoes = key == "windman"
    stats.hp = hp
    stats.max_hp = hp
    -- BR4J 080305C0 copies the current navi's item count to +5 before
    -- 08008E24 packs the link stats. BusterUP leaves rapid and charge alone.
    stats.attack = if setup.buster_attack == AUTO_ATTACK then row.buster_ups else math.clamp(setup.buster_attack :: number, 0, 4)
    stats.rapid = math.clamp(setup.buster_rapid or 0, 0, 4)
    stats.charge = math.clamp(setup.buster_charge or 0, 0, 4)
    stats.mega_level = 5
    stats.giga_level = 1
    stats.sun = true
end

function save.validate(side: number, problem: (p: SetupProblem) -> ())
    local setup = rules.setup_of(side)
    if setup.action_r == setup.action_l then
        problem({ kind = "twice", field = "action_l", text = "R and L must use different actions" })
    end
    local hp = setup.hp
    local row = roster[battle.navi(side).navi.id]
    if hp ~= 0 and (hp < row.initial or hp > row.limit) then
        problem({
            kind = "range",
            field = "hp",
            value = hp,
            least = row.initial,
            most = row.limit,
            text = string.format("hp %d out of range (%d..=%d)", hp, row.initial, row.limit),
        })
    end
end

return save
