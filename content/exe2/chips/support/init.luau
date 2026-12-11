--!strict
-- EXE2 Support, Recovery, Area/Panel Control, Wind/Fan (NO barrier-pop!), Poison/Anubis,
-- RockCube, Guardian, Gauge, Jealosy & Poltrgst Chips (43 chips):
--   recov10..recov300 (8), panlgrab, areagrab, grabrvng, geddon1..3,
--   magline, lavaline, iceline, grasslne, lavastge, icestage, grassstg, holypanl, snctuary,
--   repair, candle1..3, rockcube, guardian, wind, fan, poismask, poisface, anubis,
--   slogauge, fstgauge, fullcust, catcher, mindbndr, escape, airshoes, jealosy, poltrgst.

local anims = require("../lib/anims")
local api = require("../rules/api")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local gauge_speed = require("../lib/gauge_speed")
local geddon = require("@self/geddon")
local grab = require("../lib/grab")
local hitbox = require("../lib/hitbox")
local looks = require("@exelib/looks")
local panel_changer = require("@exelib/panel_changer")
local panel_chips = require("@exelib/panel_chips/controller")
local poltrgst = require("../lib/poltrgst")
local projectile = require("../objects/projectile")
local projectile_lib = require("../lib/projectile")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")
local panel_masks = require("@exelib/panels")

local CUBE_SPRITE = asset.sprite("cube")
local CANDLE_SPRITE = asset.sprite("candle")
local GUARDIAN_SPRITE = asset.sprite("guardian")
local WINDBOX_SPRITE = asset.sprite("wind-box")
local WIND_LINES_SPRITE = asset.sprite("wind-lines")
local AIR_GUST_SPRITE = asset.sprite("air-gust")
local POISMASK_SPRITE = asset.sprite("poismask")
local ANUBIS_SPRITE = asset.sprite("anubis")
local HEAL_SPRITE = asset.sprite("heal")
local CATCHER_UFO_SPRITE = asset.sprite("catcher-ufo") -- AE2E `Atk67`: `"04-24"`
local CATCHER_CHIP_SPRITE = asset.sprite("catcher-chip") -- AE2E `Eff29[1]`: `"10-3c"` `anim 1`
local SHATTER_DEBRIS_SPRITE = asset.sprite("shatter-debris") -- AE2E `14-05` RockCube shatter debris

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 29 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local POISON_MIST_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 1, steps = 16 }
local HEAL_FX = new.effect { sprite = HEAL_SPRITE, anim = 0, palette = 0, steps = 16 }
local INVIS_FLASH_FX = new.effect { sprite = asset.sprite("invis-flash"), anim = 0, palette = 0, steps = 12 } -- AE2E `Eff00[0x2F]`: `0c-22`
local GUARDIAN_BOLT_FX = new.effect { sprite = asset.sprite("thunderman-bolt"), anim = 0, palette = 0, steps = 8 }
local GUARDIAN_IN_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 3, palette = 0, steps = 12 }
local GUARDIAN_OUT_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 2, palette = 0, steps = 12 }
local ESCAPE_OUT_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 2, palette = 0, steps = 12 }
local ESCAPE_IN_FX = new.effect { sprite = asset.sprite("navi-warp-beam"), anim = 3, palette = 0, steps = 12 }
local SHATTER_DEBRIS_0_FX = new.effect { sprite = SHATTER_DEBRIS_SPRITE, anim = 0, palette = 0, steps = 20 }
local SHATTER_DEBRIS_1_FX = new.effect { sprite = SHATTER_DEBRIS_SPRITE, anim = 1, palette = 0, steps = 20 }
local TRAP_MARK_FX = new.effect { sprite = asset.sprite("hit-spark"), anim = 7, palette = 0, steps = 24 }

local APPEAR_SOUND = asset.sound("appear")
local RECOVER_SOUND = asset.sound("sfx-recover") -- SFX `0x72`
local FADE_SOUND = asset.sound("fade")
local STONE_BREAK_SOUND = asset.sound("stone-break") -- SFX `0x95`
local HIT_SOUND = asset.sound("hit") -- SFX `0x6F`
local PRISM_LAND_SOUND = asset.sound("prism-land") -- SFX `0x7E`
local WIND_SOUND = asset.sound("wind")
local POISON_SOUND = asset.sound("poison-cloud")
local LIGHTNING_SOUND = asset.sound("lightning")
local STAGE_TICK_SOUND = asset.sound("areagrab-flash")
local STAGE_DONE_SOUND = asset.sound("areagrab-fall")
local INVIS_SOUND = asset.sound("invisible")
local BUSTER_SOUND = asset.sound("buster-shot") -- SFX `0x6E` (`Mindbndr`)
local ZAPRING_SOUND = asset.sound("zapring") -- SFX `0xB0` (`Catcher` launch)
local CATCHER_STEAL_SOUND = asset.sound("catcher-steal") -- SFX `0x123` (`Catcher` steal)
local ESCAPE_SOUND = asset.sound("escape-vanish") -- SFX `0x7C`
local GRABRVNG_SOUND = asset.sound("program-advance-part") -- SFX `0xE3`
local CONFUSE_SOUND = asset.sound("confusion")
local ERROR_SOUND = asset.sound("sfx-error")
local BLAST_SOUND = asset.sound("hit-bomb")
local THROW_SOUND = asset.sound("minibomb-throw")
local TRAP_MARK_SOUND = asset.sound("dim-chime")

local OBSTACLE_BLOCK = 0x30800000
local CRUSHING_BITS = 0x0C800002
local DRAIN_ELEMENT, DRAIN_DAMAGE, DRAIN_COUNTER = 5, 1, 0x81

-- =============================================================================
-- 1. Recov10..300 (Chips 122..129) & FullCust (Chip 152)
-- =============================================================================
type RecovState = { timer: number }

local function make_recov_action(id: string, hp: number): Action
    return new.action {
        id = id,
        state = { timer = "u8" },
        update = function(me: Object, s: RecovState)
            if me.step == 0 then
                me:set_status("using_action", true)
                me:set_animation(anims.idle(me))
                local opp_side = bit32.bxor(me.alliance, 1)
                local linked = battle.linked(opp_side).chip
                if linked ~= nil and linked.trap == "anti_recovery" then
                    -- AE2E `0x080837FA..0x08083844`: real-time 2x damage punish (NO screen dim)!
                    battle.clear_linked(opp_side)
                    me:subtract_hp(math.min(0xFFFF, hp * 2))
                    local p = me.pos
                    battle.effect(Vec3.new(p.x, p.y, int.i32(p.z + 0x10_0000)), TRAP_MARK_FX)
                    battle.effect(Vec3.new(int.i32(p.x + 0x10_0000), p.y, 0), PUFF_FX)
                    battle.effect(Vec3.new(int.i32(p.x - 0x10_0000), p.y, 0), PUFF_FX)
                    battle.play_sound(TRAP_MARK_SOUND)
                else
                    me:heal(hp, false)
                    battle.effect(me.pos, HEAL_FX, me.alliance)
                    battle.play_sound(RECOVER_SOUND)
                end
                battle.bump_side_stat(me.alliance, 5, 1)
                s.timer = 15
                me.step, me.step_init = 4, 0
                return
            end
            s.timer -= 1
            if s.timer <= 0 then
                me:exit_attack()
            end
        end,
    }
end

local FULLCUST_ACTION = new.action {
    id = "fullcust/action",
    update = function(me: Object)
        battle.fill_custom_gauge()
        me:exit_attack()
    end,
}

-- =============================================================================
-- 2. Panel Changer Controller: Lines, Stages, HolyPanl, Snctuary!
-- =============================================================================
local CHANGER = panel_changer.make_kind("support/panel-changer")

type StageCtrlState = { change: PanelChange, busy: boolean }

local STAGE_CTRL = new.kind {
    id = "support/stage-controller",
    pool = "effect",
    state = { change = "record:panel-change", busy = "bool" },
    update = dimming_chips.phases {
        name = "StageChange",
        effect = function(me: Object)
            local s = me.state :: StageCtrlState
            if me.phase_init == 0 then
                local user = me.related1 or battle.player(me.alliance)
                local spawner = user or me
                s.busy = true
                if not panel_changer.spawn(CHANGER, spawner, spawner.panel_x, spawner.panel_y, s.change, me) then
                    s.busy = false
                end
                me.phase_init = 4
            elseif me.phase_init == 4 then
                if s.busy then
                    return
                end
                me.timer = 24
                me.phase_init = 8
            else
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t <= 0 then
                    dimming_chips.done(me)
                end
            end
        end,
    },
}

local function stage_hook(panel: PanelType, sides: { [number]: PanelCondition }, scope: "all" | "row" | "front"): (user: Object, spec: DimmingChipSpec) -> Object?
    local change = panel_changer.change {
        panels = scope,
        panel = panel,
        ticks = 48,
        flicker = true,
        sides = sides,
        tick_sound = STAGE_TICK_SOUND,
        change_sound = STAGE_DONE_SOUND,
    }
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(STAGE_CTRL, user, spec)
        if o then
            (o.state :: StageCtrlState).change = change
        end
        return o
    end
end

-- =============================================================================
-- 3. Geddon1..3 (133..135), Repair (140), GrabRvng (132), AirShoes (139),
--    Escape (138), Jealosy (180), Poltrgst (260)
-- =============================================================================
type UtilCtrlState = { mode: number, bonus: number, waves_left: number, unit_dmg: number }

local UTIL_CTRL = new.kind {
    id = "support/util-controller",
    pool = "effect",
    state = { mode = "u8", bonus = "u16", waves_left = "u8", unit_dmg = "u16" },
    update = dimming_chips.phases {
        name = "SupportUtil",
        effect = function(me: Object)
            local s = me.state :: UtilCtrlState
            local side = me.alliance
            local opp_side = bit32.bxor(side, 1)
            if me.phase_init == 0 then
                s.waves_left = 0
                s.unit_dmg = 0
                if s.mode == 4 then
                    -- Repair (`AE2E` `Dim04` + `Eff1D[0]`): flash all caster-owned non-missing panels
                    -- (toggle every `8`f, `SFX 0x10E` every `4`f) for `64`f, then repair to `"normal"`
                    -- + `SFX 0x10F` and hold `30`f before undimming!
                    me.timer = 64
                    me.phase_init = 2
                elseif s.mode == 5 then
                    -- GrabRvng (`0x080C6DF8`): `stolen` waves (`30`f apart) of `30` Null per stolen home panel (NO panel revert)!
                    local stolen = 0
                    for y = 1, 3 do
                        for x = 1, 6 do
                            local p = field.panel(x, y)
                            if p and p.home == side and p.alliance ~= side then
                                stolen += 1
                            end
                        end
                    end
                    if stolen > 0 then
                        s.unit_dmg = bit32.band(dimming_chips.damage_plus(me, s.bonus), 0xFFFF)
                        s.waves_left = stolen - 1
                        local area = regions.other_area[side]
                        hitbox.dim(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = area,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = s.unit_dmg,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.play_sound(GRABRVNG_SOUND)
                    else
                        battle.play_sound(ERROR_SOUND)
                    end
                    me.timer = 30
                    me.phase_init = 4
                    return
                elseif s.mode == 6 then
                    -- AirShoes (`AE2E` `Dim2F`): `0c-22` flash (`flip = side`) + `SFX 0x91` -> wait `10`f
                    -- -> arm 1-time `api.arm_air_shoes(side)` -> wait `30`f (`40`f total)!
                    local user = me.related1 or battle.player(side)
                    if user then
                        local fx = battle.effect(user.pos, INVIS_FLASH_FX, side)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    battle.play_sound(INVIS_SOUND)
                    me.timer = 10
                    me.phase_init = 2
                    return
                elseif s.mode == 7 then
                    -- Escape (`AE2E` `Dim01`): hide MegaMan + `Eff5B` warp-out beam + `SFX 0x7C`,
                    -- wait `50 + 60 = 110`f, then show MegaMan + warp-in beam and undim!
                    local user = me.related1 or battle.player(side)
                    if user then
                        user.visible = false
                        local fx = battle.effect(user.pos, ESCAPE_OUT_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    battle.play_sound(ESCAPE_SOUND)
                    me.timer = 110
                    me.phase_init = 4
                    return
                elseif s.mode == 8 then
                    -- Jealosy (`0x080C73B8`): counts opponent's remaining queued chips `N = mm[+0x1A]`
                    -- and deals `N` hits (`10`f apart) of `50` Null (`self_idx = 0x0C` `0x80030040`:
                    -- Guard-Breaking + Invis/Mercy-piercing, NO chip destruction in EXE2!).
                    local opp = battle.player(opp_side)
                    local n = 0
                    if opp and not opp:status("dead") then
                        local cur = battle.hand_cursor(opp_side)
                        for slot = cur, 4 do
                            if battle.hand_entry(opp_side, slot, "chip") ~= nil then
                                n += 1
                            else
                                break
                            end
                        end
                        if opp.chips_held > n then
                            n = opp.chips_held
                        end
                    else
                        for _, act in battle.alive_actors(opp_side) do
                            if not act:status("dead") then
                                n += act.chips_held
                            end
                        end
                    end
                    if n > 0 then
                        s.unit_dmg = bit32.band(dimming_chips.damage_plus(me, s.bonus), 0xFFFF)
                        s.waves_left = n - 1
                        local struck = false
                        for _, act in battle.alive_actors(opp_side) do
                            if not act:status("dead") then
                                hitbox.dim(me, {
                                    panel_x = act.panel_x,
                                    panel_y = act.panel_y,
                                    element = 0,
                                    z = 0,
                                    region = regions.single,
                                    hit_effect = sparks.breaking,
                                    target = collision.hits_navis,
                                    self_type = collision.piercing_break,
                                    damage = s.unit_dmg,
                                    stamina = me.stamina,
                                    hit_mod = 3,
                                })
                                struck = true
                            end
                        end
                        if struck then
                            me.timer = if s.waves_left > 0 then 10 else 30
                            me.phase_init = 4
                            return
                        end
                    end
                    me.timer = 30
                    me.phase_init = 4
                    return
                else
                    -- Poltrgst (`AE2E` `Dim3C` `0x080C7B9C`): wait `10`f -> `api.poltrgst_start(side)` ->
                    -- hold while `api.poltrgst_lifted() > 0` (at least `2` ticks) -> `api.poltrgst_stop()` -> hold `30`f!
                    me.timer = 10
                    me.phase_init = 2
                    return
                end
            end
            if me.phase_init == 2 then
                if s.mode == 4 then
                    if me.timer > 0 then
                        local elapsed = 64 - me.timer
                        if bit32.band(elapsed, 3) == 0 then
                            battle.play_sound(STAGE_TICK_SOUND)
                        end
                        if bit32.band(elapsed, 8) == 0 then
                            for y = 1, 3 do
                                for x = 1, 6 do
                                    local p = field.panel(x, y)
                                    if p and p.alliance == side and p.kind ~= "missing" then
                                        field.highlight(x, y)
                                    end
                                end
                            end
                        end
                        me.timer = int.u16(me.timer - 1)
                        return
                    end
                    for y = 1, 3 do
                        for x = 1, 6 do
                            local p = field.panel(x, y)
                            if p and p.alliance == side and p.kind ~= "missing" then
                                field.set_type(x, y, "normal")
                            end
                        end
                    end
                    battle.play_sound(STAGE_DONE_SOUND)
                    me.timer = 30
                    me.phase_init = 4
                    return
                elseif s.mode == 6 then
                    local t = me.timer - 1
                    me.timer = int.u16(t)
                    if t <= 0 then
                        api.arm_air_shoes(side)
                        me.timer = 30
                        me.phase_init = 4
                    end
                    return
                else
                    local t = me.timer - 1
                    me.timer = int.u16(t)
                    if t <= 0 then
                        api.poltrgst_start(side)
                        me.timer = 2
                        me.phase_init = 3
                    end
                    return
                end
            elseif me.phase_init == 3 then
                if me.timer > 0 then
                    me.timer = int.u16(me.timer - 1)
                    return
                end
                if api.poltrgst_lifted() > 0 then
                    return
                end
                api.poltrgst_stop()
                me.timer = 30
                me.phase_init = 4
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                if s.waves_left > 0 then
                    s.waves_left -= 1
                    if s.mode == 5 then
                        local area = regions.other_area[side]
                        hitbox.dim(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = 0,
                            z = 0,
                            region = area,
                            hit_effect = sparks.heavy,
                            target = collision.hits_navis,
                            self_type = collision.piercing,
                            damage = s.unit_dmg,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.play_sound(GRABRVNG_SOUND)
                        me.timer = if s.waves_left > 0 then 30 else 24
                    else
                        local struck = false
                        for _, act in battle.alive_actors(opp_side) do
                            if not act:status("dead") then
                                hitbox.dim(me, {
                                    panel_x = act.panel_x,
                                    panel_y = act.panel_y,
                                    element = 0,
                                    z = 0,
                                    region = regions.single,
                                    hit_effect = sparks.breaking,
                                    target = collision.hits_navis,
                                    self_type = collision.piercing_break,
                                    damage = s.unit_dmg,
                                    stamina = me.stamina,
                                    hit_mod = 3,
                                })
                                struck = true
                            end
                        end
                        if not struck then
                            s.waves_left = 0
                        end
                        me.timer = if s.waves_left > 0 then 10 else 30
                    end
                    return
                end
                if s.mode == 7 then
                    local user = me.related1 or battle.player(side)
                    if user and user.active then
                        user.visible = true
                        local fx = battle.effect(user.pos, ESCAPE_IN_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                end
                dimming_chips.done(me)
            end
        end,
    },
}

local function util_hook(mode: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(UTIL_CTRL, user, spec, true)
        if o then
            local s = o.state :: UtilCtrlState
            s.mode = mode
            s.bonus = spec.bonus
        end
        return o
    end
end

-- =============================================================================
-- 4. RockCube (144): 200-HP neutral cube with 200-dmg push slide!
-- =============================================================================
type CubeState = { slide_dir: number, step_ticks: number, target_x: number, spawn_ticks: number } & poltrgst.PoltrgstState

local function can_cube_slide_to(nx: number, ny: number): boolean
    return field.valid(nx, ny) and field.check(nx, ny, panel_masks.SOLID, OBSTACLE_BLOCK)
end

local function spawn_fx_maybe_dimmed(pos: Vec3, fx_def: Effect): Object?
    local fx = battle.effect(pos, fx_def)
    if fx and battle.dimmed() then
        fx.run_while_dimmed = true
    end
    return fx
end

local function cube_destroy(me: Object)
    local s = me.state :: CubeState
    s.slide_dir = 0
    poltrgst.cleanup(s)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    local p = me.pos
    local z16 = int.i32(p.z + 0x10_0000)
    spawn_fx_maybe_dimmed(Vec3.new(p.x, p.y, z16), PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(STONE_BREAK_SOUND)
        local dx0 = ((battle.rng_positive() % 17) - 8) * 0x01_0000
        local dy0 = ((battle.rng_positive() % 9) - 4) * 0x01_0000
        local dx1 = ((battle.rng_positive() % 17) - 8) * 0x01_0000
        local dy1 = ((battle.rng_positive() % 9) - 4) * 0x01_0000
        spawn_fx_maybe_dimmed(Vec3.new(int.i32(p.x + dx0), int.i32(p.y + dy0), z16), SHATTER_DEBRIS_0_FX)
        spawn_fx_maybe_dimmed(Vec3.new(int.i32(p.x + dx1), int.i32(p.y + dy1), z16), SHATTER_DEBRIS_1_FX)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local CUBE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, panel_masks.SOLID, panel_masks.OCCUPIED) then
            me:set_action(2)
            return
        end
        me.collision:set_region(regions.single)
        me:set_action(obstacle.action_byte(me, 8))
    end,
    [1] = obstacle.return_to_idle,
    [2] = cube_destroy,
    [3] = obstacle.flinch,
    [4] = obstacle.paralyzed,
    [5] = obstacle.slide,
    [6] = obstacle.frozen,
    [7] = obstacle.bubbled,
    [8] = function(me: Object)
        if battle.over() or not field.solid(me.panel_x, me.panel_y) then
            me:set_action(2)
            return
        end
        if battle.dimmed() then
            return
        end
        local s = me.state :: CubeState
        if s.slide_dir == 0 then
            return
        end
        local nx_pos = int.i32(me.pos.x + s.slide_dir * 0x0A_0000)
        me.pos = Vec3.new(nx_pos, me.pos.y, 0)
        local px, py = field.panel_at(nx_pos, me.pos.y, me.alliance)
        if field.valid(px, py) then
            me.panel_x, me.panel_y = px, py
            me.collision.panel_x, me.collision.panel_y = px, py
        end
        s.step_ticks -= 1
        if s.step_ticks <= 0 then
            me:unreserve_panel(me.future_panel_x, me.future_panel_y)
            me.panel_x = s.target_x
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.collision.panel_x, me.collision.panel_y = me.panel_x, me.panel_y
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not field.solid(me.panel_x, me.panel_y) then
                me.hp = 0
                me:set_action(2)
                return
            end
            local next_x = me.panel_x + s.slide_dir
            if can_cube_slide_to(next_x, me.panel_y) then
                s.target_x = next_x
                s.step_ticks = 4
                me.future_panel_x = next_x
            else
                -- AE2E `0x080A7880`: sliding RockCube shatters at field edge or obstacle!
                me.hp = 0
                me:set_action(2)
            end
        end
    end,
}

local function tick_cube(me: Object)
    me.visible = true
    me.sprite.white = false
    local s = me.state :: CubeState
    if s.pg_phase > 0 or (s.slide_dir == 0 and battle.dimmed() and api.poltrgst_active() and me.hp > 0) then
        if s.pg_phase == 0 and me.has_collision then
            me.collision:remove()
        end
        if poltrgst.step(me, s, s.slide_dir == 0, function(obj: Object)
            cube_destroy(obj)
        end) then
            if me.lifecycle ~= "destroy" then
                me:update_sprite_while_dimmed()
            end
            return
        end
    end
    if s.spawn_ticks > 0 then
        s.spawn_ticks -= 1
        if s.spawn_ticks == 0 then
            me.anim, me.anim_loaded = 2, 0xFF
        end
    end
    if s.slide_dir ~= 0 then
        local c = me.collision
        c:remove()
        if battle.over() or me.hp == 0 or not field.solid(me.panel_x, me.panel_y) then
            me.hp = 0
            cube_destroy(me)
            return
        end
        if bit32.btest(c.hit_flags, 0x3F800000) then
            -- Sliding RockCube struck an actor/obstacle -> deal 200 Null and shatter!
            me:hit_spark()
            me.hp = 0
            cube_destroy(me)
            return
        end
        CUBE_ACTIONS[8](me)
        if me.action == 2 then
            cube_destroy(me)
            return
        end
        if me.lifecycle == "update" then
            if battle.dimmed() then
                me:update_sprite_while_dimmed()
            else
                me:update_sprite()
            end
            if me.has_collision then
                me.collision:present()
            end
        end
        return
    end
    local prev_hp = me.hp
    obstacle.take_hits(me)
    local raw_hits = if me.has_collision then me.collision.hit_flags else 0
    local push_bits = bit32.band(raw_hits, 0x0C00)
    local pushed_only = (push_bits == 0x0400 or push_bits == 0x0800) and not bit32.btest(raw_hits, CRUSHING_BITS)
    if pushed_only and prev_hp > 0 then
        me.hp = prev_hp
        me.sprite.white = false
        local dir = if push_bits == 0x0400 then 1 else -1
        local next_x = me.panel_x + dir
        if can_cube_slide_to(next_x, me.panel_y) then
            s.slide_dir = dir
            s.target_x = next_x
            s.step_ticks = 4
            me.future_panel_x = next_x
            me.alliance = if dir > 0 then 0 else 1
            me:set_damage_word(200)
            me:setup_collision(collision.thrown_break, collision.hits_both_sides, 3)
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(regions.single)
            me:update_sprite()
            me.collision:present()
            return
        end
    end
    me:hit_spark()
    obstacle.tick_lifetime(me)
    local a = obstacle.react(me, "destroys")
    if a then
        local fn = CUBE_ACTIONS[a]
        if fn then
            fn(me)
        end
    end
    if battle.dimmed() then
        me:update_sprite_while_dimmed()
    else
        me:update_sprite()
    end
    if me.has_collision then
        me.collision:present()
    end
end

local ROCKCUBE_KIND = new.kind {
    id = "support/rockcube",
    pool = "attack",
    state = poltrgst.mixin({ slide_dir = "i8", step_ticks = "u8", target_x = "u8", spawn_ticks = "u8" }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            me.run_while_dimmed = true
            local sprite = me.sprite
            sprite:load(CUBE_SPRITE)
            sprite.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
            ;(me.state :: CubeState).spawn_ticks = 14
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.element = 0
            me.hp, me.max_hp = 200, 200
            me:set_damage_word(200)
            me.timer = 6000
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.neutral_object, collision.everything, 3)
            me.collision.self_damage = 0
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(nil)
            me.collision:present()
            battle.play_sound(FADE_SOUND)
            me.lifecycle = "update"
            tick_cube(me)
        elseif l == "update" then
            tick_cube(me)
        else
            poltrgst.cleanup(me.state)
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 5. Wind (147) & Fan (148):
--    AE2E `0x080AAE64` (`04-23`, 80 HP, 6000f, Class 1) + `Atk 0x2A` (`0x080AAA3C`, `10-31` gust):
--    - Cycles rows `y = 3, 2, 1` (`12`f cooldown) spawning visible `10-31` gusts (`10` px/f).
--    - Pushes/pulls enemy actors AND slides `RockCube` — NEVER strips Barriers or Auras!
--    - Does NOT call `opp:update_collision_panels()` mid-tick (no ghost hurtbox; `navi_intake` syncs).
-- =============================================================================
type GustState = { step_dx: number, owner_side: number, pushed_mask: number }

local AIR_GUST_KIND = new.kind {
    id = "support/air-gust",
    pool = "attack",
    state = { step_dx = "i8", owner_side = "u8", pushed_mask = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            local s = me.state :: GustState
            me.visible = true
            local sp = me.sprite
            sp:load(AIR_GUST_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(s.owner_side)
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            -- `collision.pushing` has `side0 = 0x80000400` (+X push), `side1 = 0x40000800` (-X push):
            -- set `me.alliance` by push direction so `RockCube` slides in `s.step_dx` without setting `drain_hits` (`0x100`)!
            me.alliance = if s.step_dx > 0 then 0 else 1
            me:set_damage_word(0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.pushing, collision.everything, 0)
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            if battle.over() then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: GustState
            local opp_side = bit32.bxor(s.owner_side, 1)
            -- `move_direction = "by_side"`: `dir 3` = back (`-1` for side 0, `+1` for side 1), `dir 4` = forward!
            local local_dx = if opp_side == 0 then s.step_dx else -s.step_dx
            local slide_dir = if local_dx < 0 then 3 else 4
            for idx, opp in battle.alive_actors(opp_side) do
                local bit = bit32.lshift(1, idx - 1)
                if
                    bit32.band(s.pushed_mask, bit) == 0
                    and opp.panel_x == me.panel_x
                    and opp.panel_y == me.panel_y
                    and not opp:status("dead")
                    and not opp:status("immobilized")
                    and opp:can_move()
                then
                    s.pushed_mask = bit32.bor(s.pushed_mask, bit)
                    local nx = opp.panel_x + s.step_dx
                    local ny = opp.panel_y
                    if field.valid(nx, ny) then
                        -- AE2E `0x0808311C` / `0x08085394`: smooth 8-frame forced slide, checking full
                        -- step legality (`can_step` forbids `0x3b8800a0`/`0x37880080` so Navis NEVER
                        -- overlap obstacles like `Fan`/`Wind`/`Anubis`/`RockCube`)!
                        if opp == battle.player(opp_side) then
                            if opp:can_step(nx, ny) then
                                opp:start_move(slide_dir)
                            end
                        else
                            local np = field.panel(nx, ny)
                            if np and np.alliance == opp_side and field.check(nx, ny, panel_masks.SOLID, panel_masks.OCCUPIED) then
                                opp.panel_x = nx
                                opp.future_panel_x, opp.future_panel_y = nx, ny
                                opp:set_coordinates_from_panel()
                            end
                        end
                    end
                end
            end
            local p = me.pos
            me.pos = Vec3.new(int.i32(p.x + s.step_dx * 0x0A_0000), p.y, p.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- AE2E `Eff 0x1C` (`0x080BC64E`, `0x080BC648[1]` = `10-2c`): airflow cone attached to `Atk2D_WindBox`.
local WIND_LINES_KIND = new.kind {
    id = "support/wind-lines",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(WIND_LINES_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            me.pos = owner.pos
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- AE2E `0x080AB068`: finds the enemy-side starting column for `Atk2A_AirGust` on `row_y`.
-- `Wind` starts at the front-most enemy panel; `Fan` scans forward to the last unobstructed panel.
local function find_gust_start_col(side: number, row_y: number, pulls: boolean): number?
    local opp_side = bit32.bxor(side, 1)
    local start_x = if side == 0 then 1 else 6
    local step_x = if side == 0 then 1 else -1
    local front_x: number? = nil
    local x = start_x
    for _ = 1, 6 do
        local p = field.panel(x, row_y)
        if p and p.alliance == opp_side then
            front_x = x
            break
        end
        x += step_x
    end
    if not front_x or bit32.btest(field.flags(front_x, row_y), 0x08000000) then
        return nil
    end
    if not pulls then
        return front_x
    end
    local cur = front_x
    while true do
        local nxt = cur + step_x
        if nxt < 1 or nxt > 6 then
            return cur
        end
        local np = field.panel(nxt, row_y)
        if not np or np.alliance ~= opp_side or bit32.btest(field.flags(nxt, row_y), 0x08000000) then
            return cur
        end
        cur = nxt
    end
end

type FanBoxState = { pulls: boolean, wait: number, row_cursor: number } & poltrgst.PoltrgstState

local function windbox_destroy(me: Object, with_blast: boolean)
    poltrgst.cleanup(me.state)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    local lines = me.related1
    if lines and lines.active then
        lines.visible = false
        lines:set_lifecycle("destroy")
    end
    me.related1 = nil
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.unregister(me)
    if with_blast then
        spawn_fx_maybe_dimmed(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), BLAST_FX)
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local WINDBOX_KIND = new.kind {
    id = "support/windbox",
    pool = "attack",
    state = poltrgst.mixin({ pulls = "bool", wait = "u8", row_cursor = "u8" }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, panel_masks.SOLID, panel_masks.OCCUPIED) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: FanBoxState
            me.visible = true
            me.run_while_dimmed = true
            local sp = me.sprite
            sp:load(WINDBOX_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = if s.pulls then 1 else 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 80, 80
            me.timer = 6000
            s.wait = 1
            s.row_cursor = 3
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(WIND_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: FanBoxState
            me.sprite.white = false
            if s.pg_phase > 0 or (battle.dimmed() and api.poltrgst_active() and me.hp > 0) then
                if s.pg_phase == 0 and me.has_collision then
                    me.collision:remove()
                end
                if poltrgst.step(me, s, true, function(obj: Object)
                    windbox_destroy(obj, true)
                end) then
                    local lines = me.related1
                    if lines and lines.active then
                        lines.visible = false
                        lines:set_lifecycle("destroy")
                    end
                    me.related1 = nil
                    if me.lifecycle ~= "destroy" then
                        me:update_sprite_while_dimmed()
                    end
                    return
                end
            end
            local c = me.collision
            c:remove()
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                windbox_destroy(me, true)
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            s.wait -= 1
            if s.wait == 0 then
                if me.related1 == nil then
                    local lines = battle.spawn(WIND_LINES_KIND)
                    if lines then
                        lines.panel_x, lines.panel_y = me.panel_x, me.panel_y
                        lines.alliance, lines.flip = me.alliance, me.flip
                        lines.related1 = me
                        me.related1 = lines
                    end
                end
                s.wait = 12
                local gy = s.row_cursor
                s.row_cursor = if gy <= 1 then 3 else gy - 1
                local dir = if me.alliance == 0 then 1 else -1
                local step_dx = if s.pulls then -dir else dir
                local start_x = find_gust_start_col(me.alliance, gy, s.pulls)
                if start_x then
                    if me.anim ~= 1 then
                        me.anim, me.anim_loaded = 1, 0xFF
                    end
                    local g = battle.spawn(AIR_GUST_KIND)
                    if g then
                        g.panel_x, g.panel_y = start_x, gy
                        local gs = g.state :: GustState
                        gs.step_dx = step_dx
                        gs.owner_side = me.alliance
                        gs.pushed_mask = 0
                    end
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                windbox_destroy(me, false)
                return
            end
            c:present()
            me:update_sprite()
        else
            poltrgst.cleanup(me.state)
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 6. Candle1..3 (141..143), Guardian (146), Anubis (149) Summon Obstacles!
--    - Candle1..3 (`10-0a`, Class 1, random own panel, `50/100/300` HP, `3000`f):
--      heals summoner `+1` HP every `4 / 8 / 12` frames (`AE2E` `0x080B4A14`).
--    - Guardian (`10-2d`, Class 0 `2`/side, `10` HP, `6000`f): hit by either side;
--      punishes ONLY once when destroyed by an attack (`Dim 0x0C` time-freeze, `200` Elec
--      across all 9 panels of striker's side, SFX `0xBB`, `AE2E` `0x080AC906` / `0x080C5E70`).
--    - Anubis (`10-41`, Class 1, random own panel, `20`f drop from `z=160`, `50` HP, `6000`f):
--      drains grounded enemies `1` Direct HP every `6` frames (`AE2E` `0x080B51AC`).
-- =============================================================================
type GuardianDimState = { atk_side: number, damage: number, stamina: number }

type SummonObjState = {
    kind_id: number, -- 1=candle, 2=guardian, 3=anubis
    interval: number,
    tier_pal: number,
    tick: number,
    mist_tick: number,
    mist_idx: number,
    drop_ticks: number,
    init_hp: number,
    punish_stage: number,
    punish_atk: number,
    punish_timer: number,
} & poltrgst.PoltrgstState

local GUARDIAN_SIDE0_HITS = 0xAA000000
local GUARDIAN_SIDE1_HITS = 0x55000000

local GUARDIAN_DIM_CTRL = new.kind {
    id = "support/guardian-punish-controller",
    pool = "effect",
    state = { atk_side = "u8", damage = "u16", stamina = "u16" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            dimming.begin(me)
        elseif l == "update" then
            local a = me.action
            if a == 0 then
                dimming.dim_screen(me)
            elseif a == 4 then
                if me.phase_init == 0 then
                    me.timer = 65
                    me.phase_init = 4
                end
                if me.timer > 0 then
                    me.timer -= 1
                    if me.timer > 0 then
                        return
                    end
                end
                me:set_action(8)
            elseif a == 8 then
                if me.phase_init == 0 then
                    local s = me.state :: GuardianDimState
                    local orig_side = me.alliance
                    me.alliance = s.atk_side
                    local area = regions.other_navi[s.atk_side]
                    hitbox.dim(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = 3, -- elec
                        z = 0,
                        region = area,
                        hit_effect = nil,
                        target = collision.hits_both_sides,
                        self_type = collision.piercing_break,
                        damage = s.damage,
                        stamina = s.stamina,
                        hit_mod = 3,
                    })
                    local punish_side = bit32.bxor(s.atk_side, 1)
                    for _, act in battle.alive_actors(punish_side) do
                        local cx, cy = field.center(act.panel_x, act.panel_y)
                        local fx = battle.effect(Vec3.new(cx, cy, 0), GUARDIAN_BOLT_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    battle.shake_camera(1, 60)
                    battle.play_sound(LIGHTNING_SOUND)
                    local statue = me.related1
                    if statue and statue.active then
                        statue.anim, statue.anim_loaded = 1, 0xFF
                        local st = statue.state :: SummonObjState
                        st.punish_stage = 3
                        st.punish_timer = 36
                    end
                    me.alliance = orig_side
                    me.timer = 60
                    me.phase_init = 4
                    return
                end
                if me.timer > 0 then
                    me.timer -= 1
                end
                local statue = me.related1
                local anim_busy = statue ~= nil and statue.active and statue.lifecycle ~= "destroy"
                if me.timer > 0 or anim_busy then
                    return
                end
                me:set_action(12)
            else
                dimming.undim_screen(me)
            end
        else
            dimming.finish(me)
        end
    end,
}

local function summon_poltrgst_impact(me: Object)
    local s = me.state :: SummonObjState
    poltrgst.cleanup(s)
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.unregister(me)
    local z16 = int.i32(me.pos.z + 0x10_0000)
    if s.kind_id == 2 then
        -- Guardian thrown by Poltrgst: `hp = 0` without triggering retribution!
        spawn_fx_maybe_dimmed(Vec3.new(me.pos.x, me.pos.y, z16), GUARDIAN_OUT_FX)
    else
        spawn_fx_maybe_dimmed(Vec3.new(me.pos.x, me.pos.y, z16), BLAST_FX)
        battle.play_sound(BLAST_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local SUMMON_OBJ_KIND = new.kind {
    id = "support/summon-statue",
    pool = "attack",
    state = poltrgst.mixin({
        kind_id = "u8",
        interval = "u8",
        tier_pal = "u8",
        tick = "u8",
        mist_tick = "u8",
        mist_idx = "u8",
        drop_ticks = "u8",
        init_hp = "u16",
        punish_stage = "u8",
        punish_atk = "u8",
        punish_timer = "u8",
    }),
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            local s = me.state :: SummonObjState
            -- Anubis (`kind_id == 3`) drops from `z = 160` for `20`f and validates landing on touchdown
            -- (`AE2E` `Atk75` `0x080B51BC`), just like `PoisPhar`!
            if
                battle.over()
                or not field.valid(me.panel_x, me.panel_y)
                or (s.kind_id ~= 3 and not field.check(me.panel_x, me.panel_y, panel_masks.SOLID, panel_masks.OCCUPIED))
            then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            me.run_while_dimmed = true
            local sp = me.sprite
            if s.kind_id == 2 then
                sp:load(GUARDIAN_SPRITE)
                me.hp, me.max_hp = 10, 10
                me.timer = 6000
                s.drop_ticks = 0
            elseif s.kind_id == 3 then
                sp:load(ANUBIS_SPRITE)
                me.hp, me.max_hp = 50, 50
                me.timer = 6000
                s.drop_ticks = 20
            else
                sp:load(CANDLE_SPRITE)
                sp.palette = s.tier_pal
                local hp = if s.init_hp > 0 then s.init_hp else 50
                me.hp, me.max_hp = hp, hp
                me.timer = 3000
                s.drop_ticks = 0
            end
            sp.shadow = "ground"
            if s.kind_id == 1 then
                -- AE2E `Atk72_Candle` (`SpriteNoMirrorFlip`): never flip Candle by alliance!
                sp:set_flip(0)
                looks.by_console(sp, "hflip", false, true)
            elseif s.kind_id == 2 then
                sp:set_flip(me.alliance)
            else
                sp:set_flip(bit32.bxor(me.alliance, 1))
            end
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            local init_z = if s.drop_ticks > 0 then 0xA0_0000 else 0
            me.pos = Vec3.new(me.pos.x, me.pos.y, init_z)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            s.tick = 0
            s.mist_tick = 16
            s.mist_idx = 0
            s.punish_stage = 0
            s.punish_atk = 0
            s.punish_timer = 0
            if s.kind_id == 2 then
                local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, 0x10_0000), GUARDIAN_IN_FX)
                if fx then
                    fx.run_while_dimmed = true
                end
            end
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            if s.kind_id == 2 then
                me:setup_collision(collision.neutral_object, collision.everything, 3)
            else
                me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            end
            me.collision.self_damage = 0
            if s.drop_ticks > 0 then
                me.collision:set_region(nil)
            else
                me.collision:set_region(regions.single)
                me.collision:present()
            end
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local s = me.state :: SummonObjState
            me.sprite.white = false
            local can_lift = s.drop_ticks == 0 and s.punish_stage == 0
            if s.pg_phase > 0 or (can_lift and battle.dimmed() and api.poltrgst_active() and me.hp > 0) then
                if s.pg_phase == 0 and me.has_collision then
                    me.collision:remove()
                end
                if poltrgst.step(me, s, can_lift, function(obj: Object)
                    summon_poltrgst_impact(obj)
                end) then
                    if me.lifecycle ~= "destroy" then
                        me:update_sprite_while_dimmed()
                    end
                    return
                end
            end
            local c = me.collision
            c:remove()
            if s.drop_ticks > 0 then
                s.drop_ticks -= 1
                me.pos = Vec3.new(me.pos.x, me.pos.y, s.drop_ticks * 0x08_0000)
                if s.drop_ticks == 0 then
                    if not field.check(me.panel_x, me.panel_y, panel_masks.SOLID, panel_masks.OCCUPIED) then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        battle.effect(me.pos, PUFF_FX)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    c:set_region(regions.single)
                    c:present()
                    battle.play_sound(PRISM_LAND_SOUND)
                    battle.shake_camera(2, 30)
                end
                if battle.dimmed() then
                    me:update_sprite_while_dimmed()
                else
                    me:update_sprite()
                end
                return
            end

            if s.kind_id == 2 and s.punish_stage > 0 then
                if s.punish_stage == 1 then
                    if battle.over() then
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                    if not battle.dimmed() then
                        local ctrl = battle.spawn(GUARDIAN_DIM_CTRL, Vec3.zero)
                        if ctrl then
                            ctrl.panel_x, ctrl.panel_y = me.panel_x, me.panel_y
                            ctrl.alliance = s.punish_atk
                            ctrl.related1 = me
                            ctrl.run_while_dimmed = true
                            local gs = ctrl.state :: GuardianDimState
                            gs.atk_side = s.punish_atk
                            gs.damage = me.damage
                            gs.stamina = me.stamina
                        end
                        dimming.start(s.punish_atk, true, ctrl, me, nil)
                        s.punish_stage = 2
                    end
                    me:update_sprite_while_dimmed()
                    return
                elseif s.punish_stage == 2 then
                    me:update_sprite_while_dimmed()
                    return
                else
                    me:update_sprite_while_dimmed()
                    if s.punish_timer > 0 then
                        s.punish_timer -= 1
                    end
                    if s.punish_timer == 0 then
                        local fx = battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), GUARDIAN_OUT_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                        me.visible = false
                        me:set_lifecycle("destroy")
                    end
                    return
                end
            end

            local prev_hp = me.hp
            local raw_flags = c.hit_flags
            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            if s.kind_id == 2 and bit32.btest(raw_flags, 0x00000002) then
                me.hp = 0
            elseif s.kind_id == 1 and bit32.btest(raw_flags, CRUSHING_BITS) then
                me.hp = 0
            end
            me:hit_spark()

            -- Guardian (`10` HP): punishes ONLY once when HP reaches 0 from an attack!
            if s.kind_id == 2 and prev_hp > 0 and me.hp == 0 then
                local side0_hit = bit32.btest(raw_flags, GUARDIAN_SIDE0_HITS)
                local side1_hit = bit32.btest(raw_flags, GUARDIAN_SIDE1_HITS)
                c:set_region(nil)
                obstacle.unregister(me)
                if side0_hit ~= side1_hit and not battle.over() then
                    s.punish_atk = if side0_hit then 1 else 0
                    s.punish_stage = 1
                    me.run_while_dimmed = true
                    me:update_sprite_while_dimmed()
                    return
                end
                battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), GUARDIAN_OUT_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            -- Guardian survives non-solid panel after initial placement (`ObstacleHitIntakeNoCrushCheck`)!
            if battle.over() or me.hp <= 0 or (s.kind_id ~= 2 and not field.solid(me.panel_x, me.panel_y)) then
                c:set_region(nil)
                obstacle.unregister(me)
                local z16 = int.i32(me.pos.z + 0x10_0000)
                if s.kind_id == 1 or s.kind_id == 3 then
                    spawn_fx_maybe_dimmed(Vec3.new(me.pos.x, me.pos.y, z16), BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                else
                    spawn_fx_maybe_dimmed(Vec3.new(me.pos.x, me.pos.y, z16), GUARDIAN_OUT_FX)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                if s.kind_id == 1 and me.anim ~= 0 then
                    me.anim, me.anim_loaded = 0, 0xFF
                    me:update_sprite_while_dimmed()
                end
                c:present()
                return
            end

            s.tick += 1
            if s.kind_id == 1 then
                -- Candle1..3: `anim 1` while actively healing (`owner.hp < owner.max_hp`), `anim 0` at full HP!
                local owner = battle.player(me.alliance)
                local healing = owner ~= nil and not owner:status("dead") and owner.hp < owner.max_hp
                local want_anim = if healing then 1 else 0
                if me.anim ~= want_anim then
                    me.anim, me.anim_loaded = want_anim, 0xFF
                end
                if s.tick >= s.interval then
                    s.tick = 0
                    if healing and owner then
                        owner.hp = math.min(owner.max_hp, owner.hp + 1)
                    end
                end
            elseif s.kind_id == 3 then
                -- Anubis (`Atk75(sub=0)` `0x080B51BC`): drains opponent grounded actors `1` HP / `6`f
                -- and emits rising purple poison mist (`14-01:a1 pal 1`) every `16`f!
                if s.tick >= 6 then
                    s.tick = 0
                    local area = regions.other_area[me.alliance]
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = DRAIN_ELEMENT,
                        z = 0,
                        region = area,
                        hit_effect = nil,
                        target = collision.nothing,
                        self_type = collision.drain,
                        damage = DRAIN_DAMAGE,
                        stamina = DRAIN_COUNTER,
                        hit_mod = 0,
                    })
                end
                s.mist_tick -= 1
                if s.mist_tick <= 0 then
                    s.mist_tick = 16
                    local opp_side = bit32.bxor(me.alliance, 1)
                    local panels: { { number } } = {}
                    for py = 1, 3 do
                        for px = 1, 6 do
                            local p = field.panel(px, py)
                            if p and p.alliance == opp_side and field.solid(px, py) then
                                table.insert(panels, { px, py })
                            end
                        end
                    end
                    if #panels > 0 then
                        local pick = panels[(s.mist_idx % #panels) + 1]
                        s.mist_idx = (s.mist_idx + 1) % #panels
                        local cx, cy = field.center(pick[1], pick[2])
                        battle.effect(Vec3.new(cx, cy, 0), POISON_MIST_FX, 0, 0)
                    end
                end
            end

            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                if s.kind_id == 3 then
                    battle.effect(Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000)), BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                end
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if me.timer <= 180 then
                me.visible = bit32.band(me.timer, 2) ~= 0
            end
            c:present()
            me:update_sprite()
        else
            poltrgst.cleanup(me.state)
            me:destroy()
        end
    end,
}

type PlaceCtrlState = {
    which: number, -- 0=rockcube, 1=wind, 2=fan, 3=candle, 4=guardian, 5=anubis
    param1: number,
    param2: number,
    hp_val: number,
    bonus: number,
}

local PLACE_CTRL = new.kind {
    id = "support/place-controller",
    pool = "effect",
    state = { which = "u8", param1 = "u8", param2 = "u8", hp_val = "u16", bonus = "u16" },
    update = dimming_chips.phases {
        name = "PlaceObject",
        effect = function(me: Object)
            local s = me.state :: PlaceCtrlState
            if me.phase_init == 0 then
                if s.which == 3 then
                    -- AE2E `Dim26` (`Candle1..3`): `2`f lead before spawning 1 panel ahead!
                    me.timer = 2
                    me.phase_init = 2
                    return
                end
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx: number = (if user then user.panel_x else me.panel_x) + dir
                local ty: number = if user then user.panel_y else me.panel_y
                if s.which == 5 then
                    -- Anubis drops from `z = 160` (`20`f) during a `90`f dim window and checks occupancy on touchdown!
                    if field.valid(tx, ty) then
                        local o = battle.spawn(SUMMON_OBJ_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                            o.run_while_dimmed = true
                            local st = o.state :: SummonObjState
                            st.kind_id = 3
                            st.interval = s.param1
                            st.tier_pal = s.param2
                            st.init_hp = 50
                            o.hp, o.max_hp = 50, 50
                            obstacle.register(o, me.alliance, 1)
                        end
                    else
                        battle.effect(me.pos, PUFF_FX)
                    end
                    me.timer = 90
                    me.phase_init = 4
                    return
                end
                if field.valid(tx, ty) and field.check(tx, ty, panel_masks.SOLID, panel_masks.OCCUPIED) then
                    if s.which == 0 then
                        -- AE2E `Dim02` (`RockCube`): `SFX 0x93` plays inside `ROCKCUBE_KIND` init; hold dimming `60`f!
                        local o = battle.spawn(ROCKCUBE_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance = me.alliance
                            o.hp, o.max_hp = 200, 200
                            o.run_while_dimmed = true
                            obstacle.register(o, me.alliance, 0)
                        end
                    elseif s.which == 1 or s.which == 2 then
                        local o = battle.spawn(WINDBOX_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance = me.alliance
                            o.hp, o.max_hp = 80, 80
                            o.run_while_dimmed = true
                            ;(o.state :: FanBoxState).pulls = s.which == 2
                            obstacle.register(o, me.alliance, 1)
                        end
                        battle.play_sound(APPEAR_SOUND)
                    else
                        local o = battle.spawn(SUMMON_OBJ_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance, o.flip = me.alliance, me.flip
                            o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                            o.run_while_dimmed = true
                            local st = o.state :: SummonObjState
                            st.kind_id = 2
                            st.interval = s.param1
                            st.tier_pal = s.param2
                            st.init_hp = s.hp_val
                            o.hp, o.max_hp = 10, 10
                            obstacle.register(o, me.alliance, 0)
                        end
                        battle.play_sound(APPEAR_SOUND)
                    end
                else
                    battle.effect(me.pos, PUFF_FX)
                end
                me.timer = if s.which == 0 then 60 else 30
                me.phase_init = 4
                return
            elseif me.phase_init == 2 then
                -- Candle1..3 (`Dim26`): after `2`f lead, spawn 1 panel directly in front on ANY solid unoccupied panel!
                -- No spawn SFX; failed placement explodes (`SFX 0x76` + `BLAST_FX` at `z + 16`); hold dimming `40`f!
                local t = me.timer - 1
                me.timer = int.u16(t)
                if t > 0 then
                    return
                end
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx: number = (if user then user.panel_x else me.panel_x) + dir
                local ty: number = if user then user.panel_y else me.panel_y
                if field.valid(tx, ty) and field.check(tx, ty, panel_masks.SOLID, panel_masks.OCCUPIED) then
                    local o = battle.spawn(SUMMON_OBJ_KIND)
                    if o then
                        o.panel_x, o.panel_y = tx, ty
                        o.alliance, o.flip = me.alliance, me.flip
                        o:set_damage_word(dimming_chips.damage_plus(me, s.bonus))
                        o.run_while_dimmed = true
                        local st = o.state :: SummonObjState
                        st.kind_id = 1
                        st.interval = s.param1
                        st.tier_pal = s.param2
                        st.init_hp = s.hp_val
                        o.hp, o.max_hp = s.hp_val, s.hp_val
                        obstacle.register(o, me.alliance, 1)
                    end
                else
                    local fx_pos: Vec3
                    if field.valid(tx, ty) then
                        local cx, cy = field.center(tx, ty)
                        fx_pos = Vec3.new(cx, cy, 0x10_0000)
                    else
                        fx_pos = Vec3.new(me.pos.x, me.pos.y, int.i32(me.pos.z + 0x10_0000))
                    end
                    spawn_fx_maybe_dimmed(fx_pos, BLAST_FX)
                    battle.play_sound(BLAST_SOUND)
                end
                me.timer = 40
                me.phase_init = 4
                return
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function place_hook(which: number, param1: number, param2: number, hp_val: number?): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(PLACE_CTRL, user, spec)
        if o then
            local s = o.state :: PlaceCtrlState
            s.which = which
            s.param1 = param1
            s.param2 = param2
            s.hp_val = hp_val or 0
            s.bonus = spec.bonus
        end
        return o
    end
end

-- =============================================================================
-- 7. PoisMask (107) & PoisFace (108): Non-dimming A-held poison drain mask!
--    AE2E `ChipAct26` (`0x0808791E`) + `Atk35` (`0x080AC1A8..0x080AC3D8`):
--    - Spawns `"10-1b"` (`pal = 0/1`, `SpriteNoShadow`) on user's panel playing `anim 1` (`53`f)
--      with collision OFF; on completion shifts 1 panel ahead `(ux + facing, uy)`, switches to
--      `anim 2`, plays `SFX 0xF5`, enables `1`-HP mask collision, sprays rising purple poison mist
--      (`14-01:a1 pal 1`) every `16`f, and drains `1` HP every `10`f over `2x1` (`regions.long`) for
--      `PoisMask` or every `5`f over `2x3` (`regions.wide_long`) for `PoisFace`!
-- =============================================================================
type MaskObjState = { wide: boolean, destroyed: boolean, active_phase: boolean, startup: number, mist_tick: number, mist_idx: number }

local POISMASK_OBJ = new.kind {
    id = "support/poismask-obj",
    pool = "attack",
    state = { wide = "bool", destroyed = "bool", active_phase = "bool", startup = "u8", mist_tick = "u8", mist_idx = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            local s = me.state :: MaskObjState
            me.visible = true
            local sp = me.sprite
            sp:load(POISMASK_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = if s.wide then 1 else 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.hp, me.max_hp = 1, 1
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.poison_mask, collision.hit_by_other_side, 5)
            me:set_status("guard", true)
            me.collision:set_region(nil)
            s.destroyed = false
            s.active_phase = false
            -- AE2E `Atk35` (`0x080AC270..0x080AC28A`): `anim 1` runs `53`f on user's panel before activating!
            s.startup = 53
            s.mist_tick = 16
            s.mist_idx = 0
            me.anim, me.anim_loaded = 1, 0xFF
            me.timer = if s.wide then 2 else 10
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            me:hit_spark()
            local s = me.state :: MaskObjState
            if s.active_phase then
                local killed = me:take_damage(0) < 0
                if killed or c:element_damage(5) > 0 or bit32.btest(c.hit_flags, 0x3F800002) then
                    me.hp = 0
                end
            end
            local owner = me.related1
            local interrupted = not owner or not owner.active or owner:status("dead") or not owner:status("using_action")
            if battle.over() or me.hp == 0 or s.destroyed or interrupted then
                if not s.destroyed and owner and owner.related1 == me then
                    owner.related1 = nil
                end
                me.visible = false
                c:set_region(nil)
                me:set_lifecycle("destroy")
                return
            end
            if not battle.dimmed() then
                if not s.active_phase then
                    s.startup -= 1
                    if s.startup <= 0 then
                        local dir = if me.alliance == 0 then 1 else -1
                        me.panel_x = me.panel_x + dir
                        me:set_coordinates_from_panel()
                        me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
                        c.panel_x, c.panel_y = me.panel_x, me.panel_y
                        if field.valid(me.panel_x, me.panel_y) then
                            c:set_region(regions.single)
                        else
                            c:set_region(nil)
                        end
                        me.anim, me.anim_loaded = 2, 0xFF
                        battle.play_sound(POISON_SOUND)
                        s.active_phase = true
                        s.mist_tick = 16
                        me.timer = if s.wide then 2 else 10
                    end
                    me:update_sprite()
                    return
                end

                local reg = if s.wide then regions.wide_long else regions.long
                s.mist_tick -= 1
                if s.mist_tick <= 0 then
                    s.mist_tick = 16
                    local dir = if me.alliance == 0 then 1 else -1
                    local panels: { { number } } = {}
                    for _, off in reg.panels or {} do
                        local px = me.panel_x + off[1] * dir
                        local py = me.panel_y + off[2]
                        if field.valid(px, py) and field.solid(px, py) then
                            panels[#panels + 1] = { px, py }
                        end
                    end
                    if #panels > 0 then
                        local pick = panels[(s.mist_idx % #panels) + 1]
                        s.mist_idx = (s.mist_idx + 1) % #panels
                        local cx, cy = field.center(pick[1], pick[2])
                        battle.effect(Vec3.new(cx, cy, 0), POISON_MIST_FX, 0, 0)
                    end
                end

                me.timer -= 1
                if me.timer <= 0 then
                    -- AE2E `Atk35` (`0x080AC174` / `0x080AC30C`):
                    -- `PoisMask` = 1 HP / 10f over `region 0x02` (`2x1`); `PoisFace` = 1 HP / 5f over `region 0x10` (`2x3`)!
                    me.timer = if s.wide then 5 else 10
                    if field.valid(me.panel_x, me.panel_y) then
                        battle.hitbox(me, {
                            panel_x = me.panel_x,
                            panel_y = me.panel_y,
                            element = DRAIN_ELEMENT,
                            z = 0,
                            region = reg,
                            hit_effect = nil,
                            target = collision.nothing,
                            self_type = collision.drain,
                            damage = DRAIN_DAMAGE,
                            stamina = DRAIN_COUNTER,
                            hit_mod = 0,
                        })
                    end
                end
            end
            if s.active_phase and field.valid(me.panel_x, me.panel_y) then
                c:present()
            end
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type MaskActState = { startup: number, channel: number }

local function make_poison_action(id: string, wide: boolean): Action
    return new.action {
        id = id,
        state = { startup = "i16", channel = "u16" },
        update = function(me: Object, s: MaskActState)
            if me.step == 0 then
                me:open_counter_window()
                me:set_animation(anims.idle(me))
                me:set_status("using_action", true)
                local m = battle.spawn(POISMASK_OBJ)
                if m then
                    m.panel_x, m.panel_y = me.panel_x, me.panel_y
                    m.alliance, m.flip = me.alliance, 0
                    m:set_damage_word(0)
                    m.related1 = me
                    ;(m.state :: MaskObjState).wide = wide
                    me.related1 = m
                end
                -- `1`f step 0 + `56`f startup = `57`f startup + `1200`f channel = `1257`f max!
                s.startup = 56
                s.channel = 1200
                me.step, me.step_init = 4, 0
            elseif me.step == 4 then
                if s.startup > 0 then
                    s.startup -= 1
                    return
                end
                s.channel -= 1
                if s.channel == 0 or not me:held("a") then
                    local m = me.related1
                    if m and m.active then
                        (m.state :: MaskObjState).destroyed = true
                    end
                    me.related1 = nil
                    me:exit_attack()
                end
            else
                me:exit_attack()
            end
        end,
    }
end

-- =============================================================================
-- 8. Catcher (136, `Atk67` `0x080B33A0`) & Mindbndr (137, `Atk01[5]` `0x080885F8`):
--    - Catcher: `"04-24"` UFO (`SFX 0xB0`, `z=16`) glides at `4 px/f` while homing vertically
--      toward the opponent (`±2 px/f`); colliding with an enemy Navi steals their remaining queued
--      chips (`mm_runtime[+0x08] = 10` at `0x08085194`), plays `SFX 0x123`, attaches the captured
--      chip graphic (`Eff29[1]` `"10-3c"` `anim 1`, `z_off = -16`), and ascends away (`z += 2 px/f`)!
--    - Mindbndr: `1`f/panel invisible hitscan wave (`SFX 0x6E`) dealing `30` Null + `180`f `Confuse`!
-- =============================================================================
type SimpleActState = { timer: number }

local CATCHER_CHIP_KIND = new.kind {
    id = "support/catcher-chip",
    pool = "effect",
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(CATCHER_CHIP_SPRITE)
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local owner = me.related1
            if battle.over() or not owner or not owner.active or owner.lifecycle == "destroy" then
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            local op = owner.pos
            me.pos = Vec3.new(op.x, op.y, math.max(0, int.i32(op.z - 0x10_0000)))
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type CatcherUfoState = { retreating: boolean, vx: number }

local CATCHER_UFO_KIND = new.kind {
    id = "support/catcher-ufo",
    pool = "attack",
    state = { retreating = "bool", vx = "i32" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                me:free()
                return
            end
            me.visible = true
            local sp = me.sprite
            sp:load(CATCHER_UFO_SPRITE)
            sp.shadow = "ground"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            -- AE2E `0x080B34A6`: the first update switches to `anim 1` (neutral -> smiling face, held); `anim 0` is the frown.
            me.anim, me.anim_loaded = 1, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0x10_0000)
            me.hp, me.max_hp = 1, 1
            local s = me.state :: CatcherUfoState
            s.retreating = false
            s.vx = me.facing * 0x04_0000
            if not me:create_collision() then
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision.self_damage = 0
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(ZAPRING_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me.sprite.white = false
            local s = me.state :: CatcherUfoState
            if battle.over() then
                c:set_region(nil)
                local chip_fx = me.related1
                if chip_fx and chip_fx.active then
                    chip_fx.visible = false
                    chip_fx:set_lifecycle("destroy")
                end
                me.related1 = nil
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                if not s.retreating then
                    c:present()
                end
                return
            end
            local dir = if me.alliance == 0 then 1 else -1
            if s.retreating then
                -- AE2E `0x080B359C`: decelerate horizontally (`vx -= dir * 0x2000`) and rise `z += 2 px/f` to `z = 160`!
                s.vx = int.i32(s.vx - dir * 0x2000)
                local pos = me.pos
                local nz = int.i32(pos.z + 0x02_0000)
                me.pos = Vec3.new(int.i32(pos.x + s.vx), pos.y, nz)
                if nz >= 0xA0_0000 then
                    c:set_region(nil)
                    local chip_fx = me.related1
                    if chip_fx and chip_fx.active then
                        chip_fx.visible = false
                        chip_fx:set_lifecycle("destroy")
                    end
                    me.related1 = nil
                    me.visible = false
                    me:set_lifecycle("destroy")
                    return
                end
                me:update_sprite()
                return
            end

            -- AE2E `Atk67` (`0x080B360C..0x080B3632`): check body/obstacle contact FIRST (`0x3E000000`);
            -- only if no contact occurred does incoming damage (`total_damage > 0`) destroy the UFO
            -- with `SFX 0x6F` + `Eff00[0]` explosion (`0x080B345E`)!
            local opp_side = bit32.bxor(me.alliance, 1)
            local touched = false
            local stole = false
            local opp = battle.player(opp_side)
            if
                opp
                and opp.active
                and not opp:status("dead")
                and not opp:status("invisible")
                and not opp:status("submerged")
                and not opp:status("invulnerable")
                and opp.panel_x == me.panel_x
                and opp.panel_y == me.panel_y
            then
                touched = true
                -- AE2E `0x0808305E` + `0x0808518A`: steals opponent's remaining queued turn chips!
                local cur = battle.hand_cursor(opp_side)
                for slot = cur, 9 do
                    if battle.hand_entry(opp_side, slot, "chip") ~= nil then
                        stole = true
                        battle.set_hand_entry(opp_side, slot, "chip", nil)
                        battle.set_hand_entry(opp_side, slot, "damage", 0)
                        battle.set_hand_entry(opp_side, slot, "attack_bonus", 0)
                        battle.set_hand_entry(opp_side, slot, "charge_bonus", 0)
                    end
                end
                if opp.chips_held > 0 then
                    stole = true
                    opp.chips_held = 0
                end
            elseif bit32.btest(c.hit_flags, 0x3E000000) then
                touched = true
            end

            if touched then
                if stole then
                    battle.play_sound(CATCHER_STEAL_SOUND)
                    local chip_fx = battle.spawn(CATCHER_CHIP_KIND, Vec3.new(me.pos.x, me.pos.y, math.max(0, int.i32(me.pos.z - 0x10_0000))))
                    if chip_fx then
                        chip_fx.alliance = me.alliance
                        chip_fx.related1 = me
                        me.related1 = chip_fx
                    end
                end
                c:set_region(nil)
                s.retreating = true
                s.vx = dir * 0x02_0000
                me:update_sprite()
                return
            end

            if me:take_damage(0) < 0 then
                me.hp = 0
            end
            me:hit_spark()
            if me.hp == 0 then
                battle.play_sound(HIT_SOUND)
                battle.effect(me.pos, BLAST_FX)
                c:set_region(nil)
                local chip_fx = me.related1
                if chip_fx and chip_fx.active then
                    chip_fx.visible = false
                    chip_fx:set_lifecycle("destroy")
                end
                me.related1 = nil
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            -- Legacy Collection fix (E2-04): advance `vx` and home vertically at `±2 px/f` toward caster's own row!
            local owner = battle.player(me.alliance)
            local pos = me.pos
            local ny = pos.y
            if owner and owner.active and not owner:status("dead") then
                local dy = owner.pos.y - ny
                if dy > 0 then
                    ny = int.i32(ny + math.min(dy, 0x02_0000))
                elseif dy < 0 then
                    ny = int.i32(ny - math.min(-dy, 0x02_0000))
                end
            end
            me.pos = Vec3.new(int.i32(pos.x + s.vx), ny, pos.z)
            me:set_panel_from_coordinates()
            if not field.valid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c.panel_x, c.panel_y = me.panel_x, me.panel_y
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

local MINDBNDR_SHOT = projectile.variant {
    id = "support/mindbndr-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 0,
    element = "null",
    spark = sparks.stun,
    status = statuses.confuse,
}

local MINDBNDR_ACTION = new.action {
    id = "mindbndr/action",
    state = { timer = "u16" },
    update = function(me: Object, s: SimpleActState)
        if me.step == 0 then
            if me.step_init == 0 then
                me:set_animation(anims.buster_shoot(me))
                me:open_counter_window()
                me:set_status("using_action", true)
                me:set_navi_state("controllable", false)
                s.timer = 0
                me.step_init = 4
                return
            end
            s.timer += 1
            if s.timer == 2 then
                battle.play_sound(BUSTER_SOUND)
                local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
                me.attack_count = projectile_lib.fire(me, {
                    variant = MINDBNDR_SHOT,
                    damage = word,
                    z = 0x18_0000,
                })
                me.step, me.step_init = 4, 0
            end
        else
            if me.step_init == 0 then
                s.timer = me.attack_count
                me.step_init = 4
            end
            -- Unlock D-pad movement immediately after firing (matching buster recovery)!
            if me:can_move() then
                local dir = me:held_direction()
                if dir ~= 0 and me:step_target(dir) ~= nil then
                    me.chip_lockout = math.max(me.chip_lockout, 10)
                    me:exit_attack(true)
                    me:start_move(dir)
                    return
                end
            end
            s.timer -= 1
            if s.timer <= 0 then
                me.chip_lockout = math.max(me.chip_lockout, 10)
                me:set_navi_state("controllable", true)
                me:exit_attack()
            end
        end
    end,
}

local CATCHER_ACTION = new.action {
    id = "catcher/action",
    state = { timer = "u16" },
    update = function(me: Object, s: SimpleActState)
        if me.step_init == 0 then
            me:set_animation(anims.THROW_LOW)
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 8 then
            local sx = me.panel_x + me.facing
            if field.valid(sx, me.panel_y) then
                local u = battle.spawn(CATCHER_UFO_KIND)
                if u then
                    u.panel_x, u.panel_y = sx, me.panel_y
                    u.alliance, u.flip = me.alliance, me.flip
                end
            end
        elseif s.timer >= 22 then
            me:exit_attack()
        end
    end,
}

-- =============================================================================
-- Chip Definitions (43 chips)
-- =============================================================================
local recov10: Chip = {
    action = make_recov_action("recov10/action", 10),
    codes = { "A", "C", "E", "G", "L", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 0,
    mb = 2,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov30: Chip = {
    action = make_recov_action("recov30/action", 30),
    codes = { "B", "D", "F", "H", "M", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov50: Chip = {
    action = make_recov_action("recov50/action", 50),
    codes = { "C", "E", "G", "I", "N", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 1,
    mb = 8,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov80: Chip = {
    action = make_recov_action("recov80/action", 80),
    codes = { "D", "F", "H", "J", "O", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov120: Chip = {
    action = make_recov_action("recov120/action", 120),
    codes = { "O", "Q", "S", "U", "W", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov150: Chip = {
    action = make_recov_action("recov150/action", 150),
    codes = { "N", "P", "R", "T", "V", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 2,
    mb = 48,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov200: Chip = {
    action = make_recov_action("recov200/action", 200),
    codes = { "M", "N", "U", "V", "W", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local recov300: Chip = {
    action = make_recov_action("recov300/action", 300),
    codes = { "O", "R", "V", "W", "Z", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 3,
    mb = 80,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local panlgrab: Chip = {
    codes = { "B", "H", "K", "L", "P", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 0,
    mb = 4,
    damage = 10,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = grab.panel,
}

local areagrab: Chip = {
    codes = { "E", "L", "R", "S", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 8,
    damage = 10,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = grab.area,
}

local grabrvng: Chip = {
    codes = { "A", "L", "P", "S", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 30,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = util_hook(5),
}

local geddon1: Chip = {
    codes = { "C", "K", "L", "Q", "S", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 1,
    mb = 16,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = geddon.geddon1,
}

local geddon2: Chip = {
    codes = { "J", "M", "R", "T", "Z", "*" },
    element = "null",
    family = "break",
    class = "standard",
    rarity = 2,
    mb = 32,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = geddon.geddon2,
}

local geddon3: Chip = {
    codes = { "E", "J", "N", "P", "Y", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 48,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = geddon.geddon3,
}

local magline: Chip = {
    codes = { "A", "E", "I", "M", "Q", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("magnet", panel_chips.ANY, "row"),
}

local lavaline: Chip = {
    codes = { "A", "F", "J", "M", "R", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("lava", panel_chips.ANY, "row"),
}

local iceline: Chip = {
    codes = { "B", "E", "J", "N", "Q", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("ice", panel_chips.ANY, "row"),
}

local grasslne: Chip = {
    codes = { "B", "F", "I", "N", "R", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 24,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("grass", panel_chips.ANY, "row"),
}

local lavastge: Chip = {
    codes = { "D", "H", "M", "U", "V", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("lava", panel_chips.ANY, "all"),
}

local icestage: Chip = {
    codes = { "A", "C", "E", "I", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("ice", panel_chips.ANY, "all"),
}

local grassstg: Chip = {
    codes = { "B", "D", "H", "P", "R", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("grass", panel_chips.ANY, "all"),
}

local holypanl: Chip = {
    codes = { "C", "E", "H", "L", "R", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 22,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("holy", panel_chips.ANY, "front"),
}

local snctuary: Chip = {
    codes = { "A", "C", "E", "L", "S", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 4,
    mb = 99,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = stage_hook("holy", panel_chips.OWN_AREA, "all"),
}

local repair: Chip = {
    codes = { "A", "C", "E", "L", "P", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 8,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = util_hook(4),
}

local candle1: Chip = {
    codes = { "C", "F", "I", "M", "V", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 0,
    mb = 50,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(3, 4, 0, 50),
}

local candle2: Chip = {
    codes = { "A", "G", "J", "L", "T", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 1,
    mb = 60,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(3, 8, 1, 100),
}

local candle3: Chip = {
    codes = { "B", "E", "H", "N", "W", "*" },
    element = "null",
    family = "recovery",
    class = "standard",
    rarity = 2,
    mb = 70,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(3, 12, 2, 300),
}

local rockcube: Chip = {
    codes = { "B", "D", "G", "M", "V", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 0,
    mb = 16,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(0, 0, 0),
}

local guardian: Chip = {
    codes = { "O", "P", "U", "V", "Z", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 3,
    mb = 54,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(4, 0, 0),
}

local wind: Chip = {
    codes = { "G", "J", "O", "Q", "T", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 0,
    mb = 10,
    damage = 10,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(1, 0, 0),
}

local fan: Chip = {
    codes = { "A", "G", "L", "N", "Y", "*" },
    element = "null",
    family = "wind",
    class = "standard",
    rarity = 1,
    mb = 10,
    damage = 10,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(2, 0, 0),
}

local poismask: Chip = {
    action = make_poison_action("poismask/action", false),
    codes = { "D", "S", "U", "W", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 24,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local poisface: Chip = {
    action = make_poison_action("poisface/action", true),
    codes = { "P", "Q", "U", "W", "Y", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 30,
    damage = 100,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local anubis: Chip = {
    codes = { "H", "K", "M", "U", "W", "*" },
    element = "null",
    family = "summon",
    class = "standard",
    rarity = 4,
    mb = 90,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = place_hook(5, 0, 0),
}

local slogauge: Chip = {
    codes = { "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 10,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = gauge_speed.slow,
}

local fstgauge: Chip = {
    codes = { "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 10,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = gauge_speed.fast,
}

local fullcust: Chip = {
    action = FULLCUST_ACTION,
    codes = { "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 10,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local catcher: Chip = {
    action = CATCHER_ACTION,
    codes = { "F", "I", "J", "N", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 12,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "standard_library", "library" },
}

local mindbndr: Chip = {
    action = MINDBNDR_ACTION,
    codes = { "D", "I", "M", "N", "T", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 38,
    damage = 30,
    hit_param = 0,
    lockout = 10,
    flags = { "standard_library", "library" },
}

local escape: Chip = {
    codes = { "F", "H", "J", "L", "N", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 1,
    mb = 64,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = util_hook(7),
}

local airshoes: Chip = {
    codes = { "A", "J", "O", "V", "Z", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 2,
    mb = 12,
    damage = 0,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = util_hook(6),
}

local jealosy: Chip = {
    codes = { "E", "J", "O", "R", "U", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 3,
    mb = 22,
    damage = 50,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = util_hook(8),
}

local poltrgst: Chip = {
    codes = { "E", "P", "R", "U", "W", "*" },
    element = "null",
    family = "null",
    class = "standard",
    rarity = 4,
    mb = 50,
    damage = 200,
    hit_param = 0,
    lockout = 0,
    flags = { "dimming", "standard_library", "library" },
    dimming = util_hook(9),
}

return {
    recov10 = recov10,
    recov30 = recov30,
    recov50 = recov50,
    recov80 = recov80,
    recov120 = recov120,
    recov150 = recov150,
    recov200 = recov200,
    recov300 = recov300,
    panlgrab = panlgrab,
    areagrab = areagrab,
    grabrvng = grabrvng,
    geddon1 = geddon1,
    geddon2 = geddon2,
    geddon3 = geddon3,
    magline = magline,
    lavaline = lavaline,
    iceline = iceline,
    grasslne = grasslne,
    lavastge = lavastge,
    icestage = icestage,
    grassstg = grassstg,
    holypanl = holypanl,
    snctuary = snctuary,
    repair = repair,
    candle1 = candle1,
    candle2 = candle2,
    candle3 = candle3,
    rockcube = rockcube,
    guardian = guardian,
    wind = wind,
    fan = fan,
    poismask = poismask,
    poisface = poisface,
    anubis = anubis,
    slogauge = slogauge,
    fstgauge = fstgauge,
    fullcust = fullcust,
    catcher = catcher,
    mindbndr = mindbndr,
    escape = escape,
    airshoes = airshoes,
    jealosy = jealosy,
    poltrgst = poltrgst,
}
