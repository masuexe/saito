--!strict
local barriers = require("../lib/barriers")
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
    -- BR4J 0800E448 dispatches Controller 3 through 0800E74A to
    -- 0800E784. The older 0800E668 table only applies to Controller 2.
    stats.super_armor = key == "metalman" or key == "junkman" or key == "knightman"
    stats.undershirt = key == "gutsman"
    stats.float_shoes = key == "roll" or key == "windman" or key == "metalman"
        or key == "starman" or key == "shadowman" or key == "elecman" or key == "bass"
    stats.air_shoes = key == "windman"
    -- 0800E4AC consumes NaviStats +21 once on entry. The idle hook
    -- reapplies the innate flags without raising another barrier.
    stats.first_barrier = if key == "roll" then barriers.barrier_10 elseif key == "bass" then barriers.barrier_100 else nil
    stats.hp = hp
    stats.max_hp = hp
    -- BR4J 080305C0 copies the current navi's item count to +5 before
    -- 08008E24 packs the link stats. BusterUP leaves rapid and charge alone.
    stats.attack = if setup.buster_attack == AUTO_ATTACK then row.buster_ups else math.clamp(setup.buster_attack :: number, 0, row.buster_ups)
    stats.rapid = save.defaults.buster_rapid
    stats.charge = save.defaults.buster_charge
    stats.mega_level = 5
    stats.giga_level = 1
    stats.sun = true
end

function save.validate(side: number, problem: (p: SetupProblem) -> ())
    local setup = rules.setup_of(side)
    if setup.action_r == setup.action_l then
        problem({ kind = "twice", field = "action_l", text = "R and L must use different actions" })
    end
    local row = roster[battle.navi(side).navi.id]
    local function check_range(field: string, value: number, least: number, most: number)
        if value < least or value > most then
            problem({
                kind = "range",
                field = field,
                value = value,
                least = least,
                most = most,
                text = string.format("%s %d out of range (%d..=%d)", field, value, least, most),
            })
        end
    end
    if setup.hp ~= save.DEFAULT_HP then
        check_range("hp", setup.hp, row.initial, row.limit)
    end
    if setup.buster_attack ~= AUTO_ATTACK then
        check_range("buster_attack", setup.buster_attack, 0, row.buster_ups)
    end
    -- BlackWeapon raises both during the fight, never in the starting build.
    check_range("buster_rapid", setup.buster_rapid, 0, 0)
    check_range("buster_charge", setup.buster_charge, 0, 0)
end

local function add_ability(out: SetupOverview, name: string)
    local source: SetupSource = { name = name }
    table.insert(out.abilities, source)
end

function save.overview(side: number, out: SetupOverview)
    local stats = battle.navi(side)
    if stats.super_armor then
        add_ability(out, "super_armor")
    end
    if stats.undershirt then
        add_ability(out, "undershirt")
    end
    if stats.float_shoes then
        add_ability(out, "float_shoes")
    end
    if stats.air_shoes then
        add_ability(out, "air_shoes")
    end
    if stats.first_barrier == barriers.barrier_10 then
        add_ability(out, "first_barrier.barrier/10")
    elseif stats.first_barrier == barriers.barrier_100 then
        add_ability(out, "first_barrier.barrier/100")
    end
end

return save
