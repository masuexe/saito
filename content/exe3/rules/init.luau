--!strict
-- EXE3's rules definition: Style Change setup, 5x5 NaviCust, 30-chip folder, Custom Screen ADD mode,
-- Bug Style battle-start rolls, Rush/Beat/Tango active supports, AntiDmg/Shadow/EverCrse guards,
-- DarkHole/DarkLicense & Style-element chip checks, single-global NavRcycl, and 300-tick Zeta PAs.

local add = require("@self/add")
local api = require("@self/api")
local breeder = require("./chips/viruses/breeder")
local bug_style = require("@self/styles/bug_style")
local crsshld_bite = require("./objects/crsshld_bite")
local folder = require("@self/folder")
local fresh_stats = require("@self/fresh_stats")
local guards = require("./navis/megaman/weapons/guards")
local invalid = require("./chips/invalid").invalid
local legality = require("@self/legality")
local legality_check = require("@exelib/legality")
local navicust = require("@self/navicust")
local save = require("@self/save")
local styles = require("@self/styles")

require("@self/builds")
require("@self/rulesets")

local SLASH_BIT = 0x00002000
local FOLDRBAK_ONCE = 0x0004_0000
local SHADOW_SHADER = 0xFFFF
local APPEAR_SOUND = asset.sound("appear")

local DARK_CHIPS: { [string]: boolean } = {
    darkaura = true,
    bass = true,
    serenade = true,
    ["bass-137"] = true,
}

-- E3-04a (JP GBA / Legacy Collection): Program Advances recordable and recyclable by NavRcycl
-- without gaining `ChipFlags::NAVI` (so Navi+20/40 still does not boost them).
local NAVRCYCL_PAS: { [string]: boolean } = {
    bigheart = true,
    prixpowr = true,
    bodygrd = true,
}

local STYLE_ELEMENT_CHIPS: { [string]: string } = {
    standout = "heat",
    salamndr = "heat",
    watrline = "aqua",
    fountain = "aqua",
    ligtning = "elec",
    bolt = "elec",
    gaiaswrd = "wood",
    gaiablad = "wood",
}

local state: StateSchema = {
    bug_counts = {
        move = "u8",
        hp = "u8",
        custom = "u8",
        panel = "u8",
        gauge = "u8",
        encounter = "u8",
        buster = "u8",
        support = "u8",
        weapon = "u8",
        result = "u8",
        auto_chip = "u8",
        panel_trail = "u8",
        hub = "u8",
        custom_down = "u8",
    } :: StateSchema,
    bug_custom_10 = "bool",
    bug_invuln_pending = "bool",
    anti_dmg_stance = "u8",
    trap_kind = { "none", "anti_damage", "anti_sword", "anti_navi", "anti_recovery" },
    trap_damage = "u16",
    shadow_ticks = "u16",
    dark_hole_ticks = "u16",
    last_navi_chip = "chip",
    last_navi_bonus = "u16",
    navrcycl_suppressed = "bool",
    navrcycl_active = "bool",
    navrcycl_bonus = "u16",
    foldrbak_used = "bool",
    zeta_chip = "chip",
    zeta_canon_tier = "u8",
    evercrse_ticks = "u16",
    evercrse_damage = "u16",
    guts_mg_armor = "u8",
    b_full_charge = "bool",
    chip_b_full_charge = "bool",
    initial_folder = schema.list({ chip = "chip", code = "code" }, 30),
}

local function has_flag(chip: Chip, flag: string): boolean
    local flags = chip.flags
    return flags ~= nil and table.find(flags, flag) ~= nil
end

local function chip_allowed(side: number, chip: Chip?): boolean
    if chip == nil then
        return true
    end
    local cid = chip.id or ""
    if cid == "" then
        return true
    end
    local s = api.state(side)
    if s.navrcycl_active then
        return true
    end
    if cid == "navrcycl" then
        local last, _ = api.last_navi_chip()
        return last ~= nil
    end
    if cid == "foldrbak" and bit32.btest(battle.effects(), FOLDRBAK_ONCE) and s.foldrbak_used then
        return false
    end
    if DARK_CHIPS[cid] then
        return api.has_dark_access(side)
    end
    local req_elem = STYLE_ELEMENT_CHIPS[cid]
    if req_elem ~= nil then
        return api.style_element(side) == req_elem
    end
    return true
end

local rules: Rules = {
    stats = {
        pa_countdown = "chip",
        pa_ticks = "u16",
        buster_mult = "u8",
        move_bug = "u8",
        auto_chip = "bool",
        bug_style = "bool",
        brake_charge = "bool",
        brake_buster = "bool",
        shadow_shoes = "bool",
        dark_license = "bool",
        weapon_level = "u8",
        weapon_bug = "u8",
        stage_panel = "u8",
    },
    setup = {
        version = { "white", "blue" },
        navi = "navi",
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        hp = "u16",
        reg_up = "u8",
        style_type = { "normal", "guts", "custom", "team", "shield", "ground", "shadow", "bug" },
        style_element = { "null", "elec", "heat", "aqua", "wood" },
        navicust_programs = schema.list({
            program = "navicust_programs",
            color = { "white", "pink", "yellow", "red", "blue", "green", "orange", "purple", "dark" },
            x = "u8",
            y = "u8",
            rotation = "u8",
            compressed = "bool",
        }, 25),
        navicust_ex_code = "navicust_ex_codes",
        virus_feed = schema.list("u8", breeder.slots),
    },
    setup_defaults = {
        version = "white",
        hp = save.MAX_HP,
        reg_up = save.MAX_REG_UP,
        style_type = "normal",
        style_element = "null",
    },
    state = state,
    extends = {
        chip = {
            version = { "white", "blue" },
        },
    },
    buttons = add.buttons,
    custom = {
        hand_size = function(side: number): number?
            return add.hand_size(side)
        end,
    },
    hooks = {
        round_setup = function(side: number)
            api.snapshot_folder(side)
            save.round_setup(side)
            styles.round_setup(side)
            navicust.run(side)
            styles.select_charge_shot(side)
        end,
        round_start = function(side: number)
            navicust.round_start(side)
            bug_style.roll_battle(side)
        end,
        custom_result = function(side: number)
            -- BN3 never enforces a per-round Mega/Giga send counter on the Custom Screen.
            custom.reset_class_uses(side)
        end,
        fight_tick = function(side: number)
            bug_style.fight_tick(side)
            local stats = battle.navi(side)
            local s = api.state(side)
            if s.anti_dmg_stance > 0 then
                s.anti_dmg_stance -= 1
            end
            if s.dark_hole_ticks > 0 then
                s.dark_hole_ticks -= 1
            end
            if not battle.dimmed() then
                -- A6BE 0x080B52E8..0x080B5372: Shadow timer pauses while dimmed, clears status & plays SFX 0x92 on expiry.
                if s.shadow_ticks > 0 then
                    s.shadow_ticks -= 1
                    if s.shadow_ticks == 0 then
                        local navi = battle.player(side)
                        if navi then
                            navi:set_status("shadow", false)
                        end
                        battle.play_sound(APPEAR_SOUND)
                    end
                end
                if stats.pa_ticks > 0 then
                    stats.pa_ticks -= 1
                    if stats.pa_ticks == 0 then
                        stats.pa_countdown = nil
                        s.zeta_chip = nil
                        s.zeta_canon_tier = 0
                    end
                end
                if s.evercrse_ticks > 0 then
                    s.evercrse_ticks -= 1
                end
                if s.guts_mg_armor > 0 then
                    s.guts_mg_armor -= 1
                    if s.guts_mg_armor == 0 then
                        local navi = battle.player(side)
                        if navi then
                            navi:set_status("super_armor", battle.navi(side).super_armor)
                        end
                    end
                end
            end
            -- ShdwShoe: never cracks or breaks panels beneath MegaMan.
            if stats.shadow_shoes then
                local navi = battle.player(side)
                if navi then
                    local p = field.panel(navi.panel_x, navi.panel_y)
                    if p and p.kind == "cracked" then
                        field.set_type(navi.panel_x, navi.panel_y, "normal")
                    end
                end
            end
        end,
        navi_intake = function(side: number, navi: Object)
            -- A6BE 0x080B46FE..0x080B4702: snapshot live B-buster full charge (`[player_sub+0x26] -> +0x28`)
            -- when A is pressed to use a chip (read by Punk for its back-center full-charge moves).
            local rs = api.state(side)
            local full_b = navi.charge_source == 2 and navi.charge_level == 2
            if navi:pressed("a") or navi:dimmed_pressed("a") then
                rs.chip_b_full_charge = rs.b_full_charge or full_b
            end
            rs.b_full_charge = full_b
            if navi.has_collision then
                local c = navi.collision
                if c.panel_x ~= navi.panel_x or c.panel_y ~= navi.panel_y then
                    navi:update_collision_panels()
                end
                -- A6BE 0x080B4F96..0x080B4FA2 / 0x080B5832 / 0x080B5846:
                -- receiving a Sword hit or paralyze/freeze/bubble/confuse/immobilize clears Shadow.
                if
                    api.state(side).shadow_ticks > 0
                    and (
                        bit32.btest(c.hit_flags, SLASH_BIT)
                        or navi:status("paralyzed")
                        or navi:status("vine_bound")
                        or navi:status("frozen")
                        or navi:status("bubbled")
                        or navi:status("confused")
                        or navi:status("immobilized")
                    )
                then
                    api.set_shadow_ticks(side, 0)
                end
            end
        end,
        hit_guard = function(side: number, navi: Object): boolean
            local c = navi.collision
            if bit32.band(c.hit_flags, 0xFF800000) == 0 then
                return false
            end
            local s = api.state(side)
            -- AntiDmg B+Left stance (Shadow Style / AntiDmg NCP, A6BE 0x080B51B2):
            -- tests `coll+0x2C & 0xFE000000` with NO damage minimum (catches 0-dmg NrthWind too).
            if s.anti_dmg_stance > 0 then
                guards.trigger_anti_dmg_counter(navi, 100)
                return true
            end
            -- `hit_guard` runs inside `anti_damage_traps` BEFORE `final_damage()`, so sum the
            -- incoming element buckets directly (matching EXE5's KnightMan guard).
            local dmg = 0
            for e = 0, 4 do
                dmg += c:element_damage(e)
            end
            if dmg <= 0 then
                return false
            end

            -- 1. Shadow chip: fallback guard if a non-sword attack carries 0x1000 (`guard_breaking`).
            if s.shadow_ticks > 0 then
                local is_sword = bit32.btest(c.hit_flags, SLASH_BIT) or bit32.btest(c.damage_elements, 0x80)
                if not is_sword then
                    return true
                end
            end

            -- 2. EverCrse persistent 600-tick counter aura (ROM AttackObj[0x71] 0x080E4D68):
            --    blocks non-breaking hits and launches a 100-dmg CrsShld bite (0c-03 anim 9 pal 2, SFX 0x111)!
            if s.evercrse_ticks > 0 then
                local is_breaking = bit32.btest(c.hit_flags, 0x02)
                if not is_breaking then
                    crsshld_bite.spawn(navi, math.max(100, s.evercrse_damage), 2)
                    return true
                end
            end

            return false
        end,
        navi_palette = styles.navi_palette,
        -- A6BE 0x080B530C -> 0x08002D18(0xFFFF): Shadow renders MegaMan with solid-black color shader.
        navi_shader = function(side: number, _navi: Object): number?
            if api.state(side).shadow_ticks > 0 then
                return SHADOW_SHADER
            end
            return nil
        end,
        chip_substitute = function(_side: number, _navi: Object, _chip: Chip): Chip?
            return nil
        end,
        chip_prepared = function(_side: number, _navi: Object, _chip: Chip) end,
        chip_check = function(side: number, _navi: Object, chip: Chip?): Chip?
            if chip ~= nil and chip.id == "navrcycl" and api.last_navi_chip() == nil then
                return invalid
            end
            if not chip_allowed(side, chip) then
                return invalid
            end
            return nil
        end,
        cut_in_barred = function(side: number, _navi: Object, chip: Chip?): boolean
            return not chip_allowed(side, chip)
        end,
        chip_used = function(_side: number, navi: Object, chip: Chip, _weapon: Weapon?)
            local cid = chip.id or ""
            -- JP GBA / Legacy Collection (E3-04a): NavRcycl records Navi chips (`flags` has `"navi"`)
            -- plus BigHeart, PrixPowr, and BodyGrd in a single global slot across both sides,
            -- preserving Atk+/Navi+ boosted bonus.
            if cid ~= "" and cid ~= "navrcycl" and (has_flag(chip, "navi") or NAVRCYCL_PAS[cid] == true) then
                api.set_last_navi_chip(chip, navi.extra)
            end
        end,
        validate = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.validate(side, problem)
            breeder.validate(side, problem)
            navicust.validate(side, problem)
            folder.validate(side, problem)
            return out
        end,
        build_check = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            legality_check.build_check(legality, rules.setup_of(side), problem)
            return out
        end,
        folder_check = folder.check,
        folder_view = folder.view,
        overview = function(side: number): SetupOverview?
            local out: SetupOverview = { abilities = {}, bugs = {}, lists = {} }
            styles.overview(side, out)
            navicust.overview(side, out)
            return out
        end,
    },
    banners = require("@self/banners"),
    buster = require("@self/buster"),
    chip_use = require("@self/chip_use"),
    custom_screen = require("@self/custom_screen"),
    effects = require("@self/effects"),
    elements = require("@self/elements"),
    flow = require("@self/flow"),
    fresh_stats = fresh_stats,
    link_pick = require("@self/link_pick"),
    math = require("@self/math"),
    panels = require("@self/panels"),
    pools = require("@self/pools"),
    reactions = require("@self/reactions"),
    roles = require("@self/roles"),
    status = require("@self/status").rules,
}

return rules
