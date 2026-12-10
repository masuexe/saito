--!strict
-- EXE2 Style Change pre-battle setup (`AE2E` `NaviStatsInit` `0x0801114C`, `BattleMegaManInit` `0x08085004`, `0x0802490E`):
--   - Normal (`0`): Null element, 100% HP, `custom_level = 5`, `mega_level = 5`, `giga_level = 5`.
--   - Guts (`1`): chosen element, 2x uncharged Buster (`2,4,6,8,10`), forced `Rapid = Lv.1` (`stats.rapid = 0`), `SuperArmor`.
--   - Custom (`2`): chosen element, `custom_level = 7`.
--   - Team (`3`): chosen element, `mega_level = 8`, `giga_level = 8`.
--   - Shield (`4`): chosen element, `FirstBarrier` (`barriers.barrier`) + `B + Back` `26f` pure Guard.
--   - HubStyle (`5`): Null element, `MaxHP = math.max(1, hp // 2)`, 2x Buster + forced `Rapid = Lv.1` + `SuperArmor`
--     + `custom_level = 10` + `mega_level = 8, giga_level = 8` + `FirstBarrier` (`barriers.barrier`) + `B + Back` `26f` Guard!

local api = require("./api")
local barriers = require("../lib/barriers")
local base_form = require("../navis/megaman/forms/base").base
local charged_shot = require("../navis/megaman/weapons/charged_shot")
local guards = require("../navis/megaman/weapons/guards")
local style_forms = require("../navis/megaman/forms/styles")

local styles = {}

local FORM_BY_TYPE: { [string]: FormDef } = {
    normal = base_form,
    guts = style_forms.guts,
    custom = style_forms.custom,
    team = style_forms.team,
    shield = style_forms.shield,
    hub = style_forms.hub,
}

-- Saito internal element byte: 0=null, 1=fire(heat), 2=aqua, 3=elec, 4=wood.
local ELEMENT_ID: { [string]: number } = {
    null = 0,
    heat = 1,
    aqua = 2,
    elec = 3,
    wood = 4,
}

local ELEMENT_CHARGE: { [string]: Weapon } = {
    heat = charged_shot.heat,
    aqua = charged_shot.aqua,
    elec = charged_shot.elec,
    wood = charged_shot.wood,
}

-- `00-00` 20 Palette Triplets (step `+3`, AE2E `0x08085050` & `0x08085FB8..0x08085FDC`):
--   0 Normal; 3,6,9,12 Heat/Aqua/Elec/Wood Guts; 15,18,21,24 Custom;
--   27,30,33,36 Team; 39,42,45,48 Shield; 51 HubStyle; 54 StoneBody; 57 Shadow!
local STYLE_BASE_PALETTE: { [string]: number } = {
    guts = 3,
    custom = 15,
    team = 27,
    shield = 39,
}

local ELEMENT_PALETTE_OFFSET: { [string]: number } = {
    heat = 0,
    aqua = 3,
    elec = 6,
    wood = 9,
}

function styles.round_setup(side: number)
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    local setup = rules.setup()
    local st: string = setup.style_type or "normal"
    local is_null_style = st == "normal" or st == "hub"
    local el: string = if is_null_style then "null" else (setup.style_element or "null")

    local form = FORM_BY_TYPE[st] or base_form
    stats.form = form
    stats.starting_form = form
    stats.element = ELEMENT_ID[el] or 0
    stats.buster_mult = 1
    stats.body_visual = 0
    stats.style_level = math.clamp(setup.style_level or 3, 1, 3)

    if st == "guts" then
        stats.buster_mult = 2
        stats.rapid = 0
        stats.super_armor = true
    elseif st == "custom" then
        stats.custom_level = 7
    elseif st == "team" then
        stats.mega_level = 8
        stats.giga_level = 8
    elseif st == "shield" then
        stats.first_barrier = barriers.barrier
        stats.back_special_weapon = guards.shield
    elseif st == "hub" then
        local half_hp = math.max(1, stats.max_hp // 2)
        stats.max_hp = half_hp
        stats.hp = half_hp
        stats.buster_mult = 2
        stats.rapid = 0
        stats.super_armor = true
        stats.custom_level = 10
        stats.mega_level = 8
        stats.giga_level = 8
        stats.first_barrier = barriers.barrier
        stats.back_special_weapon = guards.shield
    end

    -- AE2E `0x08089380`: Null-element Normal & HubStyle CANNOT charge when `buster_charge == 1` (`stats.charge == 0`)!
    if is_null_style then
        if stats.charge == 0 then
            stats.charge_shot_weapon = nil
        else
            stats.charge_shot_weapon = charged_shot.weapon
        end
    else
        stats.charge_shot_weapon = ELEMENT_CHARGE[el] or charged_shot.weapon
    end
end

function styles.navi_palette(side: number, _navi: Object): number?
    local stats = battle.navi(side)
    local bv = stats.body_visual
    local s = api.state(side)
    if bv == 1 or s.stone_ticks > 0 then
        return 54
    end
    if bv == 2 or s.shadow_ticks > 0 then
        return 57
    end
    local setup = rules.setup_of(side)
    local st: string = setup.style_type or "normal"
    if st == "normal" then
        return 0
    end
    if st == "hub" then
        return 51
    end
    local base = STYLE_BASE_PALETTE[st]
    if base == nil then
        return 0
    end
    local el: string = setup.style_element or "heat"
    return base + (ELEMENT_PALETTE_OFFSET[el] or 0)
end

function styles.overview(side: number, out: SetupOverview)
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    local setup = rules.setup_of(side)
    local st: string = setup.style_type or "normal"
    local is_null_style = st == "normal" or st == "hub"
    local el: string = if is_null_style then "null" else (setup.style_element or "null")
    out.attack_mult = stats.buster_mult or 1
    if is_null_style then
        out.charge_shot = { name = if stats.charge == 0 then "charge_shot.none" else "charge_shot.buster" }
    elseif ELEMENT_CHARGE[el] ~= nil then
        out.charge_shot = { name = "charge_shot." .. el }
    else
        out.charge_shot = { name = "charge_shot.buster" }
    end
    if st == "guts" then
        table.insert(out.abilities, { name = "style.buster_2x" })
        table.insert(out.abilities, { name = "style.rapid_1" })
        table.insert(out.abilities, { name = "style.super_armor" })
    elseif st == "shield" then
        table.insert(out.abilities, { name = "style.first_barrier" })
        table.insert(out.abilities, { name = "style.back_shield" })
        out.back_special = { name = "back_special.shield" }
    elseif st == "hub" then
        table.insert(out.abilities, { name = "style.buster_2x" })
        table.insert(out.abilities, { name = "style.rapid_1" })
        table.insert(out.abilities, { name = "style.super_armor" })
        table.insert(out.abilities, { name = "style.first_barrier" })
        table.insert(out.abilities, { name = "style.back_shield" })
        out.back_special = { name = "back_special.shield" }
    end
end

return styles
