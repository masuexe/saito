--!strict
-- EXE2 Support, Recovery, Area/Panel Control, Wind/Fan (NO barrier-pop!), Poison/Anubis,
-- RockCube, Guardian, Gauge, Jealosy & Poltrgst Chips (43 chips):
--   recov10..recov300 (8), panlgrab, areagrab, grabrvng, geddon1..3,
--   magline, lavaline, iceline, grasslne, lavastge, icestage, grassstg, holypanl, snctuary,
--   repair, candle1..3, rockcube, guardian, wind, fan, poismask, poisface, anubis,
--   slogauge, fstgauge, fullcust, catcher, mindbndr, escape, airshoes, jealosy, poltrgst.

local anims = require("../lib/anims")
local collision = require("../rules/collision")
local dimming_chips = require("@exelib/dimming")
local gauge_speed = require("../lib/gauge_speed")
local grab = require("../lib/grab")
local hitbox = require("../lib/hitbox")
local panel_changer = require("@exelib/panel_changer")
local panel_chips = require("@exelib/panel_chips/controller")
local projectile = require("../objects/projectile")
local regions = require("@exelib/regions")
local sparks = require("../lib/sparks")
local statuses = require("../rules/status")

local CUBE_SPRITE = asset.sprite("cube")
local GUARDIAN_SPRITE = asset.sprite("guardian")
local WINDBOX_SPRITE = asset.sprite("wind-box")
local POISMASK_SPRITE = asset.sprite("poismask")
local ANUBIS_SPRITE = asset.sprite("anubis")
local HEAL_SPRITE = asset.sprite("heal")

local BLAST_FX = new.effect { sprite = asset.sprite("explosion"), anim = 0, palette = 0, steps = 24 }
local PUFF_FX = new.effect { sprite = asset.sprite("small-puff"), anim = 1, palette = 0, steps = 16 }
local HEAL_FX = new.effect { sprite = HEAL_SPRITE, anim = 0, palette = 0, steps = 16 }
local PARA_FX = new.effect { sprite = asset.sprite("paralyze-fx"), anim = 0, palette = 0, steps = 10 }

local APPEAR_SOUND = asset.sound("appear")
local FADE_SOUND = asset.sound("fade")
local CRACK_SOUND = asset.sound("panel-crack")
local QUAKE_SOUND = asset.sound("quake")
local WIND_SOUND = asset.sound("wind")
local POISON_SOUND = asset.sound("poison-cloud")
local LIGHTNING_SOUND = asset.sound("lightning")
local STAGE_TICK_SOUND = asset.sound("areagrab-flash")
local STAGE_DONE_SOUND = asset.sound("areagrab-fall")
local INVIS_SOUND = asset.sound("invisible")
local CONFUSE_SOUND = asset.sound("confusion")
local ERROR_SOUND = asset.sound("sfx-error")
local BLAST_SOUND = asset.sound("hit-bomb")
local THROW_SOUND = asset.sound("minibomb-throw")

local SOLID_PANEL = 0x10
local OCCUPIED_PANEL = 0x0F880080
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
                me:heal(hp, true)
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
type UtilCtrlState = { mode: number, bonus: number }

local UTIL_CTRL = new.kind {
    id = "support/util-controller",
    pool = "effect",
    state = { mode = "u8", bonus = "u16" },
    update = dimming_chips.phases {
        name = "SupportUtil",
        effect = function(me: Object)
            local s = me.state :: UtilCtrlState
            if me.phase_init == 0 then
                local side = me.alliance
                local opp_side = bit32.bxor(side, 1)
                if s.mode == 1 then
                    -- Geddon1: crack all solid panels!
                    for y = 1, 3 do
                        for x = 1, 6 do
                            field.crack(x, y)
                        end
                    end
                    battle.play_sound(QUAKE_SOUND)
                    battle.shake_camera(1, 24)
                elseif s.mode == 2 then
                    -- Geddon2: break all unoccupied solid panels!
                    for y = 1, 3 do
                        for x = 1, 6 do
                            if field.break_empty(x, y) then
                                local cx, cy = field.center(x, y)
                                local fx = battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                                if fx then
                                    fx.run_while_dimmed = true
                                end
                            end
                        end
                    end
                    battle.play_sound(QUAKE_SOUND)
                    battle.shake_camera(2, 30)
                elseif s.mode == 3 then
                    -- Geddon3: convert unoccupied solid panels into Poison swamp!
                    for y = 1, 3 do
                        for x = 1, 6 do
                            if field.check(x, y, SOLID_PANEL, OCCUPIED_PANEL) then
                                field.overwrite(x, y, "poison")
                            end
                        end
                    end
                    battle.play_sound(POISON_SOUND)
                elseif s.mode == 4 then
                    -- Repair: restore own-area non-missing panels back to Normal!
                    for y = 1, 3 do
                        for x = 1, 6 do
                            local p = field.panel(x, y)
                            if p and p.alliance == side and p.kind ~= "missing" then
                                field.set_type(x, y, "normal")
                            end
                        end
                    end
                    battle.play_sound(STAGE_DONE_SOUND)
                elseif s.mode == 5 then
                    -- GrabRvng: 30 * stolen enemy panels!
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
                        local unit = bit32.band(dimming_chips.damage_plus(me, s.bonus), 0xFFFF)
                        local total = math.min(9999, unit * stolen)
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
                            damage = total,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.play_sound(BLAST_SOUND)
                    else
                        battle.play_sound(ERROR_SOUND)
                    end
                elseif s.mode == 6 then
                    -- AirShoes!
                    local user = me.related1 or battle.player(side)
                    if user then
                        user:set_status("air_shoe", true)
                        battle.navi(side).air_shoes = true
                        local fx = battle.effect(user.pos, HEAL_FX)
                        if fx then
                            fx.run_while_dimmed = true
                        end
                    end
                    battle.play_sound(INVIS_SOUND)
                elseif s.mode == 7 then
                    -- Escape!
                    battle.play_sound(ERROR_SOUND)
                elseif s.mode == 8 then
                    -- Jealosy: destroys opponent's remaining queued hand chips and deals 50 per chip!
                    local opp = battle.player(opp_side)
                    local destroyed = 0
                    local cur = battle.hand_cursor(opp_side)
                    while true do
                        local ch = battle.hand_entry(opp_side, cur, "chip") :: Chip?
                        if ch == nil then
                            break
                        end
                        destroyed += 1
                        battle.advance_hand(opp_side)
                        cur = battle.hand_cursor(opp_side)
                    end
                    if opp and opp.chips_held > destroyed then
                        destroyed = opp.chips_held
                    end
                    if opp then
                        opp.chips_held = 0
                    end
                    if opp and not opp:status("dead") and destroyed > 0 then
                        local unit = bit32.band(dimming_chips.damage_plus(me, s.bonus), 0xFFFF)
                        local total = math.min(9999, unit * destroyed)
                        hitbox.dim(me, {
                            panel_x = opp.panel_x,
                            panel_y = opp.panel_y,
                            element = 0,
                            z = 0,
                            region = regions.single,
                            hit_effect = sparks.chip_destruction,
                            target = collision.hits_navis,
                            self_type = collision.chip_destroy_break,
                            damage = total,
                            stamina = me.stamina,
                            hit_mod = 3,
                        })
                        battle.play_sound(BLAST_SOUND)
                    else
                        battle.play_sound(APPEAR_SOUND)
                    end
                else
                    -- Poltrgst: hurls all field obstacles at opponent actors for 200 dmg each!
                    local opp_actors = battle.alive_actors(opp_side)
                    local tx, ty = if side == 0 then 5 else 2, 2
                    if #opp_actors > 0 then
                        tx, ty = opp_actors[1].panel_x, opp_actors[1].panel_y
                    end
                    local word = dimming_chips.damage_plus(me, s.bonus)
                    local thrown_any = false
                    for _, obj in field.all_objects(side) do
                        if obj.active and obstacle.present(obj) then
                            obstacle.throw(obj, side, tx, ty, 16, word)
                            thrown_any = true
                        end
                    end
                    battle.play_sound(if thrown_any then THROW_SOUND else APPEAR_SOUND)
                end
                me.timer = 30
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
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
type CubeState = { slide_dir: number, step_ticks: number, target_x: number }

local function can_cube_slide_to(nx: number, ny: number): boolean
    return field.valid(nx, ny) and field.check(nx, ny, SOLID_PANEL, OBSTACLE_BLOCK)
end

local function cube_destroy(me: Object)
    local s = me.state :: CubeState
    s.slide_dir = 0
    if me.has_collision then
        me.collision:set_region(nil)
    end
    me:unreserve_panel(me.future_panel_x, me.future_panel_y)
    obstacle.release_tracking(me)
    obstacle.unregister(me)
    battle.effect(me.pos, PUFF_FX)
    if me.hp == 0 then
        battle.play_sound(CRACK_SOUND)
    end
    me.visible = false
    me:set_lifecycle("destroy")
end

local CUBE_ACTIONS: { [number]: (Object) -> () } = {
    [0] = function(me: Object)
        if not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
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
                s.slide_dir = 0
            end
        end
    end,
}

local function tick_cube(me: Object)
    me.visible = true
    me.sprite.white = false
    local s = me.state :: CubeState
    local prev_hp = me.hp
    obstacle.take_hits(me)
    local raw_hits = if me.has_collision then me.collision.hit_flags else 0
    local push_bits = bit32.band(raw_hits, 0x0300)
    local pushed_only = (push_bits == 0x0100 or push_bits == 0x0200) and not bit32.btest(raw_hits, CRUSHING_BITS)
    if pushed_only and prev_hp > 0 then
        me.hp = prev_hp
        me.sprite.white = false
        if s.slide_dir == 0 and me.action == obstacle.action_byte(me, 8) then
            local dir = if push_bits == 0x0100 then 1 else -1
            local next_x = me.panel_x + dir
            if can_cube_slide_to(next_x, me.panel_y) then
                s.slide_dir = dir
                s.target_x = next_x
                s.step_ticks = 4
                me.future_panel_x = next_x
            end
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
    me:update_sprite()
    if me.has_collision then
        me.collision:present()
    end
end

local ROCKCUBE_KIND = new.kind {
    id = "support/rockcube",
    pool = "attack",
    state = { slide_dir = "i8", step_ticks = "u8", target_x = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) then
                obstacle.unregister(me)
                me:free()
                return
            end
            me.visible = true
            local sprite = me.sprite
            sprite:load(CUBE_SPRITE)
            sprite.shadow = "ground"
            me.anim, me.anim_loaded = 0, 0xFF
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
            me.collision:set_hit_effect(sparks.breaking)
            me.collision:set_region(nil)
            me.collision:present()
            me.lifecycle = "update"
            tick_cube(me)
        elseif l == "update" then
            tick_cube(me)
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 5. Wind (147) & Fan (148):
--    EXE2 Authentic Rule: pushes/pulls enemy actors ONLY — NEVER strips Barriers or Auras!
--    (Uses `collision.nothing` instead of `collision.wind_strip`.)
-- =============================================================================
type FanBoxState = { pulls: boolean, wait: number }

local WINDBOX_KIND = new.kind {
    id = "support/windbox",
    pool = "attack",
    state = { pulls = "bool", wait = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: FanBoxState
            me.visible = true
            local sp = me.sprite
            sp:load(WINDBOX_SPRITE)
            sp.shadow = "with_sprite"
            sp.palette = if s.pulls then 1 else 0
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.hp, me.max_hp = 100, 100
            me.timer = 840 -- 14s in EXE2
            s.wait = 12
            if not me:create_collision() then
                obstacle.unregister(me)
                me:free()
                return
            end
            me:setup_collision(collision.own_object, collision.hit_by_other_side, 3)
            me.collision:set_region(regions.single)
            me.collision:present()
            battle.play_sound(WIND_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:take_damage(0)
            me:hit_spark()
            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, BLAST_FX)
                battle.play_sound(BLAST_SOUND)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end
            local s = me.state :: FanBoxState
            s.wait -= 1
            if s.wait == 0 then
                s.wait = 24
                local opp_side = bit32.bxor(me.alliance, 1)
                local dir = if me.alliance == 0 then 1 else -1
                local step_dx = if s.pulls then -dir else dir
                for _, opp in battle.alive_actors(opp_side) do
                    if not opp:status("dead") and opp:can_move() then
                        local nx = opp.panel_x + step_dx
                        local ny = opp.panel_y
                        if field.valid(nx, ny) then
                            local np = field.panel(nx, ny)
                            if np and np.alliance == opp_side and field.check(nx, ny, SOLID_PANEL, OCCUPIED_PANEL) then
                                opp.panel_x = nx
                                opp.future_panel_x, opp.future_panel_y = nx, ny
                                opp:set_coordinates_from_panel()
                                if opp.has_collision then
                                    opp:update_collision_panels()
                                end
                            end
                        end
                    end
                end
            end
            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

-- =============================================================================
-- 6. Candle1..3 (141..143), Guardian (146), Anubis (149) Summon Obstacles!
-- =============================================================================
type SummonObjState = {
    kind_id: number, -- 1=candle, 2=guardian, 3=anubis
    interval: number,
    tick: number,
    heals_left: number,
}

local SUMMON_OBJ_KIND = new.kind {
    id = "support/summon-statue",
    pool = "attack",
    state = { kind_id = "u8", interval = "u8", tick = "u8", heals_left = "u8" },
    update = function(me: Object)
        local l = me.lifecycle
        if l == "init" then
            if battle.over() or not field.valid(me.panel_x, me.panel_y) or not field.check(me.panel_x, me.panel_y, SOLID_PANEL, OCCUPIED_PANEL) then
                obstacle.unregister(me)
                me:free()
                return
            end
            local s = me.state :: SummonObjState
            me.visible = true
            local sp = me.sprite
            if s.kind_id == 2 then
                sp:load(GUARDIAN_SPRITE)
                me.hp, me.max_hp = 200, 200
            elseif s.kind_id == 3 then
                sp:load(ANUBIS_SPRITE)
                me.hp, me.max_hp = 160, 160
            else
                sp:load(CUBE_SPRITE)
                sp.palette = 1
                me.hp, me.max_hp = 100, 100
            end
            sp.shadow = "with_sprite"
            sp:set_flip(bit32.bxor(me.alliance, 1))
            me.anim, me.anim_loaded = 0, 0xFF
            me:set_coordinates_from_panel()
            me.pos = Vec3.new(me.pos.x, me.pos.y, 0)
            me.future_panel_x, me.future_panel_y = me.panel_x, me.panel_y
            me.timer = 3600
            s.tick = 0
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
            me.collision:set_region(regions.single)
            me.collision:present()
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            local s = me.state :: SummonObjState
            local prev_hp = me.hp
            local attackers = c:hit_by()
            me:take_damage(0)
            me:hit_spark()

            -- Guardian: punishes whichever side struck it with 200 Elec lightning!
            if s.kind_id == 2 and me.hp < prev_hp and #attackers > 0 then
                local punish_side = attackers[1].alliance
                local atk_side = bit32.bxor(punish_side, 1)
                local orig_side = me.alliance
                me.alliance = atk_side
                local area = regions.other_area[atk_side]
                hitbox.spawn(me, {
                    panel_x = me.panel_x,
                    panel_y = me.panel_y,
                    element = 3, -- elec
                    z = 0,
                    region = area,
                    hit_effect = sparks.elec,
                    target = collision.hits_navis,
                    self_type = collision.piercing,
                    damage = me.damage,
                    stamina = me.stamina,
                    hit_mod = 3,
                })
                battle.region_effects(me.panel_x, me.panel_y, area, atk_side, PARA_FX, 0)
                battle.play_sound(LIGHTNING_SOUND)
                me.alliance = orig_side
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end

            if battle.over() or me.hp <= 0 or not field.solid(me.panel_x, me.panel_y) then
                c:set_region(nil)
                obstacle.unregister(me)
                battle.effect(me.pos, PUFF_FX)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            if battle.dimmed() then
                c:present()
                return
            end

            s.tick += 1
            if s.kind_id == 1 then
                -- Candle1..3: periodic owner heal!
                if s.tick >= s.interval then
                    s.tick = 0
                    local owner = battle.player(me.alliance)
                    if owner and not owner:status("dead") then
                        owner:heal(10, false)
                        battle.effect(owner.pos, HEAL_FX)
                    end
                    s.heals_left -= 1
                    if s.heals_left == 0 then
                        c:set_region(nil)
                        obstacle.unregister(me)
                        me.visible = false
                        me:set_lifecycle("destroy")
                        return
                    end
                end
            elseif s.kind_id == 3 then
                -- Anubis: drains opponent grounded actors by 1 HP every 6 ticks (`col[+0x1E]` direct drain)!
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
            end

            me.timer -= 1
            if me.timer <= 0 then
                c:set_region(nil)
                obstacle.unregister(me)
                me.visible = false
                me:set_lifecycle("destroy")
                return
            end
            c:present()
            me:update_sprite()
        else
            me:destroy()
        end
    end,
}

type PlaceCtrlState = {
    which: number, -- 0=rockcube, 1=wind, 2=fan, 3=candle, 4=guardian, 5=anubis
    param1: number,
    param2: number,
    bonus: number,
}

local PLACE_CTRL = new.kind {
    id = "support/place-controller",
    pool = "effect",
    state = { which = "u8", param1 = "u8", param2 = "u8", bonus = "u16" },
    update = dimming_chips.phases {
        name = "PlaceObject",
        effect = function(me: Object)
            if me.phase_init == 0 then
                local s = me.state :: PlaceCtrlState
                local user = me.related1 or battle.player(me.alliance)
                local dir = if me.alliance == 0 then 1 else -1
                local tx = (if user then user.panel_x else me.panel_x) + dir
                local ty = if user then user.panel_y else me.panel_y
                if field.valid(tx, ty) then
                    if s.which == 0 then
                        local o = battle.spawn(ROCKCUBE_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance = me.alliance
                            o.run_while_dimmed = true
                            obstacle.register(o, me.alliance, 0)
                        end
                        battle.play_sound(FADE_SOUND)
                    elseif s.which == 1 or s.which == 2 then
                        local o = battle.spawn(WINDBOX_KIND)
                        if o then
                            o.panel_x, o.panel_y = tx, ty
                            o.alliance = me.alliance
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
                            st.kind_id = s.which - 2
                            st.interval = s.param1
                            st.heals_left = s.param2
                            obstacle.register(o, me.alliance, 1)
                        end
                        battle.play_sound(if s.which == 5 then POISON_SOUND else APPEAR_SOUND)
                    end
                end
                me.timer = 30
                me.phase_init = 4
            end
            local t = me.timer - 1
            me.timer = int.u16(t)
            if t <= 0 then
                dimming_chips.done(me)
            end
        end,
    },
}

local function place_hook(which: number, param1: number, param2: number): (user: Object, spec: DimmingChipSpec) -> Object?
    return function(user: Object, spec: DimmingChipSpec): Object?
        local o = dimming_chips.spawn(PLACE_CTRL, user, spec)
        if o then
            local s = o.state :: PlaceCtrlState
            s.which = which
            s.param1 = param1
            s.param2 = param2
            s.bonus = spec.bonus
        end
        return o
    end
end

-- =============================================================================
-- 7. PoisMask (107) & PoisFace (108): Non-dimming A-held poison drain mask!
-- =============================================================================
type MaskObjState = { wide: boolean, destroyed: boolean }

local POISMASK_OBJ = new.kind {
    id = "support/poismask-obj",
    pool = "attack",
    state = { wide = "bool", destroyed = "bool" },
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
            me.collision:set_region(regions.single)
            me.collision:present()
            s.destroyed = false
            me.anim, me.anim_loaded = 0, 0xFF
            me.timer = 6
            battle.play_sound(POISON_SOUND)
            me:set_lifecycle("update")
            me:update_sprite()
        elseif l == "update" then
            local c = me.collision
            c:remove()
            me:hit_spark()
            if bit32.btest(c.hit_flags, 0x3F800000) or me:take_damage(0) < 0 then
                me.hp = 0
            end
            local s = me.state :: MaskObjState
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
                me.timer -= 1
                if me.timer <= 0 then
                    me.timer = 6
                    battle.hitbox(me, {
                        panel_x = me.panel_x,
                        panel_y = me.panel_y,
                        element = DRAIN_ELEMENT,
                        z = 0,
                        region = if s.wide then regions.wide_long else regions.row,
                        hit_effect = nil,
                        target = collision.nothing,
                        self_type = collision.drain,
                        damage = DRAIN_DAMAGE,
                        stamina = DRAIN_COUNTER,
                        hit_mod = 0,
                    })
                end
            end
            c:present()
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
                local tx = me.panel_x + me.facing
                if field.valid(tx, me.panel_y) then
                    local m = battle.spawn(POISMASK_OBJ)
                    if m then
                        m.panel_x, m.panel_y = tx, me.panel_y
                        m.alliance, m.flip = me.alliance, 0
                        m:set_damage_word(0)
                        m.related1 = me
                        ;(m.state :: MaskObjState).wide = wide
                        me.related1 = m
                    end
                end
                s.startup = 24
                s.channel = 600
                me.step, me.step_init = 4, 0
            elseif me.step == 4 then
                if s.startup > 0 then
                    s.startup -= 1
                    return
                end
                s.channel -= 1
                local m = me.related1
                if s.channel == 0 or m == nil or not m.active or not me:held("a") then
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
-- 8. Catcher (136) & MindBndr (137): Non-dimming row utilities!
-- =============================================================================
type SimpleActState = { timer: number }

local MINDBNDR_SHOT = projectile.variant {
    id = "support/mindbndr-shot",
    collision = { is = collision.attack, hits = collision.hits_navis },
    hit_mod = 3,
    element = "null",
    spark = sparks.plain,
    status = statuses.confuse,
}

local MINDBNDR_ACTION = new.action {
    id = "mindbndr/action",
    state = { timer = "u16" },
    update = function(me: Object, s: SimpleActState)
        if me.step_init == 0 then
            me:set_animation(anims.buster_shoot(me))
            me:open_counter_window()
            me:set_status("using_action", true)
            s.timer = 0
            me.step_init = 4
            return
        end
        s.timer += 1
        if s.timer == 4 then
            battle.play_sound(CONFUSE_SOUND)
            local word = int.u32(me.attack_damage + me.hit_param * 0x10000 + me.extra)
            projectile.spawn(me, me.panel_x + me.facing, me.panel_y, {
                variant = MINDBNDR_SHOT,
                damage = word,
                z = 0x14_0000,
            })
        elseif s.timer >= 20 then
            me:exit_attack()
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
        if s.timer == 10 then
            local side = me.alliance
            local dir = me.facing
            local x = me.panel_x + dir
            while x >= 1 and x <= 6 do
                local p = field.panel(x, me.panel_y)
                if p and p.alliance ~= side and p.kind ~= "missing" and field.check(x, me.panel_y, 0, OCCUPIED_PANEL) then
                    field.set_alliance(x, me.panel_y, side)
                    field.set_column_timer(x, 0x708)
                    local cx, cy = field.center(x, me.panel_y)
                    battle.effect(Vec3.new(cx, cy, 0), PUFF_FX)
                    battle.play_sound(STAGE_DONE_SOUND)
                    break
                end
                x += dir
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
    dimming = util_hook(1),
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
    dimming = util_hook(2),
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
    dimming = util_hook(3),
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
    dimming = place_hook(3, 45, 10),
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
    dimming = place_hook(3, 30, 15),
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
    dimming = place_hook(3, 18, 20),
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
    lockout = 0,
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
