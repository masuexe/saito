--!strict
-- EXE2 save setup & validation (`AE2E` `0x02000DC0` & `0x02001120`):
--   - `hp`: `100..=1000` (default `1000`: `100 + 20 * HPMemory`)
--   - `reg_up`: `4..=50` (default `50`: `4 + RegUP1..3`)
--   - `buster_attack`, `buster_rapid`, `buster_charge`: `1..=5` (default `5`: `1 + PowerUP`, stored 0-based `0..4` in `NaviStats`)
--   - `style_level`: `1..=3` (default `3` = V3)

type Setup = {
    hp: number,
    reg_up: number,
    buster_attack: number,
    buster_rapid: number,
    buster_charge: number,
    style_type: string,
    style_element: string,
    style_level: number,
}

local MIN_HP, MAX_HP = 100, 1000
local MIN_REG_UP, MAX_REG_UP = 4, 50
local MIN_BUSTER, MAX_BUSTER = 1, 5
local MIN_STYLE_LV, MAX_STYLE_LV = 1, 3

local function round_setup(side: number)
    local stats = battle.navi(side)
    local setup = rules.setup() :: Setup
    local hp = math.clamp(setup.hp, 1, MAX_HP)
    stats.regular_memory = math.clamp(setup.reg_up, 0, MAX_REG_UP)
    stats.max_base_hp = hp
    stats.max_hp = hp
    stats.hp = hp
    stats.attack = math.clamp(setup.buster_attack, MIN_BUSTER, MAX_BUSTER) - 1
    stats.rapid = math.clamp(setup.buster_rapid, MIN_BUSTER, MAX_BUSTER) - 1
    stats.charge = math.clamp(setup.buster_charge, MIN_BUSTER, MAX_BUSTER) - 1
    stats.mega_level = 5
    stats.giga_level = 5
end

local function check_range(
    field_name: string,
    val: number,
    least: number,
    most: number,
    label: string,
    problem: (p: SetupProblem) -> ()
)
    if val < least or val > most then
        problem({
            kind = "range",
            field = field_name,
            value = val,
            least = least,
            most = most,
            text = string.format("%s %d: %s is %d to %d", field_name, val, label, least, most),
        })
    end
end

local function validate(side: number, problem: (p: SetupProblem) -> ())
    local setup = rules.setup_of(side) :: Setup
    check_range("hp", setup.hp, MIN_HP, MAX_HP, "MegaMan's base HP", problem)
    check_range("reg_up", setup.reg_up, MIN_REG_UP, MAX_REG_UP, "the Regular memory", problem)
    check_range("buster_attack", setup.buster_attack, MIN_BUSTER, MAX_BUSTER, "Buster Attack", problem)
    check_range("buster_rapid", setup.buster_rapid, MIN_BUSTER, MAX_BUSTER, "Buster Rapid", problem)
    check_range("buster_charge", setup.buster_charge, MIN_BUSTER, MAX_BUSTER, "Buster Charge", problem)
    check_range("style_level", setup.style_level, MIN_STYLE_LV, MAX_STYLE_LV, "Style Level", problem)

    local st = setup.style_type or "normal"
    local el = setup.style_element or "null"
    if st ~= "normal" and st ~= "hub" and el == "null" then
        problem({
            kind = "invalid",
            field = "style_element",
            text = string.format("style_element: %s Style requires an element (elec, heat, aqua, or wood)", st),
        })
    end
end

return {
    round_setup = round_setup,
    validate = validate,
    MAX_HP = MAX_HP,
    MAX_REG_UP = MAX_REG_UP,
    MAX_BUSTER = MAX_BUSTER,
    MAX_STYLE_LV = MAX_STYLE_LV,
}
