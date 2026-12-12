--!strict
-- OSS save/build setup schema, bounds validation, and NaviStats initialization.
-- Buster stats `1..=5` map to 0-based `0..=4` in `NaviStats` (matching `gPlayerState +0x14..+0x16`
-- and `BattleNaviStats +0x09..+0x0B`). The SS buster charges even at level 1.

local forms = require("../navis/megaman/forms")
local charged_shot = require("../navis/megaman/weapons/charged_shot")

local save = {}

save.MIN_HP = 100
save.MAX_HP = 1000
save.MIN_BUSTER = 1
save.MAX_BUSTER = 5

save.schema = {
    hp = "u16",
    buster_attack = "u8",
    buster_rapid = "u8",
    buster_charge = "u8",
}

save.defaults = {
    hp = 1000,
    buster_attack = 5,
    buster_rapid = 5,
    buster_charge = 5,
}

function save.validate(side: number, problem: (p: SetupProblem) -> ())
    local s = rules.setup_of(side)
    if s.hp < save.MIN_HP or s.hp > save.MAX_HP then
        problem({
            kind = "range",
            field = "hp",
            value = s.hp,
            least = save.MIN_HP,
            most = save.MAX_HP,
            text = string.format("hp: %d must be between %d and %d", s.hp, save.MIN_HP, save.MAX_HP),
        })
    end
    for _, key in { "buster_attack", "buster_rapid", "buster_charge" } do
        local v = s[key]
        if v < save.MIN_BUSTER or v > save.MAX_BUSTER then
            problem({
                kind = "range",
                field = key,
                value = v,
                least = save.MIN_BUSTER,
                most = save.MAX_BUSTER,
                text = string.format("%s: %d must be between %d and %d", key, v, save.MIN_BUSTER, save.MAX_BUSTER),
            })
        end
    end
end

function save.round_setup(side: number)
    local s = rules.setup_of(side)
    local stats = battle.navi(side)
    stats.max_base_hp = s.hp
    stats.max_hp = s.hp
    stats.hp = s.hp
    stats.attack = math.clamp(s.buster_attack, save.MIN_BUSTER, save.MAX_BUSTER) - 1
    stats.rapid = math.clamp(s.buster_rapid, save.MIN_BUSTER, save.MAX_BUSTER) - 1
    stats.charge = math.clamp(s.buster_charge, save.MIN_BUSTER, save.MAX_BUSTER) - 1
    local star = s.character == "star"
    local form = if star then forms.star else forms.base
    stats.form, stats.starting_form = form, form
    -- B6XJ OV0 0x0206ECC8 writes zero for both characters.
    stats.element = 0
    stats.charge_shot_weapon = if star then forms.star.weapons.charge_shot elseif stats.charge == 0 then nil else charged_shot.weapon
    stats.mega_level = 5
    stats.giga_level = 0
    stats.custom_level = 5
    stats.regular_memory = 0
end

return save
