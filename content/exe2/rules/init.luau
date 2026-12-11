--!strict
-- EXE2's rules definition:
--   - Style Change setup (Normal, Guts, Custom, Team, Shield, HubStyle; V1..V3; Buster upgrades 1..5).
--   - 30-chip folder with combined Navi (`mega + giga`) cap, Custom Screen ADD permanent round expansion.
--   - Body states: `Shadow` (non-sword immunity + `StepSwrd` `80` Charge Shot), `StoneBody` (1-HP clamp,
--     Break shatter, movement root), `DropDown` (canceled on first chip), `PopUp` (surfaces only during chip).
--   - `Anti*` traps (`AntiFire`, `AntiElec`, `AntiWatr`, `AntiDmg`, `AntiSwrd`, `AntiNavi`, `AntiRecv`, `BodyGrd`).
--   - Vertical Magnet panel pull (`AE2E` `0x0808318A..0x080831CA`) and Zeta / Omega free-move Invis PAs.

local add = require("@self/add")
local api = require("@self/api")
local element = require("@exelib/element")
local folder = require("@self/folder")
local fresh_stats = require("@self/fresh_stats")
local legality = require("@self/legality")
local legality_check = require("@exelib/legality")
local save = require("@self/save")
local styles = require("@self/styles")

require("@self/builds")
require("@self/rulesets")

local SLASH_BIT = 0x00002000
local BREAK_HIT_BIT = 0x00000002
local SWORD_ELEM_BIT = 0x80
local BREAK_ELEM_BIT = 0x10
local STEP_SHOCK_BUG = 0x20
local STEP_SHOCK_TICKS = 180
local STEP_SHOCK_DAMAGE = 10
local YELLOW_SHADER = 0x03FF

local APPEAR_SOUND = asset.sound("appear") -- AE2E `0x0808510E`, `0x08085FE0`: SFX `0x92`
local BODY_END_SOUND = APPEAR_SOUND
local FIRE_PUNISH_SOUND = asset.sound("heat-burst") -- AE2E Dim3A (0x080C7A47): SFX 0xA9
local ELEC_PUNISH_SOUND = asset.sound("lightning") -- AE2E Dim3A (0x080C7A48): SFX 0xBB
local AQUA_PUNISH_SOUND = asset.sound("freeze") -- AE2E Dim3A (0x080C7A49): SFX 0xAE

local EXPLOSION_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local ELEC_FX = new.effect { sprite = asset.sprite("hit-spark"), anim = 6, palette = 0, steps = 17 }
local AQUA_FX = new.effect { sprite = asset.sprite("bubbler-burst"), anim = 0, palette = 0, steps = 26 }

local FIRE_BYTE = element.byte("fire")
local AQUA_BYTE = element.byte("aqua")
local ELEC_BYTE = element.byte("elec")

local state: StateSchema = {
    shadow_ticks = "u16",
    stone_ticks = "u16",
    shock_ticks = "u16",
    shock_last_x = "u8",
    shock_last_y = "u8",
    drop_down_ticks = "u16",
    pop_up_ticks = "u16",
    pop_up_chip_active = "bool",
    magnet_cooldown = "u8",
    trap_kind = {
        "none",
        "anti_fire",
        "anti_elec",
        "anti_water",
        "anti_damage",
        "anti_sword",
        "anti_navi",
        "anti_recovery",
        "body_guard",
    },
    trap_damage = "u16",
    zeta_ticks = "u16",
    zeta_chip = "chip",
    zeta_canon_tier = "u8",
    zeta_extra = "u16",
    -- AE2E `mm_runtime[+0x17]`: 0 = inactive, 1 = armed (AirShoes), 2 = currently airborne over hole(s).
    air_shoes_state = "u8",
    -- AE2E `BattleFlagBit(col + 10)` (`0x080AF960`): bitmask (bit col) of columns occupied by a stopped RainCloud.
    cloud_col_mask = "u8",
    -- AE2E `DimChip3C_Poltrgst` (`0x080C7B9C`) & `ObstaclePoltrgstStateUpdate` (`0x08084D18`) shared coordination (side 0).
    poltrgst_active = "bool",
    poltrgst_side = "u8",
    poltrgst_lifted = "u8",
    poltrgst_busy = "bool",
}

local function is_sword_hit(c: Collision): boolean
    return bit32.btest(c.hit_flags, SLASH_BIT) or bit32.btest(c.damage_elements, SWORD_ELEM_BIT)
end

local function is_break_hit(c: Collision): boolean
    return bit32.btest(c.hit_flags, BREAK_HIT_BIT) or bit32.btest(c.damage_elements, BREAK_ELEM_BIT)
end

local function element_damage_sum(c: Collision): number
    return c:element_damage(0) + c:element_damage(1) + c:element_damage(2) + c:element_damage(3) + c:element_damage(4)
end

local function apply_magnet_pull(navi: Object, s: typeof(api.state(0)))
    if s.magnet_cooldown > 0 then
        return
    end
    if navi:navi_action() ~= "idle" or not navi:can_move() then
        return
    end
    if navi:status("float_shoe") or navi:status("submerged") or navi:form_trait("stands_on_magnet") then
        return
    end
    local x, y = navi.panel_x, navi.panel_y
    if y > 1 then
        local up = field.panel(x, y - 1)
        if up and up.kind == "magnet" and navi:can_step(x, y - 1) then
            navi:start_move(1)
            s.magnet_cooldown = 28
            return
        end
    end
    if y < 3 then
        local down = field.panel(x, y + 1)
        if down and down.kind == "magnet" and navi:can_step(x, y + 1) then
            navi:start_move(2)
            s.magnet_cooldown = 28
        end
    end
end

local rules_def: Rules = {
    stats = {
        buster_mult = "u8",
        move_bug = "u8",
        body_visual = "u8",
        style_level = "u8",
    },
    setup = {
        navi = "navi",
        folder = schema.list({ chip = "chip", code = "code" }, 30),
        regular_chip = "u8?",
        hp = "u16",
        reg_up = "u8",
        buster_attack = "u8",
        buster_rapid = "u8",
        buster_charge = "u8",
        style_type = { "normal", "guts", "custom", "team", "shield", "hub" },
        style_element = { "null", "elec", "heat", "aqua", "wood" },
        style_level = "u8",
    },
    setup_defaults = {
        hp = save.MAX_HP,
        reg_up = save.MAX_REG_UP,
        buster_attack = save.MAX_BUSTER,
        buster_rapid = save.MAX_BUSTER,
        buster_charge = save.MAX_BUSTER,
        style_type = "normal",
        style_element = "null",
        style_level = save.MAX_STYLE_LV,
    },
    state = state,
    buttons = add.buttons,
    custom = {
        hand_size = function(side: number): number?
            return add.hand_size(side)
        end,
    },
    hooks = {
        round_setup = function(side: number)
            save.round_setup(side)
            styles.round_setup(side)
        end,
        custom_result = function(side: number)
            custom.reset_class_uses(side)
            api.apply_gaia_hand_steal(side, 0)
        end,
        fight_tick = function(side: number)
            local s = api.state(side)
            local navi = battle.player(side)
            if battle.dimmed() then
                return
            end
            if s.magnet_cooldown > 0 then
                s.magnet_cooldown -= 1
            end
            if s.shadow_ticks > 0 then
                s.shadow_ticks -= 1
                if s.shadow_ticks == 0 then
                    api.set_shadow(side, 0)
                    battle.play_sound(BODY_END_SOUND)
                end
            end
            if s.stone_ticks > 0 then
                s.stone_ticks -= 1
                if s.stone_ticks == 0 then
                    api.set_stone_body(side, 0)
                    battle.play_sound(BODY_END_SOUND)
                elseif navi then
                    navi:set_status("immobilized", true)
                    navi:set_status_timer("immobilize", math.max(navi:status_timer("immobilize"), 2))
                end
            end
            if s.shock_ticks > 0 then
                if
                    navi == nil
                    or navi:status("dead")
                    or navi:status("frozen")
                    or navi:status("paralyzed")
                    or navi:status_timer("freeze") > 0
                    or navi:status_timer("paralyze") > 0
                then
                    s.shock_ticks = 0
                else
                    if navi:status("blind") or navi:status_timer("blind") > 0 then
                        navi:set_status_timer("blind", 0)
                        navi:set_status("blind", false)
                    end
                    s.shock_ticks -= 1
                end
            end
            if s.drop_down_ticks > 0 then
                s.drop_down_ticks -= 1
                if s.drop_down_ticks == 0 and navi then
                    navi:set_status_timer("flash", 0)
                    navi:set_status("invisible", false)
                    battle.play_sound(APPEAR_SOUND)
                end
            end
            if s.pop_up_ticks > 0 then
                s.pop_up_ticks -= 1
                if navi then
                    if s.pop_up_ticks == 0 then
                        s.pop_up_chip_active = false
                        navi:set_status_timer("flash", 0)
                        navi:set_status("invisible", false)
                        battle.play_sound(APPEAR_SOUND)
                    elseif s.pop_up_chip_active and navi:navi_action() == "idle" then
                        s.pop_up_chip_active = false
                        navi:set_status_timer("flash", s.pop_up_ticks)
                        navi:set_status("invisible", true)
                    end
                end
            end
            if s.zeta_ticks > 0 then
                s.zeta_ticks -= 1
            end
            if navi then
                apply_magnet_pull(navi, s)
            end
        end,
        opponent_chip = function(side: number, opp_navi: Object): boolean
            local s = api.state(side)
            local trap = s.trap_kind
            if trap == "none" then
                return false
            end
            local chip = opp_navi.attack_chip
            if chip == nil then
                return false
            end
            local c_elem = chip.element or "null"
            if trap == "anti_fire" and c_elem == "fire" then
                local base_dmg = if s.trap_damage > 0 then s.trap_damage else 200
                api.clear_anti_trap(side)
                local mult = bit32.lshift(1, battle.weakness(opp_navi.element, FIRE_BYTE))
                opp_navi:subtract_hp(math.min(0xFFFF, base_dmg * mult))
                battle.effect(opp_navi.pos, EXPLOSION_FX)
                battle.play_sound(FIRE_PUNISH_SOUND)
                return true
            elseif trap == "anti_elec" and c_elem == "elec" then
                local base_dmg = if s.trap_damage > 0 then s.trap_damage else 200
                api.clear_anti_trap(side)
                local mult = bit32.lshift(1, battle.weakness(opp_navi.element, ELEC_BYTE))
                opp_navi:subtract_hp(math.min(0xFFFF, base_dmg * mult))
                battle.effect(opp_navi.pos, ELEC_FX)
                battle.play_sound(ELEC_PUNISH_SOUND)
                return true
            elseif trap == "anti_water" and c_elem == "aqua" then
                local base_dmg = if s.trap_damage > 0 then s.trap_damage else 200
                api.clear_anti_trap(side)
                local mult = bit32.lshift(1, battle.weakness(opp_navi.element, AQUA_BYTE))
                opp_navi:subtract_hp(math.min(0xFFFF, base_dmg * mult))
                battle.effect(opp_navi.pos, AQUA_FX)
                battle.play_sound(AQUA_PUNISH_SOUND)
                return true
            end
            return false
        end,
        navi_intake = function(side: number, navi: Object)
            if not navi.has_collision then
                return
            end
            local c = navi.collision
            if c.panel_x ~= navi.panel_x or c.panel_y ~= navi.panel_y then
                navi:update_collision_panels()
            end
            local s = api.state(side)
            -- AE2E `MegaManHitIntakeMain` (`0x08085B36..0x08085B60`): one-time AirShoes (`mm_runtime[+0x17]`).
            -- `1` (armed) -> `2` upon standing over a non-solid panel; `2` -> `0` (consumed) upon returning to a solid panel.
            if s.air_shoes_state ~= 0 then
                local on_solid = field.solid(navi.panel_x, navi.panel_y)
                if not on_solid and s.air_shoes_state == 1 then
                    s.air_shoes_state = 2
                elseif on_solid and s.air_shoes_state == 2 then
                    s.air_shoes_state = 0
                    navi:set_status("air_shoe", false)
                    battle.navi(side).air_shoes = false
                end
            end
            -- Step-Shock (`AE2E` `0x0808342A..0x08083454`, `obj+0x2E & 0x1000`):
            -- On panel arrival (`move_complete` or panel change during forced slide),
            -- deals +10 Null damage and sets `recv_hit_mod >= 1` (flinch without mercy flash).
            if
                s.shock_ticks > 0
                and not battle.dimmed()
                and not navi:status("dead")
                and not navi:status("frozen")
                and not navi:status("paralyzed")
            then
                local arrived = navi:status("move_complete")
                    or (
                        navi:status("sliding")
                        and s.shock_last_x ~= 0
                        and (navi.panel_x ~= s.shock_last_x or navi.panel_y ~= s.shock_last_y)
                    )
                if not navi:status("moving") or arrived then
                    s.shock_last_x, s.shock_last_y = navi.panel_x, navi.panel_y
                end
                if arrived then
                    local p = field.panel(navi.panel_x, navi.panel_y)
                    -- AE2E applies Holy halving (`0x080842F0`) before `0x08083420`; compensate for
                    -- engine `final_damage` running after `navi_intake`.
                    local step_dmg = if s.stone_ticks == 0 and p and p.kind == "holy"
                        then STEP_SHOCK_DAMAGE * 2
                        else STEP_SHOCK_DAMAGE
                    c:add_damage(0, step_dmg, false)
                    c:add_final_hit_mod(1)
                end
            end
            -- Incoming Step-Shock (`AE2E` `0x080830C8..0x080830E2`):
            -- priority Ice Freeze > Paralyze > Step-Shock (180f) > Blind.
            if bit32.band(c.inflicted_bugs, 0xFF) == STEP_SHOCK_BUG then
                c.inflicted_bugs = bit32.band(c.inflicted_bugs, 0xFF00)
                if
                    not navi:status("frozen")
                    and not navi:status("paralyzed")
                    and navi:status_timer("freeze") == 0
                    and navi:status_timer("paralyze") == 0
                then
                    if navi:status("blind") or navi:status_timer("blind") > 0 then
                        navi:set_status_timer("blind", 0)
                        navi:set_status("blind", false)
                    end
                    s.shock_ticks = STEP_SHOCK_TICKS
                    s.shock_last_x, s.shock_last_y = navi.panel_x, navi.panel_y
                end
            end
            -- StoneBod (`AE2E` `0x08083420` & `0x08085174`): clamps non-Break received hits to 1 HP; Break shatters it!
            if s.stone_ticks > 0 then
                local sum = element_damage_sum(c)
                if is_break_hit(c) then
                    api.set_stone_body(side, 0)
                    battle.play_sound(BODY_END_SOUND)
                elseif sum > 0 then
                    for e = 0, 4 do
                        local d = c:element_damage(e)
                        if d ~= 0 then
                            c:add_damage(e, int.u16(-d), false)
                        end
                    end
                    c:add_damage(0, 1, false)
                end
            end
            -- Shadow (`AE2E` `0x0808519A`): a Sword hit connects and dispels Shadow!
            if s.shadow_ticks > 0 and element_damage_sum(c) > 0 and is_sword_hit(c) then
                api.set_shadow(side, 0)
            end
        end,
        hit_guard = function(side: number, navi: Object): boolean
            local c = navi.collision
            local sum = element_damage_sum(c)
            if sum <= 0 and c.final_damage <= 0 then
                return false
            end
            local s = api.state(side)

            -- Shadow (`Shadow1..3`): immune to all non-Sword hits!
            if s.shadow_ticks > 0 and not is_sword_hit(c) then
                return true
            end

            return false
        end,
        navi_palette = styles.navi_palette,
        navi_shader = function(side: number, navi: Object): number?
            local s = api.state(side)
            if
                s.shock_ticks > 0
                and not battle.dimmed()
                and not navi:status("dead")
                and not navi:status("frozen")
                and not navi:status("paralyzed")
                and not bit32.btest(s.shock_ticks, 2)
            then
                return YELLOW_SHADER
            end
            return nil
        end,
        chip_used = function(side: number, navi: Object, _chip: Chip, _weapon: Weapon?)
            local s = api.state(side)
            -- DropDown (`AE2E` `0x08089340`): permanently canceled on the first non-buster chip used!
            if s.drop_down_ticks > 0 then
                s.drop_down_ticks = 0
                navi:set_status_timer("flash", 0)
                navi:set_status("invisible", false)
                battle.play_sound(APPEAR_SOUND)
            end
            -- PopUp (`AE2E` `0x080851C0`): surfaces while executing a chip!
            if s.pop_up_ticks > 0 then
                s.pop_up_chip_active = true
                navi:set_status_timer("flash", 0)
                navi:set_status("invisible", false)
            end
        end,
        chip_ended = function(side: number, navi: Object)
            local s = api.state(side)
            if s.pop_up_ticks > 0 and s.pop_up_chip_active then
                s.pop_up_chip_active = false
                navi:set_status_timer("flash", s.pop_up_ticks)
                navi:set_status("invisible", true)
            end
        end,
        validate = function(side: number): { SetupProblem }
            local out: { SetupProblem } = {}
            local function problem(p: SetupProblem)
                table.insert(out, p)
            end
            save.validate(side, problem)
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

return rules_def
