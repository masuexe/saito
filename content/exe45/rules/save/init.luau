--!strict
-- EXE4.5 player setup defaults for RockMan (BR4J 0x0800EEF0[0] = 800 HP, Buster 1/1/1).

local save = {}

save.DEFAULT_HP = 800
save.MAX_HP = 1000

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
    buster_attack = 0,
    buster_rapid = 0,
    buster_charge = 0,
}

function save.round_setup(side: number)
    local setup = rules.setup_of(side)
    local stats = battle.navi(side)
    local hp = math.clamp(setup.hp or save.DEFAULT_HP, 100, save.MAX_HP)
    stats.hp = hp
    stats.max_hp = hp
    stats.attack = math.clamp(setup.buster_attack or 0, 0, 4)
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
    local hp = setup.hp or save.DEFAULT_HP
    if hp < 100 or hp > save.MAX_HP then
        problem({
            kind = "range",
            field = "hp",
            value = hp,
            least = 100,
            most = save.MAX_HP,
            text = string.format("hp %d out of range (100..=%d)", hp, save.MAX_HP),
        })
    end
end

return save
