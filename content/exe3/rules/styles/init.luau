--!strict
-- EXE3 Style Change pre-battle setup (save byte 0x1881: `(style_type << 3) | element`; NaviStatsInit 0x0804735E).
-- Applies Style form, element, elemental/Ground charge shot, and Style passive abilities before NaviCust compilation.

local barriers = require("../lib/barriers")
local base_form = require("../navis/megaman/forms/base").base
local charged_shot = require("../navis/megaman/weapons/charged_shot")
local style_forms = require("../navis/megaman/forms/styles")

local styles = {}

local FORM_BY_TYPE: { [string]: FormDef } = {
    normal = base_form,
    guts = style_forms.guts,
    custom = style_forms.custom,
    team = style_forms.team,
    shield = style_forms.shield,
    ground = style_forms.ground,
    shadow = style_forms.shadow,
    bug = style_forms.bug,
}

-- Engine element numbers: 0=null, 1=fire(heat), 2=aqua, 3=elec, 4=wood.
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

-- Style-dependent NaviCust bonus color (on top of universal white, pink, yellow).
local STYLE_COLOR: { [string]: string? } = {
    normal = nil,
    guts = "red",
    custom = "blue",
    team = "green",
    shield = "blue",
    ground = "green",
    shadow = "red",
    bug = "dark",
}

function styles.allowed_color(style_type: string, color: string): boolean
    if color == "white" or color == "pink" or color == "yellow" then
        return true
    end
    return STYLE_COLOR[style_type] == color
end

function styles.round_setup(side: number)
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    local setup = rules.setup()
    local st: string = setup.style_type or "normal"
    local el: string = if st == "normal" then "null" else (setup.style_element or "null")

    local form = FORM_BY_TYPE[st] or base_form
    stats.form = form
    stats.starting_form = form
    stats.element = ELEMENT_ID[el] or 0
    stats.buster_mult = 1
    -- A6BE NaviStatsInit 0x080473B0: ability 0x0D (WeaponLV) starts at 0 for Shadow Style and 1 for all others.
    -- Final charge shot selection runs after NaviCust compilation in `styles.select_charge_shot`.
    stats.weapon_level = if st == "shadow" then 0 else 1

    -- Authentic EXE3 Style passives (A6BE NaviStatsInit 0x0804735E & battle init 0x080B04A2):
    -- Unlike EXE2, Guts does NOT grant innate SuperArmor (requires SprArmor NCP), and Shield/Shadow do NOT grant
    -- innate B+Left Shield/AntiDmg (require installing Shield/Block/Reflect/AntiDmg NCPs).
    if st == "guts" then
        stats.buster_mult = 2
    elseif st == "custom" then
        stats.custom_level = math.min(stats.custom_level + 1, 10)
    elseif st == "team" then
        stats.mega_level = math.min(stats.mega_level + 1, 10)
    elseif st == "shield" then
        -- A6BE 0x080B04A2..0x080B04B0: Shield Style starts with a 10 HP Barrier (FirstBar NCP upgrades to 100 HP).
        stats.first_barrier = barriers.barrier_10
    elseif st == "bug" then
        stats.bug_style = true
    end
end

-- A6BE 0x080B5544: select MegaMan's charged shot after NaviCust compilation (`WeapLV+1` modifies `weapon_level`).
-- WeaponLV == 0 (Shadow Style without WeapLV+1) overrides the Style's elemental charge shot with Shadow Invis;
-- installing WeapLV+1 raises WeaponLV to 1..3 and restores the Style's elemental (or Normal) charge shot.
function styles.select_charge_shot(side: number)
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    -- A6BE 0x080B5546..0x080B5554: NaviCust weapon bug (stat 0x0C = 1/2/3 from BrakChrg / WeapLV+1)
    -- takes priority over Shadow / Style elemental charge shots.
    local wbug: number = stats.weapon_bug or 0
    if wbug == 1 then
        stats.charge_shot_weapon = charged_shot.bug_rock_cube
        return
    elseif wbug == 2 then
        stats.charge_shot_weapon = charged_shot.bug_bubble
        return
    elseif wbug >= 3 then
        stats.charge_shot_weapon = charged_shot.bug_taunt
        return
    end
    local setup = rules.setup()
    local st: string = setup.style_type or "normal"
    local el: string = if st == "normal" then "null" else (setup.style_element or "null")
    local wlv: number = stats.weapon_level or 0
    if wlv == 0 then
        stats.charge_shot_weapon = charged_shot.shadow
    else
        local elem_charge = ELEMENT_CHARGE[el]
        if elem_charge ~= nil then
            stats.charge_shot_weapon = elem_charge
        elseif st == "ground" then
            stats.charge_shot_weapon = charged_shot.ground
        else
            stats.charge_shot_weapon = charged_shot.weapon
        end
    end
end

-- Battle MegaMan (00-00) palette indices (stride 3: +0 normal, +1 dimmed/no-charge, +2 white flash).
local ELEMENT_PALETTE: { [string]: number } = {
    elec = 3,
    heat = 6,
    aqua = 9,
    wood = 12,
}

local STYLE_PALETTE: { [string]: number } = {
    normal = 0,
    guts = 6,
    custom = 9,
    team = 27,
    shield = 24,
    ground = 18,
    shadow = 15,
    -- `00-00` anim 7 adds OAM part palette +15 (0+15=15 NullBug; Elec/Heat/Aqua/Wood 3/6/9/12 + 15 = 18/21/24/27).
    bug = 0,
}

function styles.navi_palette(side: number, _navi: Object): number?
    local setup = rules.setup_of(side)
    local st: string = setup.style_type or "normal"
    local el: string = setup.style_element or "null"
    if st == "normal" then
        return 0
    end
    return ELEMENT_PALETTE[el] or STYLE_PALETTE[st] or 0
end

local function add_ability(out: SetupOverview, name: string)
    local src: SetupSource = { name = name }
    table.insert(out.abilities, src)
end

local function add_bug(out: SetupOverview, name: string)
    local bug: SetupBug = { name = name }
    table.insert(out.bugs, bug)
end

function styles.overview(side: number, out: SetupOverview)
    local stats = battle.navi(side)
    if stats.navi.forms == nil then
        return
    end
    local setup = rules.setup_of(side)
    local st: string = setup.style_type or "normal"
    local el: string = if st == "normal" then "null" else (setup.style_element or "null")
    out.attack_mult = stats.buster_mult or 1
    local wbug: number = stats.weapon_bug or 0
    if wbug == 1 then
        out.charge_shot = { name = "charge_shot.bug_rock_cube" }
    elseif wbug == 2 then
        out.charge_shot = { name = "charge_shot.bug_bubble" }
    elseif wbug >= 3 then
        out.charge_shot = { name = "charge_shot.bug_taunt" }
    elseif (stats.weapon_level or 0) == 0 then
        out.charge_shot = { name = "charge_shot.shadow" }
    elseif ELEMENT_CHARGE[el] ~= nil then
        out.charge_shot = { name = "charge_shot." .. el }
    elseif st == "ground" then
        out.charge_shot = { name = "charge_shot.ground" }
    else
        out.charge_shot = { name = "charge_shot.buster" }
    end
    if st == "guts" then
        add_ability(out, "style.buster_2x")
        add_ability(out, "style.guts_machine_gun")
        out.b_button = { name = "b_button.guts_machine_gun" }
    elseif st == "shield" then
        add_ability(out, "style.first_barrier")
    elseif st == "ground" then
        add_ability(out, "style.charge_crack")
    elseif st == "shadow" then
        if (stats.weapon_level or 0) == 0 then
            add_ability(out, "style.charge_invis")
        end
    elseif st == "bug" then
        add_ability(out, "style.bug_perks")
        add_bug(out, "style.bug_drawbacks")
    end
end

return styles
